//! Darwin stub for CPU frequency/EPP controls (Linux cpufreq sysfs only).

use log::warn;
use serde::{Deserialize, Serialize};

use crate::error::{PlatformError, Result};
use crate::platform::PlatformProfile;

#[derive(Debug, Clone)]
pub struct CPUControl;

impl CPUControl {
    pub fn new() -> Result<Self> {
        Err(PlatformError::NotSupported)
    }

    pub fn get_governor(&self) -> Result<CPUGovernor> {
        Err(PlatformError::NotSupported)
    }

    pub fn get_available_governors(&self) -> Result<Vec<CPUGovernor>> {
        Ok(Vec::new())
    }

    pub fn set_governor(&self, _gov: CPUGovernor) -> Result<()> {
        Err(PlatformError::NotSupported)
    }

    pub fn get_epp(&self) -> Result<CPUEPP> {
        Err(PlatformError::NotSupported)
    }

    pub fn get_available_epp(&self) -> Result<Vec<CPUEPP>> {
        Ok(Vec::new())
    }

    pub fn set_epp(&self, _epp: CPUEPP) -> Result<()> {
        Err(PlatformError::NotSupported)
    }
}

#[derive(Deserialize, Serialize, Debug, PartialEq, PartialOrd, Clone, Copy)]
pub enum CPUGovernor {
    Performance = 0,
    Powersave = 1,
    BadValue = 2,
}

impl From<&str> for CPUGovernor {
    fn from(s: &str) -> Self {
        match s {
            "performance" => Self::Performance,
            "powersave" => Self::Powersave,
            _ => Self::BadValue,
        }
    }
}

impl From<CPUGovernor> for String {
    fn from(g: CPUGovernor) -> Self {
        match g {
            CPUGovernor::Performance => "performance".to_string(),
            CPUGovernor::Powersave => "powersave".to_string(),
            CPUGovernor::BadValue => "bad_value".to_string(),
        }
    }
}

#[repr(u32)]
#[derive(
    Deserialize, Serialize, Default, Debug, PartialEq, PartialOrd, Clone, Copy,
)]
pub enum CPUEPP {
    #[default]
    Default = 0,
    Performance = 1,
    BalancePerformance = 2,
    BalancePower = 3,
    Power = 4,
}

impl From<PlatformProfile> for CPUEPP {
    fn from(value: PlatformProfile) -> Self {
        match value {
            PlatformProfile::Balanced => CPUEPP::BalancePerformance,
            PlatformProfile::Performance => CPUEPP::Performance,
            PlatformProfile::Quiet => CPUEPP::Power,
            PlatformProfile::LowPower => CPUEPP::Power,
            PlatformProfile::Custom => CPUEPP::BalancePower,
        }
    }
}

impl From<&str> for CPUEPP {
    fn from(s: &str) -> Self {
        match s {
            "default" => Self::Default,
            "performance" => Self::Performance,
            "balance_performance" => Self::BalancePerformance,
            "balance_power" => Self::BalancePower,
            "power" => Self::Power,
            _ => Self::Default,
        }
    }
}

impl From<CPUEPP> for String {
    fn from(g: CPUEPP) -> Self {
        match g {
            CPUEPP::Default => "default".to_string(),
            CPUEPP::Performance => "performance".to_string(),
            CPUEPP::BalancePerformance => "balance_performance".to_string(),
            CPUEPP::BalancePower => "balance_power".to_string(),
            CPUEPP::Power => "power".to_string(),
        }
    }
}

impl From<i32> for CPUEPP {
    fn from(value: i32) -> Self {
        match value {
            0 => Self::Default,
            1 => Self::Performance,
            2 => Self::BalancePerformance,
            3 => Self::BalancePower,
            4 => Self::Power,
            _ => Self::Default,
        }
    }
}

impl From<CPUEPP> for i32 {
    fn from(value: CPUEPP) -> Self {
        value as i32
    }
}

fn sysctl_bytes(name: &str) -> Option<Vec<u8>> {
    use std::ffi::CString;
    let cname = CString::new(name).ok()?;
    let mut len: libc::size_t = 0;
    // SAFETY: valid NUL-terminated string; first call queries the size only.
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
    // SAFETY: buffer is `len` bytes long and owned for the call.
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
    buf.truncate(len as usize);
    Some(buf)
}

fn sysctl_string(name: &str) -> Option<String> {
    let mut buf = sysctl_bytes(name)?;
    while buf.last() == Some(&0) {
        buf.pop();
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn sysctl_u64(name: &str) -> Option<u64> {
    let buf = sysctl_bytes(name)?;
    match buf.len() {
        8 => Some(u64::from_ne_bytes(buf.try_into().ok()?)),
        4 => Some(u32::from_ne_bytes(buf.try_into().ok()?) as u64),
        _ => None,
    }
}

pub fn get_cpu_model() -> String {
    if let Some(model) = sysctl_string("machdep.cpu.brand_string")
        .filter(|s| !s.trim().is_empty())
    {
        return model;
    }
    if let Some(model) = sysctl_string("hw.model").filter(|s| !s.trim().is_empty()) {
        return model;
    }
    let mut uts: libc::utsname = unsafe { std::mem::zeroed() };
    // SAFETY: uname fills the provided buffer.
    if unsafe { libc::uname(&mut uts) } == 0 {
        let machine = unsafe { std::ffi::CStr::from_ptr(uts.machine.as_ptr()) };
        return machine.to_string_lossy().into_owned();
    }
    let board = crate::backend::default_backend().board_name();
    let _ = warn!("CPU model query on Darwin failed; board={board}");
    "Unknown".to_string()
}

pub fn get_cpu_temp() -> f32 {
    // On Darwin the only portable source is the ASUS WMI thermal sensor.
    crate::backend::default_backend()
        .cpu_temp()
        .unwrap_or(-1.0)
}

pub fn get_cpu_frequency_mhz() -> f32 {
    let hz = sysctl_u64("hw.cpufrequency")
        .or_else(|| sysctl_u64("hw.cpufrequency_max"))
        .unwrap_or(0);
    hz as f32 / 1_000_000.0
}

/// Parse `vm_stat` output (`Pages free`, `Pages active`, ...) into a usage
/// percentage. Returns `None` when the output is missing or malformed.
fn ram_pct_from_vm_stat(output: &str, total_bytes: u64, page_size: u64) -> Option<f32> {
    if total_bytes == 0 || page_size == 0 {
        return None;
    }
    let page_field = |key: &str| -> Option<u64> {
        output.lines().find_map(|line| {
            let line = line.trim();
            let rest = line.strip_prefix(key)?;
            let digits: String = rest
                .trim_start_matches(|c: char| !c.is_ascii_digit())
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            digits.parse::<u64>().ok()
        })
    };
    let free = page_field("Pages free")?;
    let inactive = page_field("Pages inactive").unwrap_or(0);
    let speculative = page_field("Pages speculative").unwrap_or(0);
    let reclaimable = free.saturating_add(inactive).saturating_add(speculative);
    let total_pages = total_bytes / page_size;
    if total_pages == 0 {
        return None;
    }
    let used = total_pages.saturating_sub(reclaimable);
    Some((used as f32 * 100.0 / total_pages as f32).clamp(0.0, 100.0))
}

pub fn get_ram_usage_pct() -> f32 {
    let total = match sysctl_u64("hw.memsize") {
        Some(v) if v > 0 => v,
        _ => return 0.0,
    };
    let page_size = sysctl_u64("hw.pagesize").unwrap_or(4096);
    if let Ok(out) = std::process::Command::new("vm_stat").output()
        && out.status.success()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(pct) = ram_pct_from_vm_stat(&text, total, page_size) {
            return pct;
        }
    }
    warn!("RAM usage: vm_stat output unavailable on Darwin");
    0.0
}

#[cfg(test)]
mod tests {
    use super::ram_pct_from_vm_stat;

    #[test]
    fn vm_stat_parser() {
        let out = "Mach Virtual Memory Statistics: (page size of 4096 bytes)\n\
Pages free:                               1000.\n\
Pages active:                             2000.\n\
Pages inactive:                           500.\n\
Pages speculative:                        500.\n\
Pages wired down:                         1000.\n";
        let pct = ram_pct_from_vm_stat(out, 4096 * 5000, 4096).unwrap();
        assert!((pct - 60.0).abs() < 0.01, "pct={pct}");
    }
}
