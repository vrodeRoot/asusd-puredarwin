#![deny(unused_must_use)]
#![allow(macro_expanded_macro_exports_accessed_by_absolute_paths)]
/// Configuration loading, saving
pub mod config;

#[cfg(target_os = "linux")]
pub const CONFIG_PATH_BASE: &str = "/etc/asusd/";
#[cfg(not(target_os = "linux"))]
pub const CONFIG_PATH_BASE: &str = "/usr/local/etc/asusd/";

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(not(target_os = "linux"))]
pub mod darwin;

#[cfg(target_os = "linux")]
include!("linux_root.inc");
