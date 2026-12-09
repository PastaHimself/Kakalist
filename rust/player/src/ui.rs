#![forbid(unsafe_code)]
#[cfg(target_os = "linux")]
#[path = "ui/linux.rs"]
mod linux;
#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    match linux::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("The optional X11 interface currently supports Linux only.");
    std::process::ExitCode::FAILURE
}
