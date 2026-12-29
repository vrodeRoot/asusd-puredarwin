//! Darwin/XNU daemon entry point.
//!
//! Replaces the Linux D-Bus/systemd implementation with the `rog-ipc` Unix
//! socket transport. Hardware access goes through `PlatformBackend`; when the
//! optional `AsusWMI` IOKit driver or an ASUS HID device is missing (QEMU,
//! non-ASUS hardware) the backend logs a warning and uses its mock fallback.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use config_traits::StdConfig;
use log::{error, info, warn};
use rog_aura::AuraEffect;
use rog_ipc::{Request, Server};
use rog_platform::backend::{default_backend, PlatformBackend};
use rog_platform::platform::PlatformProfile;
use serde_json::{json, Value};

use crate::config::Config;

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_signal(_sig: i32) {
    STOP.store(true, Ordering::SeqCst);
}

struct DaemonState {
    backend: Arc<dyn PlatformBackend>,
    config: Mutex<Config>,
    aura: Mutex<Option<AuraEffect>>,
    aura_power: Mutex<Option<Value>>,
    brightness: Mutex<u8>,
    tuning: Mutex<bool>,
}

impl DaemonState {
    fn new() -> Self {
        let backend = default_backend();
        info!(
            "asusd {} starting on Darwin: backend={} board={}",
            crate::VERSION,
            backend.name(),
            backend.board_name()
        );

        let mut config = Config::new();
        config.read();
        let state = Self {
            backend,
            config: Mutex::new(config),
            aura: Mutex::new(None),
            aura_power: Mutex::new(None),
            brightness: Mutex::new(100),
            tuning: Mutex::new(false),
        };

        // Best-effort restore of the persisted charge limit. Never panic if the
        // backend cannot apply it.
        let saved = state.config.lock().unwrap().charge_control_end_threshold;
        if (40..=100).contains(&saved) {
            if let Err(e) = state.backend.charge_limit_set(saved) {
                warn!("Could not restore charge limit {saved}: {e}");
            }
        }
        state
    }

    fn set_profile(&self, profile: PlatformProfile) -> Result<(), String> {
        self.backend
            .platform_profile_set(profile)
            .map_err(|e| e.to_string())?;
        let mut cfg = self.config.lock().unwrap();
        cfg.platform_profile_on_ac = profile;
        cfg.write();
        Ok(())
    }

    fn set_charge_limit(&self, limit: u8) -> Result<(), String> {
        self.backend
            .charge_limit_set(limit)
            .map_err(|e| e.to_string())?;
        let mut cfg = self.config.lock().unwrap();
        cfg.charge_control_end_threshold = limit;
        cfg.write();
        Ok(())
    }

    fn handle(&self, req: &Request) -> Result<Value, String> {
        info!("IPC method: {}", req.method);
        match req.method.as_str() {
            "ping" | "version" => Ok(json!(crate::VERSION)),
            "info" => {
                let profile = self
                    .backend
                    .platform_profile_get()
                    .map(|p| <&str>::from(p).to_string())
                    .unwrap_or_else(|_| "unknown".into());
                let charge = self
                    .backend
                    .charge_limit_get()
                    .map(|v| json!(v))
                    .unwrap_or(Value::Null);
                let battery = self
                    .backend
                    .battery_status()
                    .unwrap_or_else(|_| "Unavailable".into());
                Ok(json!({
                    "version": crate::VERSION,
                    "board_name": self.backend.board_name(),
                    "backend": self.backend.name(),
                    "platform_profile": profile,
                    "charge_limit": charge,
                    "battery_present": self.backend.battery_present(),
                    "battery_status": battery,
                    "fan_rpms": self.backend.fan_rpms(),
                }))
            }
            "supported_properties" => Ok(json!([
                "ThrottlePolicy",
                "ChargeControlEndThreshold",
                "BatteryStatus",
            ])),
            "supported_interfaces" => Ok(json!([
                "xyz.ljones.Platform",
                "xyz.ljones.Asusd",
                "xyz.ljones.Aura (mock)",
            ])),
            "platform_profile_get" => {
                let p = self
                    .backend
                    .platform_profile_get()
                    .map_err(|e| e.to_string())?;
                Ok(json!(<&str>::from(p)))
            }
            "platform_profile_choices" => {
                let choices: Vec<&str> = self
                    .backend
                    .platform_profile_choices()
                    .iter()
                    .map(|p| <&str>::from(*p))
                    .collect();
                Ok(json!(choices))
            }
            "platform_profile_set" => {
                let s = req
                    .params
                    .get("profile")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "missing 'profile' parameter".to_string())?;
                let profile = s
                    .trim()
                    .parse::<PlatformProfile>()
                    .map_err(|e| format!("invalid profile {s}: {e}"))?;
                self.set_profile(profile)?;
                Ok(json!(<&str>::from(profile)))
            }
            "charge_limit_get" => {
                let v = self
                    .backend
                    .charge_limit_get()
                    .map_err(|e| e.to_string())?;
                Ok(json!(v))
            }
            "charge_limit_set" => {
                let limit = req
                    .params
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "missing 'limit' parameter".to_string())?;
                let limit = u8::try_from(limit).map_err(|_| "limit out of range".to_string())?;
                self.set_charge_limit(limit)?;
                Ok(json!(limit))
            }
            "battery_status" => Ok(json!(self
                .backend
                .battery_status()
                .map_err(|e| e.to_string())?)),
            "battery_present" => Ok(json!(self.backend.battery_present())),
            "fan_rpms" => {
                let (a, b, c) = self.backend.fan_rpms();
                Ok(json!([a, b, c]))
            }
            "aura_get_mode" => {
                let aura = self.aura.lock().unwrap();
                match &*aura {
                    Some(effect) => serde_json::to_value(effect).map_err(|e| e.to_string()),
                    None => Ok(json!({
                        "mode": "Static",
                        "colour1": "ff0000",
                    })),
                }
            }
            "aura_set_effect" => {
                let effect: AuraEffect = serde_json::from_value(req.params.clone())
                    .map_err(|e| format!("invalid AuraEffect: {e}"))?;
                info!(
                    "Aura effect requested: mode={:?} zone={:?} colour1={:?}",
                    effect.mode, effect.zone, effect.colour1
                );
                // Try the real ASUS HID device if present; fall back to
                // recording the requested effect in memory without panicking.
                match rog_platform::hid_raw::HidRaw::new("19b6") {
                    Ok(hid) => {
                        info!(
                            "ASUS HID device found ({:?}); storing aura state",
                            hid.prod_id()
                        );
                    }
                    Err(e) => warn!(
                        "No ASUS HID keyboard available ({e}); storing aura state in mock"
                    ),
                }
                *self.aura.lock().unwrap() = Some(effect);
                Ok(json!({"ok": true, "mock": true}))
            }
            "aura_set_power" => {
                warn!("Aura power state set (mock backend)");
                *self.aura_power.lock().unwrap() = Some(req.params.clone());
                Ok(json!({"ok": true, "mock": true}))
            }
            "brightness_get" => Ok(json!(*self.brightness.lock().unwrap())),
            "brightness_set" => {
                let level = req
                    .params
                    .get("level")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "missing 'level' parameter".to_string())?;
                if level > 100 {
                    return Err("brightness must be 0..=100".into());
                }
                *self.brightness.lock().unwrap() = level as u8;
                Ok(json!(level))
            }
            "platform_profile_ac_set" => {
                let s = req
                    .params
                    .get("profile")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "missing 'profile' parameter".to_string())?;
                let profile = s.trim().parse::<PlatformProfile>().map_err(|e| e.to_string())?;
                let mut cfg = self.config.lock().unwrap();
                cfg.platform_profile_on_ac = profile;
                cfg.write();
                Ok(json!(s))
            }
            "platform_profile_battery_set" => {
                let s = req
                    .params
                    .get("profile")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "missing 'profile' parameter".to_string())?;
                let profile = s.trim().parse::<PlatformProfile>().map_err(|e| e.to_string())?;
                let mut cfg = self.config.lock().unwrap();
                cfg.platform_profile_on_battery = profile;
                cfg.write();
                Ok(json!(s))
            }
            "tuning_get" => Ok(json!(*self.tuning.lock().unwrap())),
            "tuning_set" => {
                let v = req
                    .params
                    .get("enable")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                *self.tuning.lock().unwrap() = v;
                Ok(json!(v))
            }
            "one_shot_full_charge" => {
                warn!("one-shot full charge requested (mock backend)");
                Ok(json!({"ok": true, "mock": true}))
            }
            "aura_set_mode" => {
                let mode = req
                    .params
                    .get("mode")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "missing 'mode' parameter".to_string())?;
                let mut effect = AuraEffect::default();
                effect.mode = rog_aura::AuraModeNum::from(mode);
                *self.aura.lock().unwrap() = Some(effect);
                Ok(json!(mode))
            }
            "shutdown" => {
                STOP.store(true, Ordering::SeqCst);
                Ok(json!(true))
            }
            other => Err(format!("unknown method: {other}")),
        }
    }
}

pub fn run() {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info"),
    )
    .format_timestamp(None)
    .init();

    // Install handlers for graceful shutdown (launchd sends SIGTERM).
    unsafe {
        libc::signal(libc::SIGTERM, handle_signal as libc::sighandler_t);
        libc::signal(libc::SIGINT, handle_signal as libc::sighandler_t);
        libc::signal(libc::SIGHUP, handle_signal as libc::sighandler_t);
    }

    let state = Arc::new(DaemonState::new());
    let server = match Server::bind() {
        Ok(s) => {
            info!("IPC listening on {}", s.path().display());
            if std::env::var_os("LAUNCHD_JOB").is_some() {
                info!("Running under launchd job org.asuslinux.asusd");
            }
            s
        }
        Err(e) => {
            error!("Could not bind IPC socket: {e}");
            return;
        }
    };

    let state_for_handler = state.clone();
    let result = server.run_until(&STOP, move |req| state_for_handler.handle(req));
    if let Err(e) = result {
        error!("IPC server error: {e}");
    }
    info!("asusd shutting down");
}
