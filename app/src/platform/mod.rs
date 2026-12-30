//! What differs per system: capturing the key and inserting text.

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

/// Where the text should go. Terminals only paste with Ctrl+Shift+V.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Program,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Terminal,
}

pub struct Setup {
    pub app: AppHandle,
    pub hotkey: String,
    /// Folder for data the program manages itself.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub data_dir: PathBuf,
    /// Receives `Event::Pressed`, `Event::Released` and `Event::Failed`.
    pub events: Sender<Event>,
}

pub trait Platform: Sized + Send + Sync + 'static {
    /// Does the system set the key in a dialog of its own?
    const SYSTEM_HOTKEY_DIALOG: bool;

    fn start(setup: Setup) -> Self;

    /// Inserts the text into the active program and waits until that is done.
    fn insert(&self, text: &str, target: Target) -> Result<(), String>;

    /// Sets the key or opens the system dialog for it.
    fn change_hotkey(&self, hotkey: &str) -> Result<(), String>;

    /// The current key as the user should see it.
    fn hotkey(&self) -> String;
}
