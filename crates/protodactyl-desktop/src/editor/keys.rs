//! The keyboard shortcuts, the same as in the web editor.

use super::Tool;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Stroke<'a> {
    pub key: &'a str,
    /// Ctrl, or Cmd on a Mac.
    pub command: bool,
    pub shift: bool,
    pub alt: bool,
    pub held: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Palette,
    Undo,
    Redo,
    Duplicate,
    Remove,
    Nudge(f64, f64),
    Pick(Tool),
    Frame,
    Mode,
    Closer,
    Further,
    Fit,
    FullSize,
    Play,
    Cancel,
}

const NUDGE: f64 = 1.0;
const FAR_NUDGE: f64 = 8.0;

pub fn command_of(stroke: Stroke) -> Option<Command> {
    let Stroke {
        key,
        command,
        shift,
        alt,
        held,
    } = stroke;
    if alt {
        return None;
    }
    if command {
        return match key {
            _ if held => None,
            "k" if !shift => Some(Command::Palette),
            "z" if shift => Some(Command::Redo),
            "z" => Some(Command::Undo),
            "y" if !shift && !cfg!(target_os = "macos") => Some(Command::Redo),
            "d" if !shift => Some(Command::Duplicate),
            _ => None,
        };
    }
    let step = if shift { FAR_NUDGE } else { NUDGE };
    match key {
        "left" => return Some(Command::Nudge(-step, 0.0)),
        "right" => return Some(Command::Nudge(step, 0.0)),
        "up" => return Some(Command::Nudge(0.0, -step)),
        "down" => return Some(Command::Nudge(0.0, step)),
        _ if held => return None,
        _ => {}
    }
    Some(match key {
        "escape" => Command::Cancel,
        "delete" | "backspace" => Command::Remove,
        "f" if shift => Command::Frame,
        "v" => Command::Pick(Tool::Select),
        "f" => Command::Pick(Tool::Frame),
        "r" => Command::Pick(Tool::Rect),
        "o" => Command::Pick(Tool::Ellipse),
        "t" => Command::Pick(Tool::Text),
        "i" => Command::Pick(Tool::Component),
        "m" => Command::Mode,
        "p" => Command::Play,
        "+" | "=" => Command::Closer,
        "-" | "_" => Command::Further,
        "0" => Command::Fit,
        "1" => Command::FullSize,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(key: &str) -> Stroke<'_> {
        Stroke {
            key,
            ..Stroke::default()
        }
    }

    #[test]
    fn letters_pick_tools_and_shift_f_toggles_the_frame() {
        assert_eq!(command_of(plain("r")), Some(Command::Pick(Tool::Rect)));
        let shifted = Stroke {
            shift: true,
            ..plain("f")
        };
        assert_eq!(command_of(shifted), Some(Command::Frame));
        assert_eq!(command_of(plain("q")), None);
    }

    #[test]
    fn only_arrows_repeat_while_held() {
        let held = |key| Stroke {
            held: true,
            ..plain(key)
        };
        assert_eq!(command_of(held("right")), Some(Command::Nudge(1.0, 0.0)));
        assert_eq!(command_of(held("delete")), None);
    }

    #[test]
    fn command_keys_do_not_fall_through_to_tools() {
        let with = |key, shift| Stroke {
            command: true,
            shift,
            ..plain(key)
        };
        assert_eq!(command_of(with("z", false)), Some(Command::Undo));
        assert_eq!(command_of(with("z", true)), Some(Command::Redo));
        assert_eq!(command_of(with("k", false)), Some(Command::Palette));
        assert_eq!(command_of(with("r", false)), None);
    }
}
