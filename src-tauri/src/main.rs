#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(err) = atlas_lib::run() {
        eprintln!("failed to run Atlas desktop application: {err}");
        std::process::exit(1);
    }
}
