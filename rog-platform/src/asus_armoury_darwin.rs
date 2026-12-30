//! Darwin stub for asus-armoury firmware attributes.
//!
//! The Linux `asus-armoury` sysfs interface does not exist on XNU; the types
//! are kept so configuration files remain compatible.

use std::sync::Arc;

use log::warn;
use serde::{Deserialize, Serialize};

use crate::backend::{PlatformBackend, default_backend};
use crate::error::PlatformError;

#[repr(u8)]
#[derive(
    Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash, Default,
)]
pub enum FirmwareAttribute {
    ApuMem = 0,
    CoresPerformance = 1,
    CoresEfficiency = 2,
    PptPl1Spl = 3,
    PptPl2Sppt = 4,
    PptPl3Fppt = 5,
    PptFppt = 6,
    PptApuSppt = 7,
    PptPlatformSppt = 8,
    NvDynamicBoost = 9,
    NvTempTarget = 10,
    DgpuBaseTgp = 11,
    DgpuTgp = 12,
    ChargeMode = 13,
    BootSound = 14,
    McuPowersave = 15,
    PanelOverdrive = 16,
    PanelHdMode = 17,
    EgpuConnected = 18,
    EgpuEnable = 19,
    DgpuDisable = 20,
    GpuMuxMode = 21,
    MiniLedMode = 22,
    PendingReboot = 23,
    #[default]
    None = 25,
    ScreenAutoBrightness = 26,
}

impl From<&str> for FirmwareAttribute {
    fn from(s: &str) -> Self {
        match s {
            "apu_mem" => Self::ApuMem,
            "cores_performance" => Self::CoresPerformance,
            "cores_efficiency" => Self::CoresEfficiency,
            "ppt_pl1_spl" => Self::PptPl1Spl,
            "ppt_pl2_sppt" => Self::PptPl2Sppt,
            "ppt_pl3_fppt" => Self::PptPl3Fppt,
            "ppt_fppt" => Self::PptFppt,
            "ppt_apu_sppt" => Self::PptApuSppt,
            "ppt_platform_sppt" => Self::PptPlatformSppt,
            "nv_dynamic_boost" => Self::NvDynamicBoost,
            "nv_temp_target" => Self::NvTempTarget,
            "nv_base_tgp" => Self::DgpuBaseTgp,
            "nv_tgp" => Self::DgpuTgp,
            "charge_mode" => Self::ChargeMode,
            "boot_sound" => Self::BootSound,
            "mcu_powersave" => Self::McuPowersave,
            "panel_overdrive" => Self::PanelOverdrive,
            "panel_hd_mode" => Self::PanelHdMode,
            "egpu_connected" => Self::EgpuConnected,
            "egpu_enable" => Self::EgpuEnable,
            "dgpu_disable" => Self::DgpuDisable,
            "gpu_mux_mode" => Self::GpuMuxMode,
            "mini_led_mode" => Self::MiniLedMode,
            "pending_reboot" => Self::PendingReboot,
            "screen_auto_brightness" => Self::ScreenAutoBrightness,
            _ => {
                warn!("Unknown firmware attribute: {s}");
                Self::None
            }
        }
    }
}

impl From<FirmwareAttribute> for &str {
    fn from(attr: FirmwareAttribute) -> Self {
        match attr {
            FirmwareAttribute::ApuMem => "apu_mem",
            FirmwareAttribute::CoresPerformance => "cores_performance",
            FirmwareAttribute::CoresEfficiency => "cores_efficiency",
            FirmwareAttribute::PptPl1Spl => "ppt_pl1_spl",
            FirmwareAttribute::PptPl2Sppt => "ppt_pl2_sppt",
            FirmwareAttribute::PptPl3Fppt => "ppt_pl3_fppt",
            FirmwareAttribute::PptFppt => "ppt_fppt",
            FirmwareAttribute::PptApuSppt => "ppt_apu_sppt",
            FirmwareAttribute::PptPlatformSppt => "ppt_platform_sppt",
            FirmwareAttribute::NvDynamicBoost => "nv_dynamic_boost",
            FirmwareAttribute::NvTempTarget => "nv_temp_target",
            FirmwareAttribute::DgpuBaseTgp => "nv_base_tgp",
            FirmwareAttribute::DgpuTgp => "nv_tgp",
            FirmwareAttribute::ChargeMode => "charge_mode",
            FirmwareAttribute::BootSound => "boot_sound",
            FirmwareAttribute::McuPowersave => "mcu_powersave",
            FirmwareAttribute::PanelOverdrive => "panel_overdrive",
            FirmwareAttribute::PanelHdMode => "panel_hd_mode",
            FirmwareAttribute::EgpuConnected => "egpu_connected",
            FirmwareAttribute::EgpuEnable => "egpu_enable",
            FirmwareAttribute::DgpuDisable => "dgpu_disable",
            FirmwareAttribute::GpuMuxMode => "gpu_mux_mode",
            FirmwareAttribute::MiniLedMode => "mini_led_mode",
            FirmwareAttribute::PendingReboot => "pending_reboot",
            FirmwareAttribute::ScreenAutoBrightness => "screen_auto_brightness",
            FirmwareAttribute::None => "none",
        }
    }
}

/// Darwin attributes backed by whitelisted ASUS WMI DevIDs.
///
/// TDP/PPT and charge_mode have no portable Darwin DevID, so they are not
/// listed here. The two GPU attributes are validated `0..=1` by the backend
/// and by the kext selector 7.
const DARWIN_ATTRS: [(&str, &str, bool); 3] = [
    (
        "dgpu_disable",
        "Disable the discrete GPU (1 = integrated only, 0 = dGPU enabled)",
        false,
    ),
    (
        "gpu_mux_mode",
        "GPU MUX mode (0 = Ultimate/dGPU, 1 = Optimus/hybrid)",
        false,
    ),
    (
        "egpu_connected",
        "Whether an XG Mobile / eGPU is connected (read-only)",
        true,
    ),
];

#[derive(Debug, Default, Clone)]
pub struct FirmwareAttributes {
    attributes: Vec<Attribute>,
}

#[derive(Clone)]
pub struct Attribute {
    name: String,
    help: String,
    read_only: bool,
    backend: Arc<dyn PlatformBackend>,
}

impl Attribute {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn help(&self) -> &str {
        &self.help
    }

    pub fn read_only(&self) -> bool {
        self.read_only
    }

    pub fn current_value(&self) -> Result<i32, PlatformError> {
        match self.backend.firmware_attr_get(&self.name)? {
            Some(v) => Ok(v),
            None => Err(PlatformError::AttrNotFound(self.name.clone())),
        }
    }

    pub fn set_current_value(&self, v: i32) -> Result<(), PlatformError> {
        if self.read_only {
            return Err(PlatformError::Backend(format!(
                "firmware attribute {} is read-only",
                self.name
            )));
        }
        self.backend.firmware_attr_set(&self.name, v)
    }
}

impl std::fmt::Debug for Attribute {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Attribute")
            .field("name", &self.name)
            .field("read_only", &self.read_only)
            .finish()
    }
}

impl Default for Attribute {
    fn default() -> Self {
        Self {
            name: String::new(),
            help: String::new(),
            read_only: true,
            backend: default_backend(),
        }
    }
}

impl FirmwareAttributes {
    pub fn new() -> Self {
        let backend = default_backend();
        let attributes = DARWIN_ATTRS
            .iter()
            .map(|(name, help, read_only)| Attribute {
                name: (*name).to_string(),
                help: (*help).to_string(),
                read_only: *read_only,
                backend: backend.clone(),
            })
            .collect();
        Self { attributes }
    }

    pub fn attributes(&self) -> &Vec<Attribute> {
        &self.attributes
    }

    pub fn get(&self, attr: FirmwareAttribute) -> Option<&Attribute> {
        let name: &str = attr.into();
        self.attributes.iter().find(|a| a.name == name)
    }

    pub fn attr_mut(&mut self, attr: FirmwareAttribute) -> Option<&mut Attribute> {
        let name: &str = attr.into();
        self.attributes.iter_mut().find(|a| a.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn darwin_attributes_are_listed() {
        let attrs = FirmwareAttributes::new();
        let names: Vec<&str> = attrs.attributes().iter().map(|a| a.name()).collect();
        assert!(names.contains(&"dgpu_disable"));
        assert!(names.contains(&"gpu_mux_mode"));
        assert!(names.contains(&"egpu_connected"));
        assert!(attrs.get(FirmwareAttribute::DgpuDisable).is_some());
        assert!(attrs.get(FirmwareAttribute::PptPl1Spl).is_none());
        let egpu = attrs.get(FirmwareAttribute::EgpuConnected).unwrap();
        assert!(egpu.read_only());
        assert!(egpu.set_current_value(1).is_err());
    }
}
