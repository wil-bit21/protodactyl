use super::shell::Shell;
use super::theme;
use crate::project::settings::Settings;
use gpui::prelude::*;
use gpui::{
    App, Bounds, KeyBinding, Menu, MenuItem, TitlebarOptions, WindowBounds, WindowOptions, actions,
    point, px, size,
};
use gpui_component::Root;
use std::path::PathBuf;
use std::time::Duration;

actions!(protodactyl, [OpenFolder, Undo, Redo, Quit]);

const SIZE: (f32, f32) = (1440.0, 900.0);
const LEAST: (f32, f32) = (820.0, 560.0);

pub fn set_up(cx: &mut App) {
    gpui_component::init(cx);
    theme::install_fonts(cx);
    cx.on_action(|_: &Quit, cx| cx.quit());
    let mac = cfg!(target_os = "macos");
    let open = if mac { "cmd-o" } else { "ctrl-o" };
    cx.bind_keys([KeyBinding::new(open, OpenFolder, Some("Shell"))]);
    if mac {
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-z", Undo, Some("Shell")),
            KeyBinding::new("cmd-shift-z", Redo, Some("Shell")),
        ]);
        cx.set_menus([
            Menu::new("Protodactyl").items([MenuItem::action("Quit Protodactyl", Quit)]),
            Menu::new("File").items([MenuItem::action("Open project...", OpenFolder)]),
            Menu::new("Edit").items([
                MenuItem::action("Undo", Undo),
                MenuItem::action("Redo", Redo),
            ]),
        ]);
    }
}

/// `PROTODACTYL_WINDOW=1000x700` opens the window at that size behind the others, for
/// taking pictures of it.
fn wanted_size() -> Option<(f32, f32)> {
    let text = std::env::var("PROTODACTYL_WINDOW").ok()?;
    let (width, height) = text.split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

/// Opens the window and runs until it is closed.
pub fn run(folder: Option<PathBuf>) {
    gpui_platform::application().run(move |cx: &mut App| {
        set_up(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let wanted = wanted_size();
        let (width, height) = wanted.unwrap_or(SIZE);
        let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(LEAST.0), px(LEAST.1))),
            titlebar: Some(TitlebarOptions {
                title: Some("Protodactyl".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(14.0), px(15.0))),
            }),
            app_id: Some("protodactyl".into()),
            focus: wanted.is_none(),
            inactive_frame_interval: wanted.map_or(Some(Duration::from_millis(33)), |_| None),
            ..WindowOptions::default()
        };
        let opened = cx.open_window(options, |window, cx| {
            let shell = cx.new(|cx| Shell::new(folder, Settings::load(), window, cx));
            cx.new(|cx| Root::new(shell, window, cx))
        });
        cx.spawn(async move |cx| {
            if let Err(error) = opened.await {
                eprintln!("The window did not open: {error}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        if wanted.is_none() {
            cx.activate(true);
        }
    });
}
