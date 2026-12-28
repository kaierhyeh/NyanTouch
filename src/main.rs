#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod math;
mod platform;
mod render;
mod species;
mod ui;

fn main() {
    platform::run();
}
