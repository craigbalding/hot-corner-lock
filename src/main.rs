#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
#![deny(unsafe_op_in_unsafe_fn)]

#[cfg(any(windows, test))]
mod core;
#[cfg(windows)]
mod windows;

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    if let Err(error) = windows::run() {
        eprintln!("hot-corner-lock: {error}");
        return std::process::ExitCode::FAILURE;
    }
    #[cfg(not(windows))]
    {
        eprintln!("hot-corner-lock requires Windows");
        std::process::ExitCode::FAILURE
    }
    #[cfg(windows)]
    std::process::ExitCode::SUCCESS
}
