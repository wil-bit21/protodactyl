//! The window: everything that knows about GPUI.

mod app;
mod canvas;
mod command_form;
mod compare;
mod components;
mod details;
mod field;
mod flows;
mod icons;
mod imports;
mod insert;
mod interaction;
mod keys;
mod layers;
mod menu;
mod notice;
mod palette;
mod picker;
mod pictures;
mod platform;
pub mod preview;
mod properties;
mod schema;
mod screen_panel;
mod screens;
pub mod shell;
mod status;
mod theme;
mod tokens;
mod top_bar;
mod warnings;
mod welcome;
mod widgets;

pub use app::run;

#[cfg(test)]
mod tests;
