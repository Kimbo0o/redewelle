//! Settings as a JSON file in the user's configuration folder.

use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};

use crate::i18n::Language;

pub const DEFAULT_HOTKEY: &str = "F6";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// On Linux only a suggestion for the system dialog, GNOME decides there.
    pub hotkey: String,
    /// ID of the microphone, `None` means the default microphone.
    pub microphone: Option<String>,
    /// Spoken language, independent of the user interface (ADR 0009).
    pub language: Language,
    /// ID from `model::MODELS`.
    pub model: String,
    /// Start at login.
    pub autostart: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: DEFAULT_HOTKEY.into(),
            microphone: None,
            language: Language::German,
            model: crate::model::DEFAULT_MODEL.into(),
            autostart: true,
        }
    }
}

impl Config {
    /// Falls back to the defaults if the file is missing or damaged.
    pub fn load(path: &Path) -> Self {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                crate::log(&format!("Settings unreadable, using defaults: {e}"));
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, serde_json::to_vec_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_loads() {
        let dir = std::env::temp_dir().join(format!("redewelle-config-{}", std::process::id()));
        let path = dir.join("config.json");
        let config = Config {
            hotkey: "Ctrl+F7".into(),
            microphone: Some("pulseaudio:mic".into()),
            language: Language::English,
            model: "base".into(),
            autostart: false,
        };
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path), config);
        fs::write(&path, "{broken").unwrap();
        assert_eq!(Config::load(&path), Config::default());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_fields_use_defaults() {
        let config: Config = serde_json::from_str(r#"{"microphone":"a"}"#).unwrap();
        assert_eq!(config.hotkey, DEFAULT_HOTKEY);
        assert_eq!(config.language, Language::German);
        assert!(config.autostart);
    }
}
