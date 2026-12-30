#[cfg(target_os = "linux")]
mod linux {
use std::time::Duration;

use rusb::{Device, DeviceHandle};

use crate::error::{PlatformError, Result};

#[derive(Debug, PartialEq, Eq)]
pub struct USBRaw(DeviceHandle<rusb::GlobalContext>);

impl USBRaw {
    pub fn new(id_product: u16) -> Result<Self> {
        for device in rusb::devices()?.iter() {
            let device_desc = device.device_descriptor()?;
            if device_desc.vendor_id() == 0x0b05 && device_desc.product_id() == id_product {
                let handle = Self::get_dev_handle(&device)?;
                return Ok(Self(handle));
            }
        }

        Err(PlatformError::MissingFunction(format!(
            "USBRaw dev {} not found",
            id_product
        )))
    }

    fn get_dev_handle(
        device: &Device<rusb::GlobalContext>,
    ) -> Result<DeviceHandle<rusb::GlobalContext>> {
        // We don't expect this ID to ever change
        let device = device.open()?;
        device.reset()?;
        device.set_auto_detach_kernel_driver(true)?;
        device.claim_interface(0)?;
        Ok(device)
    }

    pub fn write_bytes(&self, message: &[u8]) -> Result<usize> {
        self.0
            .write_control(
                0x21,  // request_type
                0x09,  // request
                0x35e, // value
                0x00,  // index
                message,
                Duration::from_millis(200),
            )
            .map_err(PlatformError::USB)
    }
}

}
#[cfg(target_os = "linux")]
pub use linux::USBRaw;

/// Darwin stub for USB RAW devices (AniMe Matrix, Slash LED bar, SCSI LED,
/// XG Mobile). They use vendor control transfers that need the IOKit USB
/// interface; until that path is ported the CLI reports an explicit refusal.
#[cfg(not(target_os = "linux"))]
#[derive(Debug)]
pub struct USBRaw;

#[cfg(not(target_os = "linux"))]
impl USBRaw {
    pub fn new(id_product: u16) -> crate::error::Result<Self> {
        Err(crate::error::PlatformError::MissingFunction(format!(
            "USBRaw {id_product:04x} is not supported on this platform (AniMe/Slash/SCSI/XG Mobile)"
        )))
    }

    pub fn write_bytes(&self, _message: &[u8]) -> crate::error::Result<usize> {
        Err(crate::error::PlatformError::NotSupported)
    }
}

#[cfg(all(test, not(target_os = "linux")))]
mod tests {
    use super::USBRaw;
    use crate::error::PlatformError;

    #[test]
    fn darwin_usb_raw_is_explicitly_unsupported() {
        let err = USBRaw::new(0x193b).unwrap_err();
        assert!(err.to_string().contains("193b"));
        assert!(err.to_string().contains("not supported on this platform"));
        assert!(matches!(
            USBRaw.write_bytes(&USBRaw, &[0x5d, 0x00]),
            Err(PlatformError::NotSupported)
        ));
    }
}
