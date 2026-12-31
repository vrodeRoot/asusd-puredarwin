//! Darwin/XNU daemon entry point.
//!
//! Replaces the Linux D-Bus/systemd implementation with the `rog-ipc` Unix
//! socket transport. Hardware access goes through `PlatformBackend`; when the
//! optional `AsusWMI` IOKit driver or an ASUS HID device is missing (QEMU,
//! non-ASUS hardware) the backend logs a warning and uses its mock fallback.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use config_traits::StdConfig;
use log::{error, info, warn};
use rog_aura::keyboard::LaptopAuraPower;
use rog_aura::usb::{AURA_LAPTOP_LED_APPLY, AURA_LAPTOP_LED_SET};
use rog_aura::{AURA_LAPTOP_LED_MSG_LEN, AuraDeviceType, AuraEffect};
use rog_ipc::{Request, Server};
use rog_platform::asus_armoury::{FirmwareAttribute, FirmwareAttributes};
use rog_platform::backend::{PlatformBackend, default_backend};
use rog_platform::hid_raw::HidRaw;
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
    hotkeys: Mutex<VecDeque<u32>>,
    hid_aura: bool,
}

fn gpu_mode_name(code: u8) -> &'static str {
    match code {
        0 => "Optimus",
        1 => "Integrated",
        2 => "eGPU",
        4 => "Ultimate",
        _ => "Unknown",
    }
}

fn write_aura_packets(packets: &[&[u8]]) -> Result<(), String> {
    // On Darwin an empty ID matches any PID from `AURA_PIDS`.
    let hid = HidRaw::new("0").map_err(|e| e.to_string())?;
    info!("ASUS HID device found ({})", hid.prod_id());
    for packet in packets {
        let mut padded = vec![0u8; 64];
        let len = packet.len().min(padded.len());
        padded[..len].copy_from_slice(&packet[..len]);
        hid.write_bytes(&padded).map_err(|e| e.to_string())?;
    }
    Ok(())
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

        // ROG Aura keyboards control backlight brightness through a HID
        // feature report (Linux hid-asus), not through WMI.
        let hid_aura = HidRaw::new("0")
            .map(|hid| {
                info!("ASUS Aura HID device present ({})", hid.prod_id());
            })
            .is_ok();

        let mut config = Config::new();
        config.read();
        let aura = config.aura_effect.clone();
        let state = Self {
            backend,
            config: Mutex::new(config),
            aura: Mutex::new(aura),
            aura_power: Mutex::new(None),
            hotkeys: Mutex::new(VecDeque::new()),
            hid_aura,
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

    /// Send one Aura effect to the keyboard HID device and persist it.
    fn apply_aura_effect(&self, effect: AuraEffect, persist: bool) -> Result<bool, String> {
        let bytes: [u8; AURA_LAPTOP_LED_MSG_LEN] = (&effect).into();
        let sent = match write_aura_packets(&[
            &bytes,
            &AURA_LAPTOP_LED_SET,
            &AURA_LAPTOP_LED_APPLY,
        ]) {
            Ok(()) => true,
            Err(e) => {
                warn!("No ASUS HID keyboard available ({e}); storing aura state in mock");
                false
            }
        };
        *self.aura.lock().unwrap() = Some(effect.clone());
        if persist {
            let mut cfg = self.config.lock().unwrap();
            cfg.aura_effect = Some(effect);
            cfg.write();
        }
        Ok(sent)
    }

    /// Set keyboard backlight brightness. On Aura HID laptops send the
    /// Linux hid-asus feature report `5a ba c5 c4 <level>`; otherwise use
    /// the platform backend (WMI / mock).
    fn set_brightness_level(&self, level: u8) -> Result<(), String> {
        if self.hid_aura {
            // Aura HID brightness is write-only; remember the level in config.
            let hid = HidRaw::new("0").map_err(|e| e.to_string())?;
            let mut msg = vec![0u8; 64];
            msg[0] = 0x5a;
            msg[1] = 0xba;
            msg[2] = 0xc5;
            msg[3] = 0xc4;
            msg[4] = level;
            hid.write_bytes(&msg).map_err(|e| e.to_string())?;
            info!("Keyboard brightness set to {level} via HID report 0x5a");
        } else {
            self.backend
                .brightness_set(level)
                .map_err(|e| e.to_string())?;
        }
        let mut cfg = self.config.lock().unwrap();
        cfg.kbd_brightness = level;
        cfg.write();
        Ok(())
    }

    fn brightness_level(&self) -> Result<u8, String> {
        if self.hid_aura {
            return Ok(self.config.lock().unwrap().kbd_brightness);
        }
        match self.backend.brightness_get() {
            Ok(level) => Ok(level),
            Err(_) => Ok(self.config.lock().unwrap().kbd_brightness),
        }
    }

    fn apply_aura_power(&self, power: &LaptopAuraPower, raw: Value) -> Result<bool, String> {
        let bytes = power.to_bytes(AuraDeviceType::LaptopKeyboard2021);
        let mut msg = vec![0x5du8, 0xbd, 0x01];
        msg.extend_from_slice(&bytes);
        let sent = match write_aura_packets(&[&msg]) {
            Ok(()) => true,
            Err(e) => {
                warn!("No ASUS HID keyboard available ({e}); storing aura power in mock");
                false
            }
        };
        *self.aura_power.lock().unwrap() = Some(raw);
        Ok(sent)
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
                let gpu_mode = self.backend.gpu_mux_get().ok();
                Ok(json!({
                    "version": crate::VERSION,
                    "board_name": self.backend.board_name(),
                    "backend": self.backend.name(),
                    "platform_profile": profile,
                    "charge_limit": charge,
                    "battery_present": self.backend.battery_present(),
                    "battery_status": battery,
                    "ac_online": self.backend.ac_online(),
                    "fan_rpms": self.backend.fan_rpms(),
                    "cpu_temp": self.backend.cpu_temp(),
                    "gpu_temp": self.backend.gpu_temp(),
                    "brightness": self.brightness_level().ok(),
                    "gpu_mux": gpu_mode,
                    "gpu_mode": gpu_mode.map(gpu_mode_name),
                }))
            }
            "supported_properties" => Ok(json!([
                "ThrottlePolicy",
                "ChargeControlEndThreshold",
                "BatteryStatus",
                "Brightness",
                "CpuTemp",
                "GpuMux",
                "GpuMode",
                "FanRpms",
                "Armoury",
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
                    "Aura effect requested: mode={:?} zone={:?} colour1={:?} colour2={:?} speed={:?}",
                    effect.mode, effect.zone, effect.colour1, effect.colour2, effect.speed
                );
                let sent = self.apply_aura_effect(effect, true)?;
                Ok(json!({"ok": true, "sent": sent, "mock": !sent}))
            }
            "aura_set_power" => {
                let raw = req.params.clone();
                let power: LaptopAuraPower = serde_json::from_value(raw.clone())
                    .map_err(|e| format!("invalid Aura power state: {e}"))?;
                let sent = self.apply_aura_power(&power, raw)?;
                Ok(json!({"ok": true, "sent": sent, "mock": !sent}))
            }
            "brightness_get" => {
                let level = self.brightness_level()?;
                Ok(json!(level))
            }
            "brightness_set" => {
                let level = req
                    .params
                    .get("level")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "missing 'level' parameter".to_string())?;
                if level > 3 {
                    return Err("brightness must be 0..=3".into());
                }
                self.set_brightness_level(level as u8)?;
                Ok(json!(level))
            }
            "hotkey_pop" => {
                if let Some(code) = self.hotkeys.lock().unwrap().pop_front() {
                    return Ok(json!(code));
                }
                Ok(json!(self.backend.hotkey_pop()))
            }
            "armoury_list" => {
                let attrs = FirmwareAttributes::new();
                let list: Vec<Value> = attrs
                    .attributes()
                    .iter()
                    // Hide read-only attributes that the hardware does not
                    // report (for example egpu_connected without XG Mobile).
                    .filter(|attr| !attr.read_only() || attr.current_value().is_ok())
                    .map(|attr| {
                        json!({
                            "name": attr.name(),
                            "help": attr.help(),
                            "read_only": attr.read_only(),
                            "value": attr.current_value().ok(),
                        })
                    })
                    .collect();
                Ok(json!(list))
            }
            "armoury_get" => {
                let name = req
                    .params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "missing 'name' parameter".to_string())?;
                let attrs = FirmwareAttributes::new();
                let attr = attrs
                    .get(FirmwareAttribute::from(name))
                    .ok_or_else(|| format!("firmware attribute {name} is not available on Darwin"))?;
                let value = attr.current_value().map_err(|e| e.to_string())?;
                Ok(json!(value))
            }
            "armoury_set" => {
                let name = req
                    .params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "missing 'name' parameter".to_string())?;
                let value = req
                    .params
                    .get("value")
                    .and_then(|v| v.as_i64())
                    .ok_or_else(|| "missing 'value' parameter".to_string())?;
                let value = i32::try_from(value).map_err(|_| "value out of range".to_string())?;
                let attrs = FirmwareAttributes::new();
                let attr = attrs
                    .get(FirmwareAttribute::from(name))
                    .ok_or_else(|| format!("firmware attribute {name} is not available on Darwin"))?;
                attr.set_current_value(value).map_err(|e| e.to_string())?;
                Ok(json!({"ok": true, "name": name, "value": value}))
            }
            "platform_profile_ac_get" => {
                let p = self.config.lock().unwrap().platform_profile_on_ac;
                Ok(json!(<&str>::from(p)))
            }
            "platform_profile_battery_get" => {
                let p = self.config.lock().unwrap().platform_profile_on_battery;
                Ok(json!(<&str>::from(p)))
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
            "tuning_get" => Ok(json!(self.config.lock().unwrap().tuning_enabled)),
            "tuning_set" => {
                let v = req
                    .params
                    .get("enable")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let mut cfg = self.config.lock().unwrap();
                cfg.tuning_enabled = v;
                cfg.write();
                Ok(json!(v))
            }
            "one_shot_full_charge" => {
                // Same model as Linux: remember the configured limit, set 100%,
                // and restore the base limit later from config.
                let current = self
                    .backend
                    .charge_limit_get()
                    .map_err(|e| e.to_string())?;
                self.backend.charge_limit_set(100).map_err(|e| e.to_string())?;
                let mut cfg = self.config.lock().unwrap();
                if current != 100 {
                    cfg.base_charge_control_end_threshold = current;
                }
                cfg.charge_control_end_threshold = 100;
                cfg.write();
                Ok(json!({"ok": true, "limit": 100, "base": cfg.base_charge_control_end_threshold}))
            }
            "aura_set_mode" => {
                let mode = req
                    .params
                    .get("mode")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "missing 'mode' parameter".to_string())?;
                let mut effect = AuraEffect::default();
                effect.mode = rog_aura::AuraModeNum::from(mode);
                let sent = self.apply_aura_effect(effect, true)?;
                Ok(json!({"ok": true, "mode": mode, "sent": sent, "mock": !sent}))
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

    // Listen for hotkey events pushed by the kext data queue (or poll selector 2).
    {
        let state = state.clone();
        std::thread::spawn(move || {
            while !STOP.load(Ordering::SeqCst) {
                let code = state
                    .backend
                    .hotkey_wait(200)
                    .or_else(|| state.backend.hotkey_pop());
                if let Some(code) = code {
                    info!("Hotkey event: 0x{code:02x}");
                    let mut pending = state.hotkeys.lock().unwrap();
                    if pending.len() >= 64 {
                        pending.pop_front();
                    }
                    pending.push_back(code);
                } else {
                    for _ in 0..2 {
                        if STOP.load(Ordering::SeqCst) {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                }
            }
        });
    }

    // Poll AC/battery state and apply the configured profile on transitions.
    {
        let state = state.clone();
        std::thread::spawn(move || {
            while !STOP.load(Ordering::SeqCst) {
                if let Some(ac) = state.backend.ac_online() {
                    let plugged = if ac { 2u8 } else { 1u8 };
                    let (changed, profile) = {
                        let mut cfg = state.config.lock().unwrap();
                        let changed = cfg.last_power_plugged != plugged;
                        if changed {
                            cfg.last_power_plugged = plugged;
                        }
                        let profile = if ac {
                            (cfg.change_platform_profile_on_ac, cfg.platform_profile_on_ac)
                        } else {
                            (
                                cfg.change_platform_profile_on_battery,
                                cfg.platform_profile_on_battery,
                            )
                        };
                        (changed, profile)
                    };
                    if changed && profile.0 {
                        info!(
                            "Power source changed to {}; applying profile {}",
                            if ac { "AC" } else { "battery" },
                            profile.1
                        );
                        if let Err(e) = state.set_profile(profile.1) {
                            warn!("Could not apply profile on power change: {e}");
                        }
                    }
                }
                for _ in 0..50 {
                    if STOP.load(Ordering::SeqCst) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
        });
    }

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
