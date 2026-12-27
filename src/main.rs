#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cat;
mod math;
mod platform;
mod render;
mod ui;

fn main() {
    platform::run();
}
