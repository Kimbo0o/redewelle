//! Einstellungen als JSON-Datei im Konfigurationsordner des Benutzers.

use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};

pub const DEFAULT_HOTKEY: &str = "F6";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Unter Linux nur der Vorschlag für den Systemdialog, dort entscheidet GNOME.
    pub hotkey: String,
    /// Kennung des Mikrofons, `None` steht für das Standardmikrofon.
    pub microphone: Option<String>,
    /// Kennung aus `model::MODELS`.
    pub model: String,
    /// Beim Anmelden starten.
    pub autostart: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: DEFAULT_HOTKEY.into(),
            microphone: None,
            model: crate::model::DEFAULT_MODEL.into(),
            autostart: true,
        }
    }
}

impl Config {
    /// Fehlt die Datei oder ist sie beschädigt, gelten die Standardwerte.
    pub fn load(path: &Path) -> Self {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                crate::log(&format!("Einstellungen unlesbar, nutze Standardwerte: {e}"));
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
            microphone: Some("pulseaudio:mikro".into()),
            model: "base".into(),
            autostart: false,
        };
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path), config);
        fs::write(&path, "{kaputt").unwrap();
        assert_eq!(Config::load(&path), Config::default());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_fields_use_defaults() {
        let config: Config = serde_json::from_str(r#"{"microphone":"a"}"#).unwrap();
        assert_eq!(config.hotkey, DEFAULT_HOTKEY);
        assert!(config.autostart);
    }
}
