#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let folder = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    protodactyl_desktop::ui::run(folder);
}
