//! What the system asks of every app.

/// Whether the person wants less motion everywhere.
#[cfg(target_os = "windows")]
pub fn reduces_motion() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(action: u32, size: u32, value: *mut i32, notify: u32) -> i32;
    }
    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    let mut animated: i32 = 1;
    // SAFETY: the call writes one BOOL, for which `animated` has room.
    let read = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut animated, 0) };
    read != 0 && animated == 0
}

#[cfg(not(target_os = "windows"))]
pub fn reduces_motion() -> bool {
    let (program, words, reduced) = if cfg!(target_os = "macos") {
        let words = ["read", "com.apple.universalaccess", "reduceMotion"];
        ("defaults", words, "1")
    } else {
        let words = ["get", "org.gnome.desktop.interface", "enable-animations"];
        ("gsettings", words, "false")
    };
    std::process::Command::new(program)
        .args(words)
        .output()
        .is_ok_and(|told| String::from_utf8_lossy(&told.stdout).trim() == reduced)
}
