//! macOS und Windows: globale Taste über Tauri, Einfügen über Zwischenablage und Tastendruck.

use std::{
    sync::{Mutex, mpsc},
    thread,
    time::Duration,
};

use arboard::Clipboard;
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use super::{Platform, Setup, Target};
use crate::{Event, clipboard::Saved, log};

/// So lange darf das Zielprogramm brauchen, um die Zwischenablage zu lesen.
const PASTE_TIME: Duration = Duration::from_millis(300);

pub struct Desktop {
    app: AppHandle,
    hotkey: Mutex<String>,
    events: mpsc::Sender<Event>,
}

impl Desktop {
    fn register(&self, hotkey: &str) -> Result<(), String> {
        let events = self.events.clone();
        self.app
            .global_shortcut()
            .on_shortcut(hotkey, move |_, _, event| {
                let _ = events.send(match event.state() {
                    ShortcutState::Pressed => Event::Pressed(Target::Program),
                    ShortcutState::Released => Event::Released,
                });
            })
            .map_err(|e| format!("Taste {hotkey} ist nicht verfügbar: {e}"))
    }
}

impl Platform for Desktop {
    const SYSTEM_HOTKEY_DIALOG: bool = false;

    fn start(setup: Setup) -> Self {
        let desktop = Self {
            app: setup.app,
            hotkey: Mutex::new(setup.hotkey.clone()),
            events: setup.events,
        };
        if let Err(e) = desktop.register(&setup.hotkey) {
            let _ = desktop.events.send(Event::Failed(e));
        }
        desktop
    }

    fn insert(&self, text: &str, _: Target) -> Result<(), String> {
        let text = text.to_owned();
        let (done, result) = mpsc::channel();
        // macOS erlaubt die Abfrage der Tastaturbelegung nur im Hauptthread.
        self.app
            .run_on_main_thread(move || {
                let _ = done.send(paste(text));
            })
            .map_err(|e| e.to_string())?;
        result.recv().map_err(|e| e.to_string())?
    }

    fn change_hotkey(&self, hotkey: &str) -> Result<(), String> {
        let mut current = self.hotkey.lock().unwrap();
        // War die Taste beim Start anderweitig belegt, ist sie zwar eingestellt, wirkt aber nicht.
        let active = self.app.global_shortcut().is_registered(current.as_str());
        if active && *current == hotkey {
            return Ok(());
        }
        // Erst die neue Taste belegen, damit bei einem Fehler die alte bleibt.
        self.register(hotkey)?;
        if active {
            let _ = self.app.global_shortcut().unregister(current.as_str());
        }
        *current = hotkey.to_owned();
        Ok(())
    }

    fn hotkey(&self) -> String {
        self.hotkey.lock().unwrap().clone()
    }
}

fn paste(text: String) -> Result<(), String> {
    let mut clipboard = Clipboard::new().map_err(|e| format!("Zwischenablage: {e}"))?;
    let saved = Saved::take(&mut clipboard);
    clipboard
        .set_text(text)
        .map_err(|e| format!("Zwischenablage: {e}"))?;
    let pasted = press_paste();
    thread::sleep(PASTE_TIME);
    log(&format!(
        "Zwischenablage wiederherstellen: {}",
        saved.kind()
    ));
    if let Err(e) = saved.restore(&mut clipboard) {
        log(&format!("Zwischenablage nicht wiederhergestellt: {e}"));
    }
    pasted
}

fn press_paste() -> Result<(), String> {
    let error = |e: &dyn std::fmt::Display| format!("Einfügen fehlgeschlagen: {e}");
    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| error(&e))?;
    let modifier = if cfg!(target_os = "macos") {
        Key::Meta
    } else {
        Key::Control
    };
    enigo
        .key(modifier, Direction::Press)
        .map_err(|e| error(&e))?;
    let pressed = enigo.key(Key::Unicode('v'), Direction::Click);
    // Auch nach einem Fehler loslassen, sonst bleibt die Taste hängen.
    let released = enigo.key(modifier, Direction::Release);
    pressed.and(released).map_err(|e| error(&e))
}
