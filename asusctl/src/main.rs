#[cfg(target_os = "linux")]
include!("main_linux.inc");

#[cfg(not(target_os = "linux"))]
#[path = "anime_cli_darwin.rs"]
mod anime_cli;
#[cfg(not(target_os = "linux"))]
mod aura_cli;
#[cfg(not(target_os = "linux"))]
mod cli_opts;
#[cfg(not(target_os = "linux"))]
mod darwin_main;
#[cfg(not(target_os = "linux"))]
#[path = "fan_curve_cli_darwin.rs"]
mod fan_curve_cli;
#[cfg(not(target_os = "linux"))]
#[path = "scsi_cli_darwin.rs"]
mod scsi_cli;
#[cfg(not(target_os = "linux"))]
#[path = "slash_cli_darwin.rs"]
mod slash_cli;

#[cfg(not(target_os = "linux"))]
fn main() {
    darwin_main::run();
}
