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

pub fn get_cpu_model() -> String {
    let mut info = Vec::new();
    let mut uts: libc::utsname = unsafe { std::mem::zeroed() };
    // SAFETY: uname fills the provided buffer.
    if unsafe { libc::uname(&mut uts) } == 0 {
        let machine = unsafe { std::ffi::CStr::from_ptr(uts.machine.as_ptr()) };
        info.push(machine.to_string_lossy().into_owned());
    }
    let cpu = crate::backend::default_backend().board_name();
    let _ = warn!("CPU model query on Darwin: {cpu}");
    info.join(" ")
}

pub fn get_cpu_temp() -> f32 {
    -1.0
}

pub fn get_cpu_frequency_mhz() -> f32 {
    0.0
}

pub fn get_ram_usage_pct() -> f32 {
    0.0
}
