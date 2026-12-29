#[cfg(any(windows, target_os = "macos"))]
mod app;
#[cfg(any(windows, target_os = "macos"))]
mod audio;
#[cfg(any(windows, target_os = "macos"))]
mod config;

#[cfg(windows)]
mod surface;
#[cfg(windows)]
mod volume;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(windows)]
pub use windows::run;

#[cfg(target_os = "macos")]
pub use macos::run;

#[cfg(not(any(windows, target_os = "macos")))]
pub fn run() {
    eprintln!("NyanTouch currently supports Windows and macOS.");
}
