//! Was sich je System unterscheidet: Taste erfassen und Text einfügen.

use std::{path::PathBuf, sync::mpsc::Sender};

use tauri::AppHandle;

use crate::Event;

#[cfg(target_os = "linux")]
mod hold;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::Portal as Current;

#[cfg(not(target_os = "linux"))]
mod desktop;
#[cfg(not(target_os = "linux"))]
pub use desktop::Desktop as Current;

/// Wohin der Text soll. Terminals fügen nur mit Strg+Umschalt+V ein.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Program,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Terminal,
}

pub struct Setup {
    pub app: AppHandle,
    pub hotkey: String,
    /// Ordner für Daten, die das Programm selbst verwaltet.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub data_dir: PathBuf,
    /// Hierhin gehen `Event::Pressed`, `Event::Released` und `Event::Failed`.
    pub events: Sender<Event>,
}

pub trait Platform: Sized + Send + Sync + 'static {
    /// Legt das System die Taste in einem eigenen Dialog fest?
    const SYSTEM_HOTKEY_DIALOG: bool;

    fn start(setup: Setup) -> Self;

    /// Fügt den Text im aktiven Programm ein und wartet, bis das erledigt ist.
    fn insert(&self, text: &str, target: Target) -> Result<(), String>;

    /// Setzt die Taste oder öffnet den Systemdialog dafür.
    fn change_hotkey(&self, hotkey: &str) -> Result<(), String>;

    /// Die aktuelle Taste, so wie sie der Benutzer sehen soll.
    fn hotkey(&self) -> String;
}
