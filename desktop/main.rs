#![cfg_attr(not(test), windows_subsystem = "windows")]
mod app;
mod audio;
mod background;
mod editor;
mod migration;
mod model;
mod network;
mod panel;
mod platform;
mod render;
mod ui;

fn main() {
    if let Err(error) = app::run() {
        let args: Vec<String> = std::env::args().collect();
        if let Some(i) = args.iter().position(|a| {
            a == "--smoke"
                || a == "--snapshot"
                || a == "--benchmark"
                || a == "--network-probe"
                || a == "--panel-benchmark"
        }) {
            if let Some(path) = args.get(i + 1) {
                let path = std::path::Path::new(path);
                let _ = std::fs::create_dir_all(path);
                let _ = std::fs::write(path.join("error.txt"), &error);
            }
            std::process::exit(1);
        }
        platform::show_error(std::ptr::null_mut(), &error);
        std::process::exit(1);
    }
}
