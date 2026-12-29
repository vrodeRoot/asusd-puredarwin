#[cfg(target_os = "linux")]
include!("daemon_linux.inc");

#[cfg(not(target_os = "linux"))]
fn main() {
    asusd::darwin::run();
}
