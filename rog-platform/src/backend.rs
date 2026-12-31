//! Cross-platform hardware backend abstraction.
//!
//! On Linux the existing sysfs/udev code paths remain in use. On Darwin/XNU
//! the `DarwinBackend` talks to the optional `AsusWMI` IOKit driver and falls
//! back to a file-backed `MockBackend` when the driver or hardware is absent
//! (for example inside QEMU).

use std::sync::Arc;

#[cfg(target_os = "macos")]
use log::info;
use log::warn;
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

    /// Wait up to `timeout_ms` for a pushed hotkey event.
    fn hotkey_wait(&self, _timeout_ms: u32) -> Option<u32> {
        None
    }

    /// Darwin firmware attribute read (dgpu_disable, gpu_mux_mode, ...).
    fn firmware_attr_get(&self, _name: &str) -> Result<Option<i32>> {
        Ok(None)
    }

    /// Darwin firmware attribute write.
    fn firmware_attr_set(&self, _name: &str, _value: i32) -> Result<()> {
        Err(PlatformError::NotSupported)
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
    #[serde(default)]
    pub gpu_mode: u8,
    #[serde(default)]
    pub dgpu_disable: u8,
    #[serde(default = "default_gpu_mux")]
    pub gpu_mux_mode: u8,
}

fn default_gpu_mux() -> u8 {
    1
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
            gpu_mode: 0,
            dgpu_disable: 0,
            gpu_mux_mode: default_gpu_mux(),
        }
    }
}

/// Map the GpuMode-style code to (dgpu_disable, gpu_mux_mode).
/// `0 = Optimus, 1 = Integrated, 4 = Ultimate`.
pub fn gpu_mode_to_attrs(mode: u8) -> Result<(u8, u8)> {
    match mode {
        0 => Ok((0, 1)),
        1 => Ok((1, 1)),
        4 => Ok((0, 0)),
        other => Err(PlatformError::Backend(format!(
            "GPU mode {other} not supported; use 0=Optimus, 1=Integrated, 4=Ultimate"
        ))),
    }
}

/// Derive the GpuMode-style code from dgpu_disable and gpu_mux_mode.
pub fn gpu_mode_from_attrs(dgpu_disable: u8, gpu_mux_mode: u8) -> u8 {
    if dgpu_disable != 0 {
        1
    } else if gpu_mux_mode == 0 {
        4
    } else {
        0
    }
}

fn validate_bit(name: &str, value: u8) -> Result<()> {
    if value <= 1 {
        Ok(())
    } else {
        Err(PlatformError::Backend(format!(
            "{name} value {value} outside allowed range 0..=1"
        )))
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

    fn gpu_mux_get(&self) -> Result<u8> {
        let state = self.load();
        Ok(gpu_mode_from_attrs(state.dgpu_disable, state.gpu_mux_mode))
    }

    fn gpu_mux_set(&self, mode: u8) -> Result<()> {
        let (dgpu, mux) = gpu_mode_to_attrs(mode)?;
        let mut state = self.load();
        state.dgpu_disable = dgpu;
        state.gpu_mux_mode = mux;
        state.gpu_mode = mode;
        self.save(&state)
    }

    fn firmware_attr_get(&self, name: &str) -> Result<Option<i32>> {
        let state = self.load();
        Ok(match name {
            "dgpu_disable" => Some(state.dgpu_disable as i32),
            "gpu_mux_mode" => Some(state.gpu_mux_mode as i32),
            _ => None,
        })
    }

    fn firmware_attr_set(&self, name: &str, value: i32) -> Result<()> {
        let v = u8::try_from(value)
            .map_err(|_| PlatformError::Backend(format!("{name} value {value} out of range")))?;
        validate_bit(name, v)?;
        let mut state = self.load();
        match name {
            "dgpu_disable" => state.dgpu_disable = v,
            "gpu_mux_mode" => state.gpu_mux_mode = v,
            _ => return Err(PlatformError::NotSupported),
        }
        state.gpu_mode = gpu_mode_from_attrs(state.dgpu_disable, state.gpu_mux_mode);
        self.save(&state)
    }

    fn supports(&self, feature: &str) -> bool {
        matches!(
            feature,
            "platform_profile"
                | "charge_control_end_threshold"
                | "brightness"
                | "gpu_mux"
                | "armoury"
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
    fn gpu_mux_get(&self) -> Result<u8> {
        let state = self.state.lock().unwrap();
        Ok(gpu_mode_from_attrs(state.dgpu_disable, state.gpu_mux_mode))
    }

    fn gpu_mux_set(&self, mode: u8) -> Result<()> {
        let (dgpu, mux) = gpu_mode_to_attrs(mode)?;
        let mut state = self.state.lock().unwrap();
        state.dgpu_disable = dgpu;
        state.gpu_mux_mode = mux;
        state.gpu_mode = mode;
        Ok(())
    }

    fn firmware_attr_get(&self, name: &str) -> Result<Option<i32>> {
        let state = self.state.lock().unwrap();
        Ok(match name {
            "dgpu_disable" => Some(state.dgpu_disable as i32),
            "gpu_mux_mode" => Some(state.gpu_mux_mode as i32),
            _ => None,
        })
    }

    fn firmware_attr_set(&self, name: &str, value: i32) -> Result<()> {
        let v = u8::try_from(value)
            .map_err(|_| PlatformError::Backend(format!("{name} value {value} out of range")))?;
        validate_bit(name, v)?;
        let mut state = self.state.lock().unwrap();
        match name {
            "dgpu_disable" => state.dgpu_disable = v,
            "gpu_mux_mode" => state.gpu_mux_mode = v,
            _ => return Err(PlatformError::NotSupported),
        }
        state.gpu_mode = gpu_mode_from_attrs(state.dgpu_disable, state.gpu_mux_mode);
        Ok(())
    }

    fn supports(&self, feature: &str) -> bool {
        matches!(
            feature,
            "platform_profile"
                | "charge_control_end_threshold"
                | "brightness"
                | "gpu_mux"
                | "armoury"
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

pub mod darwin {
    use super::*;
    #[cfg(target_os = "macos")]
    use std::sync::Mutex;

    const DEV_GPU_MUX: u32 = 0x0009_0016;
    const DEV_GPU_MUX_VIVO: u32 = 0x0009_0026;
    const DEV_DGPU: u32 = 0x0009_0020;
    const DEV_EGPU_CONNECTED: u32 = 0x0009_0018;

    /// Transport used by `DarwinBackend`; real implementation is `WmiClient`
    /// on macOS, tests substitute an in-memory mock.
    pub trait WmiTransport: Send + Sync {
        fn get_status(&self, dev_id: u32) -> Result<u32>;
        fn set_charge_limit(&self, limit: u8) -> Result<()>;
        fn pop_hotkey_event(&self) -> Result<u32>;
        fn profile_get(&self) -> Result<u32>;
        fn profile_set(&self, profile: u8) -> Result<()>;
        fn sensors_read(&self, sensor_id: u32) -> Result<u32>;
        fn set_kbd_backlight(&self, level: u8) -> Result<()>;
        fn set_dev(&self, dev_id: u32, value: u32) -> Result<()>;
        fn hotkey_wait(&self, timeout_ms: u32) -> Option<u32>;
    }

    #[cfg(target_os = "macos")]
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
            pub fn IOObjectRelease(obj: u32) -> i32;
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
            pub fn IOConnectMapMemory64(
                connection: u32,
                memory_type: u32,
                into_task: u32,
                at_address: *mut u64,
                of_size: *mut u64,
                options: u32,
            ) -> i32;
            pub fn IOConnectUnmapMemory64(
                connection: u32,
                memory_type: u32,
                into_task: u32,
                address: u64,
            ) -> i32;
            pub fn IOConnectSetNotificationPort(
                connection: u32,
                type_: u32,
                port: u32,
                reference: u32,
            ) -> i32;
            pub fn mach_port_allocate(task: u32, right: u32, name: *mut u32) -> i32;
            pub fn mach_port_deallocate(task: u32, name: u32) -> i32;
            pub fn mach_msg(
                msg: *mut c_void,
                option: u32,
                send_size: u32,
                rcv_size: u32,
                rcv_name: u32,
                timeout: u32,
            ) -> i32;
            pub fn IORegistryEntrySearchCFProperty(
                entry: u32,
                plane: *const i8,
                key: *const c_void,
                allocator: *const c_void,
                options: u32,
            ) -> *const c_void;
            pub fn CFStringCreateWithCString(
                alloc: *const c_void,
                cstr: *const i8,
                encoding: u32,
            ) -> *const c_void;
            pub fn CFNumberGetValue(number: *const c_void, the_type: i32, value: *mut c_void) -> u8;
            pub fn CFBooleanGetValue(boolean: *const c_void) -> u8;
            pub fn CFRelease(cf: *const c_void);
        }
    }

    #[cfg(target_os = "macos")]
    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    #[cfg(target_os = "macos")]
    const K_CF_NUMBER_SINT32_TYPE: i32 = 3;
    #[cfg(target_os = "macos")]
    const K_CF_NUMBER_SINT64_TYPE: i32 = 4;
    #[cfg(target_os = "macos")]
    const K_IO_SERVICE_PLANE: &[u8] = b"IOService\0";
    #[cfg(target_os = "macos")]
    const K_REGISTRY_OPTIONS: u32 = 3;
    #[cfg(target_os = "macos")]
    const MACH_PORT_RIGHT_RECEIVE: u32 = 1;
    #[cfg(target_os = "macos")]
    const MACH_RCV_MSG: u32 = 0x0000_0002;
    #[cfg(target_os = "macos")]
    const MACH_RCV_TIMEOUT: u32 = 0x0000_0100;
    #[cfg(target_os = "macos")]
    const K_IO_MAP_ANYWHERE: u32 = 0x0000_0001;

    #[cfg(target_os = "macos")]
    struct HotkeyQueue {
        addr: usize,
        port: u32,
    }

    /// Minimal client for the optional `AsusWMI` IOKit service (kext).
    #[cfg(target_os = "macos")]
    pub struct WmiClient {
        conn: u32,
        hotkey: Mutex<Option<HotkeyQueue>>,
    }

    #[cfg(target_os = "macos")]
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
                let client = Self {
                    conn,
                    hotkey: Mutex::new(None),
                };
                client.setup_hotkey_queue();
                Some(client)
            }
        }

        /// Map the kext hotkey data queue and arm its notification port.
        /// Failure is non-fatal: callers fall back to selector 2 polling.
        fn setup_hotkey_queue(&self) {
            // SAFETY: all handles are checked; on failure the port/mapping are
            // released again.
            unsafe {
                let mut port: u32 = 0;
                if ffi::mach_port_allocate(ffi::mach_task_self_, MACH_PORT_RIGHT_RECEIVE, &mut port)
                    != 0
                    || port == 0
                {
                    warn!("Hotkey queue: mach_port_allocate failed; using polling");
                    return;
                }
                let mut addr: u64 = 0;
                let mut size: u64 = 0;
                let rc = ffi::IOConnectMapMemory64(
                    self.conn,
                    0,
                    ffi::mach_task_self_,
                    &mut addr,
                    &mut size,
                    K_IO_MAP_ANYWHERE,
                );
                if rc != 0 || addr == 0 || size < 16 {
                    warn!("Hotkey queue: IOConnectMapMemory64 failed: 0x{rc:08x}");
                    ffi::mach_port_deallocate(ffi::mach_task_self_, port);
                    return;
                }
                let rc = ffi::IOConnectSetNotificationPort(self.conn, 0, port, 0);
                if rc != 0 {
                    warn!("Hotkey queue: IOConnectSetNotificationPort failed: 0x{rc:08x}");
                    ffi::IOConnectUnmapMemory64(self.conn, 0, ffi::mach_task_self_, addr);
                    ffi::mach_port_deallocate(ffi::mach_task_self_, port);
                    return;
                }
                *self.hotkey.lock().unwrap() = Some(HotkeyQueue {
                    addr: addr as usize,
                    port,
                });
                info!("Hotkey push notifications enabled (queue {size} bytes)");
            }
        }

        /// Pop one event from the mapped IODataQueue.
        fn drain_hotkey_queue(queue: &HotkeyQueue) -> Option<u32> {
            // SAFETY: `queue.addr` maps the IODataQueueMemory header followed
            // by the queue ring; offsets are bounds-checked before reads.
            unsafe {
                let base = queue.addr as *const u8;
                let queue_size = std::ptr::read_volatile(base as *const u32) as usize;
                let head = std::ptr::read_volatile(base.add(4) as *const u32) as usize;
                let tail = std::ptr::read_volatile(base.add(8) as *const u32) as usize;
                if head == tail || tail + 8 > queue_size {
                    return None;
                }
                let entry = base.add(12).add(tail);
                let data_size = std::ptr::read_volatile(entry as *const u32) as usize;
                if data_size < 4 || tail + 4 + data_size > queue_size {
                    return None;
                }
                let code = std::ptr::read_volatile(entry.add(4) as *const u32);
                let next = if tail + 4 + data_size >= queue_size {
                    0
                } else {
                    tail + 4 + data_size
                };
                std::ptr::write_volatile(base.add(4) as *mut u32, next as u32);
                Some(code)
            }
        }

        pub fn hotkey_pop_notified(&self) -> Option<u32> {
            let guard = self.hotkey.lock().unwrap();
            guard.as_ref().and_then(Self::drain_hotkey_queue)
        }

        /// Block up to `timeout_ms` for a push notification, then pop one event.
        pub fn hotkey_wait(&self, timeout_ms: u32) -> Option<u32> {
            let guard = self.hotkey.lock().unwrap();
            let queue = guard.as_ref()?;
            if let Some(code) = Self::drain_hotkey_queue(queue) {
                return Some(code);
            }
            let mut msg = [0u8; 64];
            // SAFETY: receive buffer is large enough for a notification header.
            let rc = unsafe {
                ffi::mach_msg(
                    msg.as_mut_ptr() as *mut std::ffi::c_void,
                    MACH_RCV_MSG | MACH_RCV_TIMEOUT,
                    0,
                    msg.len() as u32,
                    queue.port,
                    timeout_ms.max(1),
                )
            };
            if rc == 0 {
                Self::drain_hotkey_queue(queue)
            } else {
                None
            }
        }

        pub fn queue_active(&self) -> bool {
            self.hotkey.lock().unwrap().is_some()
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
            if self.queue_active() {
                return Ok(self.hotkey_pop_notified().unwrap_or(0));
            }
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

        /// Selector 7: write a whitelisted device value (GPU MUX, dGPU disable).
        pub fn set_dev(&self, dev_id: u32, value: u32) -> Result<()> {
            self.call(7, &[dev_id as u64, value as u64], 0).map(|_| ())
        }
    }

    #[cfg(target_os = "macos")]
    impl Drop for WmiClient {
        fn drop(&mut self) {
            // SAFETY: closes a connection previously opened by IOServiceOpen.
            unsafe {
                if let Some(queue) = self.hotkey.lock().unwrap().take() {
                    ffi::IOConnectUnmapMemory64(
                        self.conn,
                        0,
                        ffi::mach_task_self_,
                        queue.addr as u64,
                    );
                    ffi::mach_port_deallocate(ffi::mach_task_self_, queue.port);
                }
                ffi::IOServiceClose(self.conn);
            }
        }
    }

    #[cfg(target_os = "macos")]
    impl WmiTransport for WmiClient {
        fn get_status(&self, dev_id: u32) -> Result<u32> {
            WmiClient::get_status(self, dev_id)
        }
        fn set_charge_limit(&self, limit: u8) -> Result<()> {
            WmiClient::set_charge_limit(self, limit)
        }
        fn pop_hotkey_event(&self) -> Result<u32> {
            WmiClient::pop_hotkey_event(self)
        }
        fn profile_get(&self) -> Result<u32> {
            WmiClient::profile_get(self)
        }
        fn profile_set(&self, profile: u8) -> Result<()> {
            WmiClient::profile_set(self, profile)
        }
        fn sensors_read(&self, sensor_id: u32) -> Result<u32> {
            WmiClient::sensors_read(self, sensor_id)
        }
        fn set_kbd_backlight(&self, level: u8) -> Result<()> {
            WmiClient::set_kbd_backlight(self, level)
        }
        fn set_dev(&self, dev_id: u32, value: u32) -> Result<()> {
            WmiClient::set_dev(self, dev_id, value)
        }
        fn hotkey_wait(&self, timeout_ms: u32) -> Option<u32> {
            WmiClient::hotkey_wait(self, timeout_ms)
        }
    }

    /// Darwin/XNU backend: AsusWMI kext when present, mock state otherwise.
    pub struct DarwinBackend {
        wmi: Option<Box<dyn WmiTransport>>,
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
            #[cfg(target_os = "macos")]
            let wmi = WmiClient::open().map(|c| Box::new(c) as Box<dyn WmiTransport>);
            #[cfg(not(target_os = "macos"))]
            let wmi: Option<Box<dyn WmiTransport>> = None;
            if wmi.is_none() {
                warn!(
                    "AsusWMI kext not available; using mock backend for profiles/charge limit"
                );
            }
            Self { wmi, mock: FileMockBackend::new() }
        }

        /// Build a backend with a supplied transport (used by unit tests).
        #[cfg(test)]
        pub fn with_wmi(
            wmi: Option<Box<dyn WmiTransport>>,
            mock: FileMockBackend,
        ) -> Self {
            Self { wmi, mock }
        }

        /// DevID and range for a Darwin firmware attribute exposed as armoury.
        fn attr_spec(name: &str) -> Option<(u32, Option<u32>, bool)> {
            // (primary DevID, fallback DevID, read_only)
            match name {
                "dgpu_disable" => Some((DEV_DGPU, None, false)),
                "gpu_mux_mode" => Some((DEV_GPU_MUX, Some(DEV_GPU_MUX_VIVO), false)),
                "egpu_connected" => Some((DEV_EGPU_CONNECTED, None, true)),
                _ => None,
            }
        }

        fn wmi_read_dev(wmi: &dyn WmiTransport, primary: u32, fallback: Option<u32>) -> Result<u32> {
            match wmi.get_status(primary) {
                Ok(v) => Ok(v),
                Err(first) => match fallback {
                    Some(fb) => wmi.get_status(fb).map_err(|_| first),
                    None => Err(first),
                },
            }
        }

        fn wmi_write_dev(
            wmi: &dyn WmiTransport,
            primary: u32,
            fallback: Option<u32>,
            value: u32,
        ) -> Result<()> {
            match wmi.set_dev(primary, value) {
                Ok(()) => Ok(()),
                Err(first) => match fallback {
                    Some(fb) => wmi.set_dev(fb, value).map_err(|_| first),
                    None => Err(first),
                },
            }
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
            if let Some(wmi) = &self.wmi {
                let dgpu = Self::wmi_read_dev(wmi.as_ref(), DEV_DGPU, None).ok();
                let mux = Self::wmi_read_dev(wmi.as_ref(), DEV_GPU_MUX, Some(DEV_GPU_MUX_VIVO)).ok();
                if let (Some(dgpu), Some(mux)) = (dgpu, mux) {
                    return Ok(gpu_mode_from_attrs(dgpu as u8, mux as u8));
                }
                if let Ok(raw) = wmi.sensors_read(4) {
                    // gpu_mux_mode: 0 = dGPU (Ultimate), 1 = Optimus.
                    return Ok(if raw & 1 == 0 { 4 } else { 0 });
                }
            }
            self.mock.gpu_mux_get()
        }

        fn gpu_mux_set(&self, mode: u8) -> Result<()> {
            let (dgpu, mux) = gpu_mode_to_attrs(mode)?;
            if let Some(wmi) = &self.wmi {
                let dgpu_res = Self::wmi_write_dev(wmi.as_ref(), DEV_DGPU, None, dgpu as u32);
                let mux_res =
                    Self::wmi_write_dev(wmi.as_ref(), DEV_GPU_MUX, Some(DEV_GPU_MUX_VIVO), mux as u32);
                match (dgpu_res, mux_res) {
                    (Ok(()), Ok(())) => {
                        let _ = self.mock.gpu_mux_set(mode);
                        return Ok(());
                    }
                    (Err(e), _) | (_, Err(e)) => {
                        warn!("AsusWMI gpu_mux_set failed ({e}); using mock");
                    }
                }
            }
            self.mock.gpu_mux_set(mode)
        }

        fn firmware_attr_get(&self, name: &str) -> Result<Option<i32>> {
            let Some((primary, fallback, _)) = Self::attr_spec(name) else {
                return Ok(None);
            };
            if let Some(wmi) = &self.wmi
                && let Ok(v) = Self::wmi_read_dev(wmi.as_ref(), primary, fallback)
                && (name == "egpu_connected" || v <= 1)
            {
                return Ok(Some(v as i32));
            }
            self.mock.firmware_attr_get(name)
        }

        fn firmware_attr_set(&self, name: &str, value: i32) -> Result<()> {
            let Some((primary, fallback, read_only)) = Self::attr_spec(name) else {
                return Err(PlatformError::Backend(format!(
                    "firmware attribute {name} is not available on Darwin"
                )));
            };
            if read_only {
                return Err(PlatformError::Backend(format!(
                    "firmware attribute {name} is read-only"
                )));
            }
            let v = u8::try_from(value).map_err(|_| {
                PlatformError::Backend(format!("{name} value {value} outside allowed range 0..=1"))
            })?;
            validate_bit(name, v)?;
            if let Some(wmi) = &self.wmi {
                match Self::wmi_write_dev(wmi.as_ref(), primary, fallback, v as u32) {
                    Ok(()) => {
                        let _ = self.mock.firmware_attr_set(name, value);
                        return Ok(());
                    }
                    Err(e) => warn!("AsusWMI firmware_attr_set({name}) failed ({e}); using mock"),
                }
            }
            self.mock.firmware_attr_set(name, value)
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

        fn hotkey_wait(&self, timeout_ms: u32) -> Option<u32> {
            let wmi = self.wmi.as_ref()?;
            wmi.hotkey_wait(timeout_ms).filter(|code| *code != 0)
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
                | "fan_rpms"
                | "armoury" => true,
                _ => false,
            }
        }
    }

    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    struct BatteryProps {
        installed: bool,
        current: u64,
        max: u64,
        charging: bool,
        external: bool,
    }

    #[cfg(target_os = "macos")]
    unsafe fn cf_prop(service: u32, key: &[u8]) -> *const std::ffi::c_void {
        // SAFETY: key is NUL-terminated; returned property is retained.
        unsafe {
            let cf_key = ffi::CFStringCreateWithCString(
                std::ptr::null(),
                key.as_ptr() as *const i8,
                K_CF_STRING_ENCODING_UTF8,
            );
            if cf_key.is_null() {
                return std::ptr::null();
            }
            let prop = ffi::IORegistryEntrySearchCFProperty(
                service,
                K_IO_SERVICE_PLANE.as_ptr() as *const i8,
                cf_key,
                std::ptr::null(),
                K_REGISTRY_OPTIONS,
            );
            ffi::CFRelease(cf_key);
            prop
        }
    }

    #[cfg(target_os = "macos")]
    unsafe fn read_prop_bool(service: u32, key: &[u8]) -> Option<bool> {
        // SAFETY: property is checked before reading and released.
        unsafe {
            let prop = cf_prop(service, key);
            if prop.is_null() {
                return None;
            }
            let value = ffi::CFBooleanGetValue(prop) != 0;
            ffi::CFRelease(prop);
            Some(value)
        }
    }

    #[cfg(target_os = "macos")]
    unsafe fn read_prop_u64(service: u32, key: &[u8], number_type: i32) -> Option<u64> {
        // SAFETY: property is checked before reading and released.
        unsafe {
            let prop = cf_prop(service, key);
            if prop.is_null() {
                return None;
            }
            let mut value: i64 = 0;
            let ok = ffi::CFNumberGetValue(
                prop,
                number_type,
                &mut value as *mut i64 as *mut std::ffi::c_void,
            );
            ffi::CFRelease(prop);
            if ok != 0 && value >= 0 {
                Some(value as u64)
            } else {
                None
            }
        }
    }

    /// Find a published power source. macOS uses AppleSmartBattery;
    /// PureDarwin publishes PDACPIBattery as an IOPMPowerSource subclass.
    #[cfg(target_os = "macos")]
    fn power_source_service() -> u32 {
        let classes: [&[u8]; 3] = [
            b"AppleSmartBattery\0",
            b"PDACPIBattery\0",
            b"IOPMPowerSource\0",
        ];
        for class in classes {
            // SAFETY: class is NUL-terminated; matching is consumed by the call.
            unsafe {
                let matching = ffi::IOServiceMatching(class.as_ptr() as *const i8);
                if matching.is_null() {
                    continue;
                }
                let service = ffi::IOServiceGetMatchingService(0, matching);
                if service != 0 {
                    return service;
                }
            }
        }
        0
    }

    /// Read battery properties directly through the IORegistry API.
    /// Returns `None` when no power source service exists.
    #[cfg(target_os = "macos")]
    fn smart_battery_props() -> Option<BatteryProps> {
        // SAFETY: every CF/IOKit object is checked and released.
        unsafe {
            let service = power_source_service();
            if service == 0 {
                return None;
            }
            let installed = read_prop_bool(service, b"BatteryInstalled\0").unwrap_or(false);
            let props = if !installed {
                BatteryProps::default()
            } else {
                BatteryProps {
                    installed: true,
                    current: read_prop_u64(
                        service,
                        b"CurrentCapacity\0",
                        K_CF_NUMBER_SINT64_TYPE,
                    )
                    .or_else(|| {
                        read_prop_u64(service, b"CurrentCapacity\0", K_CF_NUMBER_SINT32_TYPE)
                    })
                    .unwrap_or(0),
                    max: read_prop_u64(service, b"MaxCapacity\0", K_CF_NUMBER_SINT64_TYPE)
                        .or_else(|| {
                            read_prop_u64(service, b"MaxCapacity\0", K_CF_NUMBER_SINT32_TYPE)
                        })
                        .unwrap_or(100)
                        .max(1),
                    charging: read_prop_bool(service, b"IsCharging\0").unwrap_or(false),
                    external: read_prop_bool(service, b"ExternalConnected\0").unwrap_or(false),
                }
            };
            ffi::IOObjectRelease(service);
            Some(props)
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn smart_battery_props() -> Option<BatteryProps> {
        None
    }

    fn battery_status_from(props: &BatteryProps) -> String {
        if !props.installed {
            return "Emulated".to_string();
        }
        let pct = (props.current.saturating_mul(100) / props.max.max(1)).min(100);
        if props.charging {
            format!("Charging ({pct}%)")
        } else if props.external {
            format!("Charged ({pct}%)")
        } else {
            format!("Discharging ({pct}%)")
        }
    }

    /// Read power-source properties with `ioreg`, trying the class names
    /// used by macOS and PureDarwin.
    fn ioreg_power_text() -> Option<String> {
        for class in ["AppleSmartBattery", "PDACPIBattery", "IOPMPowerSource"] {
            let output = std::process::Command::new("ioreg")
                .args(["-r", "-c", class, "-d", "1"])
                .output()
                .ok()?;
            if !output.status.success() {
                continue;
            }
            let text = String::from_utf8_lossy(&output.stdout).into_owned();
            if text.trim().is_empty() {
                continue;
            }
            if text.contains("BatteryInstalled")
                || text.contains("CurrentCapacity")
                || text.contains("ExternalConnected")
            {
                return Some(text);
            }
        }
        None
    }

    /// Read AC adapter state from the IORegistry, falling back to `ioreg`.
    fn ac_online() -> Option<bool> {
        if let Some(props) = smart_battery_props() {
            return Some(props.external);
        }
        let text = ioreg_power_text()?;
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

    /// Read battery state via the IORegistry API, falling back to `ioreg`.
    /// Returns `None` when both report no battery (for example in QEMU).
    fn battery_info() -> Option<(bool, String)> {
        if let Some(props) = smart_battery_props() {
            return Some((props.installed, battery_status_from(&props)));
        }
        let text = ioreg_power_text()?;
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
        let external = text.lines().any(|l| {
            l.contains("\"ExternalConnected\" = Yes") || l.contains("\"ExternalConnected\"=Yes")
        });
        let status = if charging {
            format!("Charging ({pct}%)")
        } else if external {
            format!("Charged ({pct}%)")
        } else {
            format!("Discharging ({pct}%)")
        };
        Some((true, status))
    }

    pub(crate) fn parse_ioreg_u64(text: &str, key: &str) -> Option<u64> {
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

    #[test]
    fn gpu_mode_attributes_map_both_ways() {
        assert_eq!(gpu_mode_to_attrs(0).unwrap(), (0, 1)); // Optimus
        assert_eq!(gpu_mode_to_attrs(1).unwrap(), (1, 1)); // Integrated
        assert_eq!(gpu_mode_to_attrs(4).unwrap(), (0, 0)); // Ultimate
        assert!(gpu_mode_to_attrs(2).is_err());
        assert_eq!(gpu_mode_from_attrs(1, 1), 1);
        assert_eq!(gpu_mode_from_attrs(0, 1), 0);
        assert_eq!(gpu_mode_from_attrs(0, 0), 4);
    }

    #[test]
    fn mock_backend_gpu_mux_and_attrs_roundtrip() {
        let path = std::env::temp_dir().join(format!(
            "asusd-mock-gpu-test-{}.json",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let backend = FileMockBackend { path: path.clone() };
        assert_eq!(backend.firmware_attr_get("gpu_mux_mode").unwrap(), Some(1));
        assert_eq!(backend.firmware_attr_get("dgpu_disable").unwrap(), Some(0));
        assert_eq!(backend.gpu_mux_get().unwrap(), 0);
        backend.gpu_mux_set(4).unwrap();
        assert_eq!(backend.gpu_mux_get().unwrap(), 4);
        assert_eq!(backend.firmware_attr_get("gpu_mux_mode").unwrap(), Some(0));
        backend.firmware_attr_set("dgpu_disable", 1).unwrap();
        assert_eq!(backend.gpu_mux_get().unwrap(), 1);
        assert!(backend.firmware_attr_set("dgpu_disable", 2).is_err());
        assert!(backend.firmware_attr_get("unknown").unwrap().is_none());
        assert!(backend.gpu_mux_set(2).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn parse_ioreg_power_fields() {
        let sample = r#"
            "BatteryInstalled" = Yes
            "CurrentCapacity" = 40
            "MaxCapacity" = 80
            "IsCharging" = Yes
            "ExternalConnected" = Yes
        "#;
        assert_eq!(super::darwin::parse_ioreg_u64(sample, "CurrentCapacity"), Some(40));
        assert_eq!(super::darwin::parse_ioreg_u64(sample, "MaxCapacity"), Some(80));
    }

    mod darwin_mock {
        use super::super::*;
        use crate::backend::darwin::{DarwinBackend, WmiTransport};
        use crate::platform::PlatformProfile;
        use std::collections::{HashMap, VecDeque};
        use std::sync::{Arc, Mutex};

        #[derive(Default)]
        struct MockState {
            statuses: HashMap<u32, u32>,
            sensors: HashMap<u32, u32>,
            hotkeys: VecDeque<u32>,
            fail_sensors: bool,
            fail_all: bool,
            kbd_writes: Vec<u8>,
            dev_writes: Vec<(u32, u32)>,
        }

        #[derive(Clone, Default)]
        struct MockWmi(Arc<Mutex<MockState>>);

        impl MockWmi {
            fn new() -> Self {
                Self::default()
            }

            fn state(&self) -> std::sync::MutexGuard<'_, MockState> {
                self.0.lock().unwrap()
            }
        }

        impl WmiTransport for MockWmi {
            fn get_status(&self, dev_id: u32) -> Result<u32> {
                let s = self.state();
                if s.fail_all {
                    return Err(PlatformError::Backend("mock failure".into()));
                }
                s.statuses.get(&dev_id).copied().ok_or_else(|| {
                    PlatformError::Backend(format!("status 0x{dev_id:06x} unavailable"))
                })
            }

            fn set_charge_limit(&self, limit: u8) -> Result<()> {
                validate_charge_limit(limit)
            }

            fn pop_hotkey_event(&self) -> Result<u32> {
                let mut s = self.state();
                if s.fail_all {
                    return Err(PlatformError::Backend("mock failure".into()));
                }
                Ok(s.hotkeys.pop_front().unwrap_or(0))
            }

            fn profile_get(&self) -> Result<u32> {
                if self.state().fail_all {
                    return Err(PlatformError::Backend("mock failure".into()));
                }
                Ok(0)
            }

            fn profile_set(&self, profile: u8) -> Result<()> {
                if profile >= 3 {
                    return Err(PlatformError::Backend("bad profile".into()));
                }
                Ok(())
            }

            fn sensors_read(&self, sensor_id: u32) -> Result<u32> {
                let s = self.state();
                if s.fail_all || s.fail_sensors {
                    return Err(PlatformError::Backend("sensor failure".into()));
                }
                s.sensors.get(&sensor_id).copied().ok_or_else(|| {
                    PlatformError::Backend(format!("sensor {sensor_id} unavailable"))
                })
            }

            fn set_kbd_backlight(&self, level: u8) -> Result<()> {
                validate_brightness(level)?;
                self.state().kbd_writes.push(level);
                Ok(())
            }

            fn set_dev(&self, dev_id: u32, value: u32) -> Result<()> {
                self.state().dev_writes.push((dev_id, value));
                Ok(())
            }

            fn hotkey_wait(&self, _timeout_ms: u32) -> Option<u32> {
                None
            }
        }

        fn backend(wmi: &MockWmi, name: &str) -> DarwinBackend {
            let path = std::env::temp_dir().join(format!(
                "asusd-darwin-mock-{name}-{}.json",
                std::process::id()
            ));
            let _ = std::fs::remove_file(&path);
            DarwinBackend::with_wmi(
                Some(Box::new(wmi.clone())),
                FileMockBackend { path },
            )
        }

        #[test]
        fn darwin_backend_uses_wmi_sensors_and_brightness() {
            let wmi = MockWmi::new();
            wmi.state().sensors.insert(0, 52_000);
            wmi.state().sensors.insert(8, 2);
            let backend = backend(&wmi, "sensors");
            assert_eq!(backend.name(), "darwin-asuswmi+mock");
            assert_eq!(backend.cpu_temp(), Some(52.0));
            assert_eq!(backend.brightness_get().unwrap(), 2);
            backend.brightness_set(3).unwrap();
            assert_eq!(wmi.state().kbd_writes, vec![3]);
            assert!(backend.brightness_set(4).is_err());
        }

        #[test]
        fn darwin_backend_gpu_mux_reads_and_writes_devids() {
            let wmi = MockWmi::new();
            wmi.state().statuses.insert(0x0009_0020, 0);
            wmi.state().statuses.insert(0x0009_0016, 1);
            let backend = backend(&wmi, "mux");
            assert_eq!(backend.gpu_mux_get().unwrap(), 0);
            backend.gpu_mux_set(4).unwrap();
            assert_eq!(
                wmi.state().dev_writes,
                vec![(0x0009_0020, 0), (0x0009_0016, 0)]
            );
            wmi.state().dev_writes.clear();
            wmi.state().statuses.clear();
            wmi.state().sensors.insert(4, 0);
            assert_eq!(backend.gpu_mux_get().unwrap(), 4);
        }

        #[test]
        fn darwin_backend_pops_hotkeys_and_falls_back_on_errors() {
            let wmi = MockWmi::new();
            wmi.state().hotkeys.push_back(0x21);
            let backend = backend(&wmi, "hotkeys");
            assert_eq!(backend.hotkey_pop(), Some(0x21));
            assert_eq!(backend.hotkey_pop(), None);

            wmi.state().fail_sensors = true;
            wmi.state().sensors.insert(8, 3);
            assert_eq!(backend.cpu_temp(), None);
            assert_eq!(backend.brightness_get().unwrap(), 2);

            wmi.state().fail_all = true;
            assert_eq!(backend.hotkey_pop(), None);
            assert_eq!(backend.platform_profile_get().unwrap(), PlatformProfile::Balanced);
            assert_eq!(backend.charge_limit_get().unwrap(), 100);
        }
    }
}
