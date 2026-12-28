#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod config;
#[cfg(windows)]
mod surface;
#[cfg(windows)]
mod volume;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::run;
