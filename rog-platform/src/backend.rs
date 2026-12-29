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
}

impl Default for MockState {
    fn default() -> Self {
        Self {
            charge_limit: 100,
            profile: PlatformProfile::Balanced,
        }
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

    fn supports(&self, feature: &str) -> bool {
        matches!(feature, "platform_profile" | "charge_control_end_threshold")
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
    fn supports(&self, feature: &str) -> bool {
        matches!(feature, "platform_profile" | "charge_control_end_threshold")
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
            let mut out = vec![0u64; out_count.max(1)];
            let mut out_cnt = out.len() as u32;
            // SAFETY: buffers are valid for the duration of the call.
            let rc = unsafe {
                ffi::IOConnectCallMethod(
                    self.conn,
                    selector,
                    input.as_ptr(),
                    input.len() as u32,
                    std::ptr::null(),
                    0,
                    out.as_mut_ptr(),
                    &mut out_cnt,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if rc != 0 {
                return Err(PlatformError::Backend(format!(
                    "IOConnectCallMethod(selector={selector}) failed: 0x{rc:08x}"
                )));
            }
            out.truncate(out_cnt as usize);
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
            self.mock.platform_profile_get()
        }

        fn platform_profile_set(&self, profile: PlatformProfile) -> Result<()> {
            self.mock.platform_profile_set(profile)
        }

        fn platform_profile_choices(&self) -> Vec<PlatformProfile> {
            self.mock.platform_profile_choices()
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
            (0, 0, 0)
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
                "charge_control_end_threshold" | "platform_profile" => true,
                _ => false,
            }
        }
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
        let _ = std::fs::remove_file(&path);
    }
}
