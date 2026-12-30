use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const RECENT_LIMIT: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    pub fn next(self) -> ThemeChoice {
        match self {
            ThemeChoice::System => ThemeChoice::Light,
            ThemeChoice::Light => ThemeChoice::Dark,
            ThemeChoice::Dark => ThemeChoice::System,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub theme: ThemeChoice,
    /// Set only when it should differ from the rest of the system.
    pub reduce_motion: Option<bool>,
    pub recent: Vec<PathBuf>,
    pub recent_commands: Vec<String>,
    #[serde(skip)]
    pub file: Option<PathBuf>,
}

fn settings_file() -> Option<PathBuf> {
    let from = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let folder = if cfg!(target_os = "windows") {
        from("APPDATA")
    } else if cfg!(target_os = "macos") {
        from("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        from("XDG_CONFIG_HOME").or_else(|| from("HOME").map(|home| home.join(".config")))
    };
    Some(folder?.join("Protodactyl").join("desktop.json"))
}

impl Settings {
    pub fn load() -> Settings {
        settings_file().map(Settings::read).unwrap_or_default()
    }

    pub fn read(file: PathBuf) -> Settings {
        let known = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Settings {
            file: Some(file),
            ..known.unwrap_or_default()
        }
    }

    /// Saving is best effort: losing a preference must not stop the editor.
    pub fn save(&self) {
        let Some(file) = &self.file else { return };
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        if let Ok(text) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(file, text);
        }
    }

    pub fn opened(&mut self, root: &Path) {
        self.recent.retain(|known| known != root);
        self.recent.insert(0, root.into());
        self.recent.truncate(RECENT_LIMIT);
        self.save();
    }

    pub fn forget(&mut self, root: &Path) {
        self.recent.retain(|known| known != root);
        self.save();
    }

    pub fn ran(&mut self, command: &str) {
        self.recent_commands.retain(|known| known != command);
        self.recent_commands.insert(0, command.into());
        self.recent_commands.truncate(RECENT_LIMIT);
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_projects_stay_in_order_and_survive_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("deep/desktop.json");
        let mut settings = Settings::read(file.clone());
        for name in ["a", "b", "a"] {
            settings.opened(Path::new(name));
        }
        settings.theme = ThemeChoice::Dark;
        settings.save();
        let again = Settings::read(file);
        assert_eq!(again, settings);
        assert_eq!(again.recent, [PathBuf::from("a"), PathBuf::from("b")]);
    }
}
