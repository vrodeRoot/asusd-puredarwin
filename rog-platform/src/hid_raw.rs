#[cfg(target_os = "linux")]
mod linux {
use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use log::{info, warn};
use udev::Device;

use crate::error::{PlatformError, Result};

/// A USB device that utilizes hidraw for I/O
#[derive(Debug)]
pub struct HidRaw {
    /// The path to the `/dev/<name>` of the device
    devfs_path: PathBuf,
    /// The product ID. The vendor ID is not kept
    prod_id: String,
    _device_bcd: u32,
    /// Retaining a handle to the file for the duration of `HidRaw`
    file: RefCell<File>,
}

impl HidRaw {
    pub fn new(id_product: &str) -> Result<Self> {
        let mut enumerator = udev::Enumerator::new().map_err(|err| {
            warn!("{}", err);
            PlatformError::Udev("enumerator failed".into(), err)
        })?;

        enumerator.match_subsystem("hidraw").map_err(|err| {
            warn!("{}", err);
            PlatformError::Udev("match_subsystem failed".into(), err)
        })?;

        for endpoint in enumerator
            .scan_devices()
            .map_err(|e| PlatformError::IoPath("enumerator".to_owned(), e))?
        {
            if let Some(usb_device) = endpoint
                .parent_with_subsystem_devtype("usb", "usb_device")
                .map_err(|e| {
                    PlatformError::IoPath(endpoint.devpath().to_string_lossy().to_string(), e)
                })?
                && let Some(dev_node) = endpoint.devnode()
                && let Some(this_id_product) = usb_device.attribute_value("idProduct")
            {
                if this_id_product != id_product {
                    continue;
                }
                let dev_path = endpoint.devpath().to_string_lossy();
                if dev_path.contains("virtual") {
                    info!(
                        "Using device at: {:?} for <TODO: label control> control",
                        dev_node
                    );
                }
                return Ok(Self {
                    file: RefCell::new(OpenOptions::new().write(true).open(dev_node)?),
                    devfs_path: dev_node.to_owned(),
                    prod_id: this_id_product.to_string_lossy().into(),
                    _device_bcd: usb_device
                        .attribute_value("bcdDevice")
                        .unwrap_or_default()
                        .to_string_lossy()
                        .parse()
                        .unwrap_or_default(),
                });
            }
        }
        Err(PlatformError::MissingFunction(format!(
            "hidraw dev {} not found",
            id_product
        )))
    }

    /// Make `HidRaw` device from a udev device
    pub fn from_device(endpoint: Device) -> Result<Self> {
        if let Some(parent) = endpoint
            .parent_with_subsystem_devtype("usb", "usb_device")
            .map_err(|e| {
                PlatformError::IoPath(endpoint.devpath().to_string_lossy().to_string(), e)
            })?
            && let Some(dev_node) = endpoint.devnode()
            && let Some(id_product) = parent.attribute_value("idProduct")
        {
            return Ok(Self {
                file: RefCell::new(OpenOptions::new().write(true).open(dev_node)?),
                devfs_path: dev_node.to_owned(),
                prod_id: id_product.to_string_lossy().into(),
                _device_bcd: endpoint
                    .attribute_value("bcdDevice")
                    .unwrap_or_default()
                    .to_string_lossy()
                    .parse()
                    .unwrap_or_default(),
            });
        }
        Err(PlatformError::MissingFunction(
            "hidraw dev no dev path".to_string(),
        ))
    }

    pub fn prod_id(&self) -> &str {
        &self.prod_id
    }

    /// Write an array of raw bytes to the device using the hidraw interface
    pub fn write_bytes(&self, message: &[u8]) -> Result<()> {
        if let Ok(mut file) = self.file.try_borrow_mut() {
            // TODO: re-get the file if error?
            file.write_all(message).map_err(|e| {
                PlatformError::IoPath(self.devfs_path.to_string_lossy().to_string(), e)
            })?;
        }
        Ok(())
    }
}

}
#[cfg(target_os = "linux")]
pub use linux::HidRaw;

#[cfg(target_os = "macos")]
mod darwin {
    use std::ffi::c_void;
    use std::ptr;

    use log::{info, warn};

    use crate::error::{PlatformError, Result};

    #[link(name = "IOKit", kind = "framework")]
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static mach_task_self_: u32;
        fn IOServiceMatching(name: *const i8) -> *mut c_void;
        fn IOServiceGetMatchingServices(master: u32, matching: *mut c_void, existing: *mut u32) -> i32;
        fn IOIteratorNext(iterator: u32) -> u32;
        fn IOObjectRelease(obj: u32);
        fn IOHIDDeviceCreate(allocator: *const c_void, service: u32) -> *const c_void;
        fn IOHIDDeviceOpen(device: *const c_void, options: u32) -> i32;
        fn IOHIDDeviceClose(device: *const c_void, options: u32) -> i32;
        fn IOHIDDeviceSetReport(
            device: *const c_void,
            report_type: i32,
            report_id: isize,
            report: *const u8,
            report_length: isize,
        ) -> i32;
        fn IOServiceOpen(service: u32, task: u32, type_: u32, conn: *mut u32) -> i32;
        fn IOConnectCallMethod(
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
        fn IOServiceClose(conn: u32) -> i32;
        fn CFAllocatorGetDefault() -> *const c_void;
        fn CFStringCreateWithCString(alloc: *const c_void, cstr: *const i8, encoding: u32) -> *const c_void;
        fn IORegistryEntrySearchCFProperty(
            entry: u32,
            plane: *const i8,
            key: *const c_void,
            allocator: *const c_void,
            options: u32,
        ) -> *const c_void;
        fn CFNumberGetValue(number: *const c_void, the_type: i32, value_ptr: *mut c_void) -> u8;
        fn CFRelease(cf: *const c_void);
    }

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const K_CF_NUMBER_SINT32_TYPE: i32 = 3;
    const K_IO_SERVICE_PLANE: &[u8] = b"IOService\0";
    const K_IO_HID_REPORT_TYPE_FEATURE: i32 = 2;
    const K_REGISTRY_OPTIONS: u32 = 3;

    pub const ASUS_VID: u32 = 0x0B05;
    pub const AURA_PIDS: [u32; 5] = [0x19B6, 0x1866, 0x1854, 0x1869, 0x1862];

    enum Handle {
        Device(*const c_void),
        Service(u32),
    }

    /// A USB HID device using IOKit on Darwin/XNU.
    pub struct HidRaw {
        handle: Handle,
        prod_id: String,
        path: String,
    }

    impl std::fmt::Debug for HidRaw {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("HidRaw")
                .field("prod_id", &self.prod_id)
                .field("path", &self.path)
                .finish()
        }
    }

    impl HidRaw {
        pub fn new(id_product: &str) -> Result<Self> {
            let wanted = u32::from_str_radix(id_product.trim_start_matches("0x"), 16)
                .map_err(|_| PlatformError::Backend(format!("invalid product id {id_product}")))?;
            let wanted_pid = if wanted == 0 { None } else { Some(wanted) };

            // SAFETY: all pointers are checked before use; iterator/service
            // references are released.
            unsafe {
                let matching = IOServiceMatching(b"IOHIDDevice\0".as_ptr() as *const i8);
                if matching.is_null() {
                    return Err(PlatformError::NoAuraNode);
                }
                let mut iter: u32 = 0;
                let rc = IOServiceGetMatchingServices(0, matching, &mut iter);
                if rc != 0 || iter == 0 {
                    return Err(PlatformError::NoAuraNode);
                }
                loop {
                    let service = IOIteratorNext(iter);
                    if service == 0 {
                        break;
                    }
                    let vid = search_number(service, b"VendorID\0");
                    let pid = search_number(service, b"ProductID\0");
                    let is_aura = vid == Some(ASUS_VID)
                        && pid
                            .map(|p| wanted_pid.map_or(AURA_PIDS.contains(&p), |w| w == p))
                            .unwrap_or(false);
                    if is_aura {
                        let actual_pid = pid.unwrap_or(0);
                        info!(
                            "HID: found ASUS Aura device VID=0x{:04x} PID=0x{:04x}",
                            ASUS_VID, actual_pid
                        );
                        let dev = IOHIDDeviceCreate(CFAllocatorGetDefault(), service);
                        if !dev.is_null() {
                            let open_rc = IOHIDDeviceOpen(dev, 0);
                            if open_rc != 0 {
                                warn!("IOHIDDeviceOpen failed: 0x{open_rc:08x}");
                            }
                            IOObjectRelease(service);
                            IOObjectRelease(iter);
                            return Ok(Self {
                                handle: Handle::Device(dev),
                                prod_id: format!("{actual_pid:04x}"),
                                path: "IOHIDDevice".into(),
                            });
                        }
                        // PureDarwin fallback: direct user client.
                        let mut conn: u32 = 0;
                        let open_rc = IOServiceOpen(service, mach_task_self_, 0, &mut conn);
                        IOObjectRelease(service);
                        if open_rc == 0 && conn != 0 {
                            // IOHIDLibUserClient::_open (selector 1) must be
                            // called before setReport, or every report fails
                            // with kIOReturnNotOpen.
                            let opts: [u64; 1] = [0];
                            let open_client_rc = IOConnectCallMethod(
                                conn,
                                1,
                                opts.as_ptr(),
                                1,
                                ptr::null(),
                                0,
                                ptr::null_mut(),
                                ptr::null_mut(),
                                ptr::null_mut(),
                                ptr::null_mut(),
                            );
                            if open_client_rc == 0 {
                                IOObjectRelease(iter);
                                return Ok(Self {
                                    handle: Handle::Service(conn),
                                    prod_id: format!("{actual_pid:04x}"),
                                    path: "IOHIDLibUserClient".into(),
                                });
                            }
                            warn!("IOHIDLibUserClient open failed: 0x{open_client_rc:08x}");
                            IOServiceClose(conn);
                        }
                        warn!("IOServiceOpen fallback failed: 0x{open_rc:08x}");
                    } else {
                        IOObjectRelease(service);
                    }
                }
                IOObjectRelease(iter);
            }
            Err(PlatformError::MissingFunction(format!(
                "HID device 0b05:{id_product} not found"
            )))
        }

        pub fn prod_id(&self) -> &str {
            &self.prod_id
        }

        /// Write one report. `message` starts with the HID report ID (0x5d /
        /// 0x5e) followed by the payload.
        pub fn write_bytes(&self, message: &[u8]) -> Result<()> {
            if message.is_empty() {
                return Ok(());
            }
            if std::env::var_os("ASUSD_HID_DRY_RUN").is_some() {
                info!("HID dry-run ({}): {:02x?}", self.path, message);
                return Ok(());
            }
            let report_id = message[0];
            let payload = &message[1..];
            match self.handle {
                Handle::Device(dev) => {
                    // SAFETY: device handle is valid; payload buffer is valid.
                    let rc = unsafe {
                        IOHIDDeviceSetReport(
                            dev,
                            K_IO_HID_REPORT_TYPE_FEATURE,
                            report_id as isize,
                            payload.as_ptr(),
                            payload.len() as isize,
                        )
                    };
                    if rc == 0 {
                        return Ok(());
                    }
                    warn!("IOHIDDeviceSetReport failed: 0x{rc:08x}; trying full report");
                    let rc = unsafe {
                        IOHIDDeviceSetReport(
                            dev,
                            K_IO_HID_REPORT_TYPE_FEATURE,
                            report_id as isize,
                            message.as_ptr(),
                            message.len() as isize,
                        )
                    };
                    if rc == 0 {
                        Ok(())
                    } else {
                        Err(PlatformError::Backend(format!(
                            "IOHIDDeviceSetReport failed: 0x{rc:08x}"
                        )))
                    }
                }
                Handle::Service(conn) => {
                    // The selector expects exactly 3 scalar inputs and no
                    // scalar output. PureDarwin's PDUSBHIDDevice::setReport
                    // passes the buffer to USB SET_REPORT as-is, so it must
                    // include the report ID (like Linux usbhid does).
                    let scalar_input: [u64; 3] = [2, report_id as u64, 0];
                    // SAFETY: buffers valid for call duration.
                    let rc = unsafe {
                        IOConnectCallMethod(
                            conn,
                            13,
                            scalar_input.as_ptr(),
                            3,
                            message.as_ptr(),
                            message.len() as u32,
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                        )
                    };
                    if rc == 0 {
                        Ok(())
                    } else {
                        Err(PlatformError::Backend(format!(
                            "IOConnectCallMethod setReport failed: 0x{rc:08x}"
                        )))
                    }
                }
            }
        }
    }

    unsafe fn search_number(service: u32, key: &[u8]) -> Option<u32> {
        // SAFETY: called with valid key strings and a retained service.
        unsafe {
            let cf_key = CFStringCreateWithCString(
                ptr::null(),
                key.as_ptr() as *const i8,
                K_CF_STRING_ENCODING_UTF8,
            );
            if cf_key.is_null() {
                return None;
            }
            let prop = IORegistryEntrySearchCFProperty(
                service,
                K_IO_SERVICE_PLANE.as_ptr() as *const i8,
                cf_key,
                ptr::null(),
                K_REGISTRY_OPTIONS,
            );
            CFRelease(cf_key);
            if prop.is_null() {
                return None;
            }
            let mut value: u32 = 0;
            let ok = CFNumberGetValue(
                prop,
                K_CF_NUMBER_SINT32_TYPE,
                &mut value as *mut u32 as *mut c_void,
            );
            CFRelease(prop);
            if ok != 0 { Some(value) } else { None }
        }
    }

    impl Drop for HidRaw {
        fn drop(&mut self) {
            // SAFETY: closes the handle created in `new`.
            unsafe {
                match self.handle {
                    Handle::Device(dev) => {
                        IOHIDDeviceClose(dev, 0);
                        CFRelease(dev);
                    }
                    Handle::Service(conn) => {
                        // kIOHIDLibUserClientClose (selector 2), no inputs.
                        IOConnectCallMethod(
                            conn,
                            2,
                            ptr::null(),
                            0,
                            ptr::null(),
                            0,
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                            ptr::null_mut(),
                        );
                        IOServiceClose(conn);
                    }
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub use darwin::HidRaw;
