#[cfg(target_os = "linux")]
use log::warn;

#[derive(Debug, Default, PartialEq, Eq, PartialOrd, Clone)]
pub struct DMIID {
    pub id_model: String,
    pub dmi_family: String,
    pub dmi_vendor: String,
    pub board_name: String,
    pub board_vendor: String,
    pub bios_date: String,
    pub bios_release: String,
    pub bios_vendor: String,
    pub bios_version: String,
    pub product_family: String,
    pub product_name: String,
}

#[cfg(target_os = "linux")]
impl DMIID {
    pub fn new() -> Result<Self, String> {
        let mut enumerator = udev::Enumerator::new().map_err(|err| {
            warn!("{}", err);
            format!("dmi enumerator failed: {err}")
        })?;

        enumerator.match_subsystem("dmi").map_err(|err| {
            warn!("{}", err);
            format!("dmi match_subsystem failed: {err}")
        })?;

        let mut result = enumerator.scan_devices().map_err(|err| {
            warn!("{}", err);
            format!("dmi scan_devices failed: {err}")
        })?;

        if let Some(device) = (result).next() {
            let attr = |name: &str| {
                device
                    .attribute_value(name)
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Unknown".to_string())
            };
            let prop = |name: &str| {
                device
                    .property_value(name)
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Unknown".to_string())
            };
            return Ok(Self {
                id_model: prop("ID_MODEL"),
                dmi_family: prop("DMI_FAMILY"),
                dmi_vendor: prop("DMI_VENDOR"),
                board_name: attr("board_name"),
                board_vendor: attr("board_vendor"),
                bios_date: attr("bios_date"),
                bios_release: attr("bios_release"),
                bios_vendor: attr("bios_vendor"),
                bios_version: attr("bios_version"),
                product_family: attr("product_family"),
                product_name: attr("product_name"),
            });
        }
        Err("dmi not found".into())
    }
}

#[cfg(target_os = "macos")]
mod darwin {
    use super::*;

    /// Read a string-valued `sysctl` such as `hw.model`.
    pub fn sysctl_string(name: &str) -> Option<String> {
        use std::ffi::CString;
        let cname = CString::new(name).ok()?;
        let mut len: libc::size_t = 0;
        // SAFETY: `cname` is a valid NUL-terminated string and the first call
        // only asks for the required buffer size.
        let rc = unsafe {
            libc::sysctlbyname(
                cname.as_ptr(),
                std::ptr::null_mut(),
                &mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 || len == 0 {
            return None;
        }
        let mut buf = vec![0u8; len];
        let rc = unsafe {
            libc::sysctlbyname(
                cname.as_ptr(),
                buf.as_mut_ptr() as *mut libc::c_void,
                &mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 {
            return None;
        }
        // Trim trailing NULs before converting.
        while buf.last() == Some(&0) {
            buf.pop();
        }
        Some(String::from_utf8_lossy(&buf).into_owned())
    }

    /// Read IOPlatformExpertDevice properties through `ioreg`.
    fn ioreg_props() -> std::collections::HashMap<String, String> {
        let mut map = std::collections::HashMap::new();
        let out = match std::process::Command::new("ioreg")
            .args(["-rd1", "-c", "IOPlatformExpertDevice"])
            .output()
        {
            Ok(o) if o.status.success() => o.stdout,
            _ => return map,
        };
        // ioreg output lines look like: `"board-id" = <"Mac-...">` or
        // `"IOPlatformProductName" = <"ROG Zephyrus G15">`.
        let text = String::from_utf8_lossy(&out);
        for line in text.lines() {
            let line = line.trim();
            let Some((key, rest)) = line.split_once(" = ") else {
                continue;
            };
            let key = key.trim_matches('"').to_string();
            let value = rest
                .trim()
                .trim_start_matches('<')
                .trim_end_matches('>')
                .trim_matches('"')
                .to_string();
            if !key.is_empty() && !value.is_empty() {
                map.insert(key, value);
            }
        }
        map
    }

    fn pick(props: &std::collections::HashMap<String, String>, keys: &[&str]) -> Option<String> {
        for key in keys {
            if let Some(v) = props.get(*key)
                && !v.is_empty()
            {
                return Some(v.clone());
            }
        }
        None
    }

    pub fn dmi() -> Result<DMIID, String> {
        let props = ioreg_props();
        let model = sysctl_string("hw.model");
        // Allow deterministic model override for QEMU/emulation tests.
        let mock_board = std::env::var("ROG_MOCK_BOARD").ok();

        let board = mock_board
            .clone()
            .or_else(|| pick(&props, &["board-id", "IOPlatformBoardID", "model"]))
            .or_else(|| model.clone())
            .unwrap_or_else(|| "Unknown".to_string());
        let product = mock_board
            .or_else(|| pick(&props, &["IOPlatformProductName", "product-name", "model"]))
            .or_else(|| model.clone())
            .unwrap_or_else(|| "Unknown".to_string());
        let vendor = pick(&props, &["manufacturer", "IOPlatformManufacturer"])
            .unwrap_or_else(|| "ASUSTeK COMPUTER INC.".to_string());
        let family = pick(&props, &["IOPlatformProductFamily", "product-family"])
            .unwrap_or_else(|| "Unknown".to_string());

        if board == "Unknown" && product == "Unknown" {
            return Err("DMI/IOPlatformExpertDevice not available".into());
        }
        Ok(DMIID {
            id_model: product.clone(),
            dmi_family: family.clone(),
            dmi_vendor: vendor.clone(),
            board_name: board,
            board_vendor: vendor,
            bios_date: "Unknown".to_string(),
            bios_release: "Unknown".to_string(),
            bios_vendor: "Unknown".to_string(),
            bios_version: sysctl_string("kern.osversion").unwrap_or_else(|| "Unknown".into()),
            product_family: family,
            product_name: product,
        })
    }
}

#[cfg(target_os = "macos")]
impl DMIID {
    pub fn new() -> Result<Self, String> {
        darwin::dmi()
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
impl DMIID {
    pub fn new() -> Result<Self, String> {
        Err("DMI not supported on this platform".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn mock_board_override() {
        unsafe {
            std::env::set_var("ROG_MOCK_BOARD", "ROG-TEST-BOARD");
        }
        let dmi = DMIID::new().unwrap();
        assert_eq!(dmi.board_name, "ROG-TEST-BOARD");
        assert_eq!(dmi.product_name, "ROG-TEST-BOARD");
        unsafe {
            std::env::remove_var("ROG_MOCK_BOARD");
        }
    }

    #[test]
    #[ignore = "Does not run in docker images"]
    fn dmi_sysfs_properties_not_unknown() {
        let dmi = DMIID::new().unwrap();

        assert_ne!(dmi.id_model, "Unknown".to_string());
        assert_ne!(dmi.board_name, "Unknown".to_string());
        assert_ne!(dmi.product_name, "Unknown".to_string());
    }
}
