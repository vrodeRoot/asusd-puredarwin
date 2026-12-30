//! Cross-platform hardware backend abstraction.
//!
//! On Linux the existing sysfs/udev code paths remain in use. On Darwin/XNU
//! the `DarwinBackend` talks to the optional `AsusWMI` IOKit driver and falls
//! back to a file-backed `MockBackend` when the driver or hardware is absent
//! (for example inside QEMU).

use std::sync::Arc;

use log::{info, warn};
use serde::{Deserialize, Serialize};

use crate::error::{PlatformError, Result};
use crate::platform::PlatformProfile;

/// Hardware operations exposed to the daemon and CLI.
///
/// All implementations must be non-panicking: missing hardware is reported
/// through `Result` or feature flags, never through `unwrap()`.
pub trait PlatformBackend: Send + Sync {
    /// Human readable backend name for diagnostics.
    fn name(&self) -> &'static str;

    /// Board/model identifier (DMI on Linux, IOPlatformExpertDevice on XNU).
    fn board_name(&self) -> String;

    fn platform_profile_get(&self) -> Result<PlatformProfile>;
    fn platform_profile_set(&self, profile: PlatformProfile) -> Result<()>;
    fn platform_profile_choices(&self) -> Vec<PlatformProfile>;

    fn charge_limit_get(&self) -> Result<u8>;
    fn charge_limit_set(&self, limit: u8) -> Result<()>;

    fn fan_rpms(&self) -> (i32, i32, i32);
    fn battery_present(&self) -> bool;
    fn battery_status(&self) -> Result<String>;

    /// CPU temperature in degrees Celsius, when available.
    fn cpu_temp(&self) -> Option<f32> {
        None
    }

    /// GPU temperature in degrees Celsius, when available.
    fn gpu_temp(&self) -> Option<f32> {
        None
    }

    /// Keyboard LED backlight level (0 = off, 3 = high).
    fn brightness_get(&self) -> Result<u8> {
        Err(PlatformError::NotSupported)
    }

    fn brightness_set(&self, _level: u8) -> Result<()> {
        Err(PlatformError::NotSupported)
    }

    /// AC adapter connection state, when it can be detected.
    fn ac_online(&self) -> Option<bool> {
        None
    }

    /// Pop one pending hotkey event, if the backend provides them.
    fn hotkey_pop(&self) -> Option<u32> {
        None
    }

    /// TDP/PPT settings (firmware-attributes). `None` when unsupported.
    fn tdp_get(&self, _name: &str) -> Result<Option<i32>> {
        Ok(None)
    }
    fn tdp_set(&self, _name: &str, _value: i32) -> Result<()> {
        Err(PlatformError::NotSupported)
    }

    /// GPU MUX mode (0 = Optimus, 1 = Integrated, 2 = eGPU, 4 = Ultimate).
    fn gpu_mux_get(&self) -> Result<u8> {
        Err(PlatformError::NotSupported)
    }
    fn gpu_mux_set(&self, _mode: u8) -> Result<()> {
        Err(PlatformError::NotSupported)
    }

    /// Whether a feature is available through this backend.
    fn supports(&self, feature: &str) -> bool;
}

/// Return the active backend for the current platform.
pub fn default_backend() -> Arc<dyn PlatformBackend> {
    #[cfg(target_os = "linux")]
    {
        Arc::new(linux::LinuxBackend::new())
    }
    #[cfg(target_os = "macos")]
    {
        match std::env::var("ASUSD_BACKEND").as_deref() {
            Ok("mock") => Arc::new(darwin::MockBackend::new()),
            _ => {
                let backend = darwin::DarwinBackend::new();
                info!("PlatformBackend: {}", backend.name());
                Arc::new(backend)
            }
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        warn!("PlatformBackend: unsupported OS, using mock backend");
        Arc::new(mock::MemoryMockBackend::default())
    }
}

/// Persisted state for the emulation/mock backend.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MockState {
    pub charge_limit: u8,
    pub profile: PlatformProfile,
    #[serde(default = "default_brightness")]
    pub brightness: u8,
}

fn default_brightness() -> u8 {
    2
}

impl Default for MockState {
    fn default() -> Self {
        Self {
            charge_limit: 100,
            profile: PlatformProfile::Balanced,
            brightness: default_brightness(),
        }
    }
}

fn validate_brightness(level: u8) -> Result<()> {
    if level <= 3 {
        Ok(())
    } else {
        Err(PlatformError::Backend(format!(
            "keyboard brightness {level} outside allowed range 0..=3"
        )))
    }
}

/// Validate the whitelisted battery charge range.
pub fn validate_charge_limit(limit: u8) -> Result<()> {
    if (40..=100).contains(&limit) {
        Ok(())
    } else {
        Err(PlatformError::Backend(format!(
            "charge limit {limit} outside allowed range 40..=100"
        )))
    }
}

/// File-backed mock state shared by `RogPlatform` and `AsusPower`.
#[derive(Debug)]
pub struct FileMockBackend {
    path: std::path::PathBuf,
}

impl FileMockBackend {
    pub fn new() -> Self {
        let path = std::env::var_os("ASUSD_MOCK_STATE")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("/tmp/asusd-mock.json"));
        Self { path }
    }

    fn load(&self) -> MockState {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save(&self, state: &MockState) -> Result<()> {
        let data = serde_json::to_vec_pretty(state)
            .map_err(|e| PlatformError::Backend(format!("mock serialize: {e}")))?;
        std::fs::write(&self.path, data)
            .map_err(|e| PlatformError::Backend(format!("mock write {:?}: {e}", self.path)))
    }
}

impl Default for FileMockBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl PlatformBackend for FileMockBackend {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn board_name(&self) -> String {
        dmi_board_name()
    }

    fn platform_profile_get(&self) -> Result<PlatformProfile> {
        Ok(self.load().profile)
    }

    fn platform_profile_set(&self, profile: PlatformProfile) -> Result<()> {
        match profile {
            PlatformProfile::Balanced | PlatformProfile::Performance | PlatformProfile::Quiet => {
                let mut state = self.load();
                state.profile = profile;
                self.save(&state)
            }
            other => Err(PlatformError::Backend(format!(
                "profile {other} not supported in mock backend"
            ))),
        }
    }

    fn platform_profile_choices(&self) -> Vec<PlatformProfile> {
        vec![
            PlatformProfile::Quiet,
            PlatformProfile::Balanced,
            PlatformProfile::Performance,
        ]
    }

    fn charge_limit_get(&self) -> Result<u8> {
        Ok(self.load().charge_limit)
    }

    fn charge_limit_set(&self, limit: u8) -> Result<()> {
        validate_charge_limit(limit)?;
        let mut state = self.load();
        state.charge_limit = limit;
        self.save(&state)
    }

    fn fan_rpms(&self) -> (i32, i32, i32) {
        (0, 0, 0)
    }

    fn battery_present(&self) -> bool {
        false
    }

    fn battery_status(&self) -> Result<String> {
        Ok("Emulated".to_string())
    }

    fn brightness_get(&self) -> Result<u8> {
        Ok(self.load().brightness)
    }

    fn brightness_set(&self, level: u8) -> Result<()> {
        validate_brightness(level)?;
        let mut state = self.load();
        state.brightness = level;
        self.save(&state)
    }

    fn supports(&self, feature: &str) -> bool {
        matches!(
            feature,
            "platform_profile" | "charge_control_end_threshold" | "brightness"
        )
    }
}

/// Simple in-memory mock for non-Linux/non-macOS targets.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[derive(Debug, Default)]
pub struct MemoryMockBackend {
    state: std::sync::Mutex<MockState>,
}
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
impl PlatformBackend for MemoryMockBackend {
    fn name(&self) -> &'static str { "mock-memory" }
    fn board_name(&self) -> String { dmi_board_name() }
    fn platform_profile_get(&self) -> Result<PlatformProfile> { Ok(self.state.lock().unwrap().profile) }
    fn platform_profile_set(&self, profile: PlatformProfile) -> Result<()> {
        self.state.lock().unwrap().profile = profile; Ok(())
    }
    fn platform_profile_choices(&self) -> Vec<PlatformProfile> {
        vec![PlatformProfile::Quiet, PlatformProfile::Balanced, PlatformProfile::Performance]
    }
    fn charge_limit_get(&self) -> Result<u8> { Ok(self.state.lock().unwrap().charge_limit) }
    fn charge_limit_set(&self, limit: u8) -> Result<()> {
        validate_charge_limit(limit)?; self.state.lock().unwrap().charge_limit = limit; Ok(())
    }
    fn fan_rpms(&self) -> (i32, i32, i32) { (0, 0, 0) }
    fn battery_present(&self) -> bool { false }
    fn battery_status(&self) -> Result<String> { Ok("Emulated".into()) }
    fn brightness_get(&self) -> Result<u8> { Ok(self.state.lock().unwrap().brightness) }
    fn brightness_set(&self, level: u8) -> Result<()> {
        validate_brightness(level)?;
        self.state.lock().unwrap().brightness = level;
        Ok(())
    }
    fn supports(&self, feature: &str) -> bool {
        matches!(
            feature,
            "platform_profile" | "charge_control_end_threshold" | "brightness"
        )
    }
}

fn dmi_board_name() -> String {
    match dmi_id::DMIID::new() {
        Ok(d) => d.board_name,
        Err(e) => {
            warn!("PlatformBackend: DMI unavailable: {e}");
            "Unknown".to_string()
        }
    }
}

#[cfg(target_os = "linux")]
pub mod linux {
    use super::*;

    /// Wrapper preserving the existing Linux sysfs/udev implementation.
    pub struct LinuxBackend;

    impl LinuxBackend {
        pub fn new() -> Self {
            Self
        }
    }

    impl PlatformBackend for LinuxBackend {
        fn name(&self) -> &'static str {
            "linux-sysfs"
        }

        fn board_name(&self) -> String {
            dmi_board_name()
        }

        fn platform_profile_get(&self) -> Result<PlatformProfile> {
            let platform = crate::platform::RogPlatform::new()?;
            let s = platform.get_platform_profile()?;
            s.trim().parse::<PlatformProfile>()
        }

        fn platform_profile_set(&self, profile: PlatformProfile) -> Result<()> {
            let platform = crate::platform::RogPlatform::new()?;
            platform.set_platform_profile(<&str>::from(profile))
        }

        fn platform_profile_choices(&self) -> Vec<PlatformProfile> {
            let platform = match crate::platform::RogPlatform::new() {
                Ok(p) => p,
                Err(e) => {
                    warn!("LinuxBackend: platform_profile_choices: {e}");
                    return Vec::new();
                }
            };
            platform.get_platform_profile_choices().unwrap_or_default()
        }

        fn charge_limit_get(&self) -> Result<u8> {
            let power = crate::power::AsusPower::new()?;
            power.get_charge_control_end_threshold()
        }

        fn charge_limit_set(&self, limit: u8) -> Result<()> {
            validate_charge_limit(limit)?;
            let power = crate::power::AsusPower::new()?;
            power.set_charge_control_end_threshold(limit)
        }

        fn fan_rpms(&self) -> (i32, i32, i32) {
            crate::platform::get_fan_rpms()
        }

        fn battery_present(&self) -> bool {
            crate::power::AsusPower::new()
                .map(|p| p.has_battery())
                .unwrap_or(false)
        }

        fn battery_status(&self) -> Result<String> {
            let power = crate::power::AsusPower::new()?;
            power.get_battery_status()
        }

        fn supports(&self, feature: &str) -> bool {
            matches!(feature, "platform_profile" | "charge_control_end_threshold")
        }
    }
}

#[cfg(target_os = "macos")]
pub mod darwin {
    use super::*;

    mod ffi {
        use std::ffi::c_void;

        #[link(name = "IOKit", kind = "framework")]
        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            pub static mach_task_self_: u32;
            pub fn IOServiceMatching(name: *const i8) -> *mut c_void;
            pub fn IOServiceGetMatchingService(master: u32, matching: *mut c_void) -> u32;
            pub fn IOServiceOpen(service: u32, task: u32, type_: u32, conn: *mut u32) -> i32;
            pub fn IOServiceClose(conn: u32) -> i32;
            pub fn IOConnectCallMethod(
                connection: u32,
                selector: u32,
                input: *const u64,
                input_cnt: u32,
                input_struct: *const u8,
                input_struct_cnt: u32,
                output: *mut u64,
                output_cnt: *mut u32,
                output_struct: *mut u8,
                output_struct_cnt: *mut u32,
            ) -> i32;
        }
    }

    /// Minimal client for the optional `AsusWMI` IOKit service (kext).
    pub struct WmiClient {
        conn: u32,
    }

    impl WmiClient {
        pub fn open() -> Option<Self> {
            // SAFETY: IOServiceMatching returns a retained dictionary or null.
            unsafe {
                let matching = ffi::IOServiceMatching(b"AsusWMI\0".as_ptr() as *const i8);
                if matching.is_null() {
                    return None;
                }
                let service = ffi::IOServiceGetMatchingService(0, matching);
                if service == 0 {
                    return None;
                }
                let mut conn: u32 = 0;
                let rc = ffi::IOServiceOpen(service, ffi::mach_task_self_, 0, &mut conn);
                // service reference is consumed by IOServiceGetMatchingService.
                if rc != 0 || conn == 0 {
                    warn!("AsusWMI kext service found but IOServiceOpen failed: 0x{rc:08x}");
                    return None;
                }
                Some(Self { conn })
            }
        }

        fn call(&self, selector: u32, input: &[u64], out_count: usize) -> Result<Vec<u64>> {
            let mut out = vec![0u64; out_count];
            let mut out_cnt = out_count as u32;
            let input_ptr = if input.is_empty() {
                std::ptr::null::<u64>()
            } else {
                input.as_ptr()
            };
            // Scalar counts must match the kext dispatch table exactly. Pass
            // null output pointers for methods with no scalar result.
            let (out_ptr, out_cnt_ptr) = if out_count == 0 {
                (std::ptr::null_mut::<u64>(), std::ptr::null_mut::<u32>())
            } else {
                (out.as_mut_ptr(), &mut out_cnt as *mut u32)
            };
            // SAFETY: buffers are valid for the duration of the call.
            let rc = unsafe {
                ffi::IOConnectCallMethod(
                    self.conn,
                    selector,
                    input_ptr,
                    input.len() as u32,
                    std::ptr::null(),
                    0,
                    out_ptr,
                    out_cnt_ptr,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if rc != 0 {
                return Err(PlatformError::Backend(format!(
                    "IOConnectCallMethod(selector={selector}) failed: 0x{rc:08x}"
                )));
            }
            if out_count == 0 {
                return Ok(Vec::new());
            }
            out.truncate((out_cnt as usize).min(out.len()));
            Ok(out)
        }

        pub fn get_status(&self, dev_id: u32) -> Result<u32> {
            let out = self.call(0, &[dev_id as u64], 1)?;
            Ok(out.first().copied().unwrap_or(0) as u32)
        }

        pub fn set_charge_limit(&self, limit: u8) -> Result<()> {
            validate_charge_limit(limit)?;
            self.call(1, &[limit as u64], 0).map(|_| ())
        }

        pub fn pop_hotkey_event(&self) -> Result<u32> {
            let out = self.call(2, &[], 1)?;
            Ok(out.first().copied().unwrap_or(0) as u32)
        }

        pub fn profile_get(&self) -> Result<u32> {
            let out = self.call(3, &[], 1)?;
            Ok(out.first().copied().unwrap_or(0) as u32)
        }

        pub fn profile_set(&self, profile: u8) -> Result<()> {
            if profile >= 3 {
                return Err(PlatformError::Backend(format!(
                    "profile value {profile} outside allowed range 0..=2"
                )));
            }
            self.call(4, &[profile as u64], 0).map(|_| ())
        }

        pub fn sensors_read(&self, sensor_id: u32) -> Result<u32> {
            let out = self.call(5, &[sensor_id as u64], 1)?;
            Ok(out.first().copied().unwrap_or(0) as u32)
        }

        /// Selector 6: write the keyboard backlight level (0..=3).
        pub fn set_kbd_backlight(&self, level: u8) -> Result<()> {
            validate_brightness(level)?;
            self.call(6, &[level as u64], 0).map(|_| ())
        }
    }

    impl Drop for WmiClient {
        fn drop(&mut self) {
            // SAFETY: closes a connection previously opened by IOServiceOpen.
            unsafe {
                ffi::IOServiceClose(self.conn);
            }
        }
    }

    /// Darwin/XNU backend: AsusWMI kext when present, mock state otherwise.
    pub struct DarwinBackend {
        wmi: Option<WmiClient>,
        mock: FileMockBackend,
    }

    fn profile_from_wmi(value: u32) -> Option<PlatformProfile> {
        match value {
            0 => Some(PlatformProfile::Balanced),
            1 => Some(PlatformProfile::Performance),
            2 => Some(PlatformProfile::Quiet),
            _ => None,
        }
    }

    fn profile_to_wmi(profile: PlatformProfile) -> Option<u8> {
        match profile {
            PlatformProfile::Balanced => Some(0),
            PlatformProfile::Performance => Some(1),
            PlatformProfile::Quiet => Some(2),
            PlatformProfile::LowPower | PlatformProfile::Custom => None,
        }
    }

    impl DarwinBackend {
        pub fn new() -> Self {
            let wmi = WmiClient::open();
            if wmi.is_none() {
                warn!(
                    "AsusWMI kext not available; using mock backend for profiles/charge limit"
                );
            }
            Self { wmi, mock: FileMockBackend::new() }
        }
    }

    impl PlatformBackend for DarwinBackend {
        fn name(&self) -> &'static str {
            if self.wmi.is_some() {
                "darwin-asuswmi+mock"
            } else {
                "mock"
            }
        }

        fn board_name(&self) -> String {
            dmi_board_name()
        }

        fn platform_profile_get(&self) -> Result<PlatformProfile> {
            if let Some(wmi) = &self.wmi {
                match wmi.profile_get() {
                    Ok(raw) => {
                        if let Some(profile) = profile_from_wmi(raw) {
                            return Ok(profile);
                        }
                        warn!("AsusWMI profile_get returned invalid value {raw}; using mock");
                    }
                    Err(e) => warn!("AsusWMI profile_get failed ({e}); using mock"),
                }
            }
            self.mock.platform_profile_get()
        }

        fn platform_profile_set(&self, profile: PlatformProfile) -> Result<()> {
            let code = profile_to_wmi(profile).ok_or_else(|| {
                PlatformError::Backend(format!(
                    "profile {profile} not supported by AsusWMI"
                ))
            })?;
            if let Some(wmi) = &self.wmi {
                match wmi.profile_set(code) {
                    Ok(()) => {
                        // Keep mock state in sync for reporting.
                        let _ = self.mock.platform_profile_set(profile);
                        return Ok(());
                    }
                    Err(e) => warn!("AsusWMI profile_set failed ({e}); using mock"),
                }
            }
            self.mock.platform_profile_set(profile)
        }

        fn platform_profile_choices(&self) -> Vec<PlatformProfile> {
            if self.wmi.is_some() {
                vec![
                    PlatformProfile::Quiet,
                    PlatformProfile::Balanced,
                    PlatformProfile::Performance,
                ]
            } else {
                self.mock.platform_profile_choices()
            }
        }

        fn charge_limit_get(&self) -> Result<u8> {
            if let Some(wmi) = &self.wmi {
                if let Ok(v) = wmi.get_status(0x0012_0057)
                    && (40..=100).contains(&v)
                {
                    return Ok(v as u8);
                }
            }
            self.mock.charge_limit_get()
        }

        fn charge_limit_set(&self, limit: u8) -> Result<()> {
            validate_charge_limit(limit)?;
            if let Some(wmi) = &self.wmi {
                match wmi.set_charge_limit(limit) {
                    Ok(()) => {
                        // Keep mock state in sync for reporting.
                        let _ = self.mock.charge_limit_set(limit);
                        return Ok(());
                    }
                    Err(e) => warn!("AsusWMI set charge limit failed ({e}); using mock"),
                }
            }
            self.mock.charge_limit_set(limit)
        }

        fn fan_rpms(&self) -> (i32, i32, i32) {
            if let Some(wmi) = &self.wmi {
                let read = |sensor: u32| -> i32 {
                    match wmi.sensors_read(sensor) {
                        Ok(v) if v <= 30_000 => v as i32,
                        _ => 0,
                    }
                };
                return (read(2), read(3), 0);
            }
            (0, 0, 0)
        }

        fn cpu_temp(&self) -> Option<f32> {
            let wmi = self.wmi.as_ref()?;
            // Selector 5 returns millidegrees Celsius for the CPU thermal zone.
            match wmi.sensors_read(0) {
                Ok(v) if v <= 150_000 => Some(v as f32 / 1000.0),
                _ => None,
            }
        }

        fn gpu_temp(&self) -> Option<f32> {
            let wmi = self.wmi.as_ref()?;
            match wmi.sensors_read(1) {
                Ok(v) if v <= 150_000 => Some(v as f32 / 1000.0),
                _ => None,
            }
        }

        fn gpu_mux_get(&self) -> Result<u8> {
            let wmi = self.wmi.as_ref().ok_or(PlatformError::NotSupported)?;
            let raw = wmi.sensors_read(4).map_err(|e| PlatformError::Backend(e.to_string()))?;
            Ok((raw & 0x1) as u8)
        }

        fn brightness_get(&self) -> Result<u8> {
            if let Some(wmi) = &self.wmi
                && let Ok(raw) = wmi.sensors_read(8)
                && raw <= 3
            {
                return Ok(raw as u8);
            }
            self.mock.brightness_get()
        }

        fn brightness_set(&self, level: u8) -> Result<()> {
            validate_brightness(level)?;
            if let Some(wmi) = &self.wmi {
                match wmi.set_kbd_backlight(level) {
                    Ok(()) => {
                        let _ = self.mock.brightness_set(level);
                        return Ok(());
                    }
                    Err(e) => warn!("AsusWMI brightness_set failed ({e}); using mock"),
                }
            }
            self.mock.brightness_set(level)
        }

        fn ac_online(&self) -> Option<bool> {
            ac_online()
        }

        fn hotkey_pop(&self) -> Option<u32> {
            let wmi = self.wmi.as_ref()?;
            wmi.pop_hotkey_event()
                .ok()
                .filter(|code| *code != 0)
        }

        fn battery_present(&self) -> bool {
            battery_info().map(|(present, _)| present).unwrap_or(false)
        }

        fn battery_status(&self) -> Result<String> {
            match battery_info() {
                Some((true, status)) => Ok(status),
                Some((false, _)) | None => self.mock.battery_status(),
            }
        }

        fn supports(&self, feature: &str) -> bool {
            match feature {
                "charge_control_end_threshold"
                | "platform_profile"
                | "brightness"
                | "gpu_mux"
                | "cpu_temp"
                | "fan_rpms" => true,
                _ => false,
            }
        }
    }

    /// Read AC adapter state from the AppleSmartBattery/ACAdapter nodes.
    fn ac_online() -> Option<bool> {
        let out = std::process::Command::new("ioreg")
            .args(["-r", "-c", "AppleSmartBattery", "-d", "1"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            if line.contains("ExternalConnected") {
                if line.contains("Yes") || line.contains("= 1") || line.contains("= 0x1") {
                    return Some(true);
                }
                if line.contains("No") || line.contains("= 0") || line.contains("= 0x0") {
                    return Some(false);
                }
            }
        }
        None
    }

    /// Read battery state from the IORegistry `AppleSmartBattery` node via
    /// `ioreg`. Returns `None` when the tool is unavailable or reports no
    /// battery (for example in QEMU).
    fn battery_info() -> Option<(bool, String)> {
        let output = std::process::Command::new("ioreg")
            .args(["-r", "-c", "AppleSmartBattery", "-d", "1"])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let installed = text.lines().any(|l| {
            let l = l.trim();
            l.contains("\"BatteryInstalled\" = Yes") || l.contains("\"BatteryInstalled\"=Yes")
        });
        if !installed {
            return Some((false, "Emulated".to_string()));
        }
        let current = parse_ioreg_u64(&text, "CurrentCapacity").unwrap_or(0);
        let max = parse_ioreg_u64(&text, "MaxCapacity").unwrap_or(100).max(1);
        let pct = (current.saturating_mul(100) / max).min(100);
        let charging = text
            .lines()
            .any(|l| l.contains("\"IsCharging\" = Yes") || l.contains("\"IsCharging\"=Yes"));
        let status = if charging {
            format!("Charging ({pct}%)")
        } else {
            format!("Discharging ({pct}%)")
        };
        Some((true, status))
    }

    fn parse_ioreg_u64(text: &str, key: &str) -> Option<u64> {
        for line in text.lines() {
            if line.contains(key) {
                if let Some((_, rhs)) = line.split_once('=') {
                    let value = rhs.trim().trim_matches('"');
                    if let Ok(v) = value.parse::<u64>() {
                        return Some(v);
                    }
                }
            }
        }
        None
    }

    pub use super::FileMockBackend as MockBackend;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charge_limit_range_is_enforced() {
        assert!(validate_charge_limit(40).is_ok());
        assert!(validate_charge_limit(100).is_ok());
        assert!(validate_charge_limit(39).is_err());
        assert!(validate_charge_limit(101).is_err());
    }

    #[test]
    fn mock_backend_roundtrip() {
        let path = std::env::temp_dir().join(format!("asusd-mock-test-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let backend = FileMockBackend { path: path.clone() };
        assert_eq!(backend.charge_limit_get().unwrap(), 100);
        backend.charge_limit_set(80).unwrap();
        assert_eq!(backend.charge_limit_get().unwrap(), 80);
        assert!(backend.charge_limit_set(10).is_err());
        backend.platform_profile_set(PlatformProfile::Performance).unwrap();
        assert_eq!(backend.platform_profile_get().unwrap(), PlatformProfile::Performance);
        assert_eq!(backend.brightness_get().unwrap(), 2);
        backend.brightness_set(0).unwrap();
        assert_eq!(backend.brightness_get().unwrap(), 0);
        assert!(backend.brightness_set(4).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn brightness_range_is_enforced() {
        assert!(validate_brightness(0).is_ok());
        assert!(validate_brightness(3).is_ok());
        assert!(validate_brightness(4).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn parse_ioreg_power_fields() {
        let sample = r#"
            "BatteryInstalled" = Yes
            "CurrentCapacity" = 40
            "MaxCapacity" = 80
            "IsCharging" = Yes
            "ExternalConnected" = Yes
        "#;
        assert_eq!(parse_ioreg_u64(sample, "CurrentCapacity"), Some(40));
        assert_eq!(parse_ioreg_u64(sample, "MaxCapacity"), Some(80));
    }
}
