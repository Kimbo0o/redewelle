//! Tray-Symbol, Overlay und Einstellungsfenster.

use std::{
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Wry,
    image::Image,
    include_image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{TrayIcon, TrayIconBuilder},
};
use tauri_plugin_autostart::ManagerExt;

use crate::{
    Job, State,
    audio::{self, Microphone},
    log,
    model::{MODELS, Model},
    platform::{Current, Platform},
};

const READY: Image<'_> = include_image!("icons/tray-bereit.png");
const LISTENING: Image<'_> = include_image!("icons/tray-hoert-zu.png");
const WORKING: Image<'_> = include_image!("icons/tray-verarbeitet.png");

/// Samt durchsichtigem Rand für den Schatten.
const OVERLAY_WIDTH: f64 = 340.0;
const OVERLAY_HEIGHT: f64 = 90.0;
const ERROR_TIME: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Ready,
    Downloading(u64),
    Listening,
    Working,
    Failed(String),
}

impl Status {
    fn text(&self) -> String {
        match self {
            Self::Ready => "Bereit".into(),
            Self::Downloading(percent) => format!("Lädt Sprachmodell: {percent} %"),
            Self::Listening => "Hört zu".into(),
            Self::Working => "Verarbeitet".into(),
            Self::Failed(e) => e.clone(),
        }
    }

    fn icon(&self) -> Image<'static> {
        match self {
            Self::Ready | Self::Failed(_) => READY,
            Self::Listening => LISTENING,
            Self::Working | Self::Downloading(_) => WORKING,
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Downloading(_) | Self::Working => "working",
            Self::Listening => "listening",
            Self::Failed(_) => "failed",
        }
    }
}

struct Ui {
    tray: TrayIcon,
    line: MenuItem<Wry>,
    status: Mutex<Status>,
    /// Fehler eines Diktats, der während der nächsten Aufnahme auftrat.
    missed: Mutex<Option<String>>,
    /// Zählt Statuswechsel, damit eine alte Fehlermeldung keine neue Anzeige löscht.
    changes: AtomicU64,
}

#[derive(Clone, Serialize)]
struct StatusView {
    kind: &'static str,
    text: String,
}

impl From<&Status> for StatusView {
    fn from(status: &Status) -> Self {
        Self {
            kind: status.kind(),
            text: status.text(),
        }
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let line = MenuItem::with_id(app, "status", "Redewelle: Bereit", false, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Einstellungen …", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Beenden", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&line, &separator, &settings, &quit])?;
    let tray = TrayIconBuilder::with_id("redewelle")
        .icon_templated(READY)
        .tooltip("Redewelle: Bereit")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "settings" => open_settings(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;

    let overlay = WebviewWindowBuilder::new(app, "overlay", WebviewUrl::App("overlay.html".into()))
        .title("Redewelle")
        .inner_size(OVERLAY_WIDTH, OVERLAY_HEIGHT)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focusable(false)
        .focused(false)
        .visible(false)
        .build()?;
    // Ohne Rahmen kann der Benutzer die Größe ohnehin nicht ändern. Mit `resizable(false)`
    // vergrößert GTK das Fenster auf mindestens 200 Pixel Höhe.
    place(&overlay)?;

    app.manage(Ui {
        tray,
        line,
        status: Mutex::new(Status::Ready),
        missed: Mutex::new(None),
        changes: AtomicU64::new(0),
    });
    Ok(())
}

/// Unten in der Mitte des Hauptmonitors. Das wirkt unter Linux nur über XWayland (ADR 0005).
fn place(overlay: &WebviewWindow) -> tauri::Result<()> {
    if let Some(monitor) = overlay.primary_monitor()? {
        let (x, y) = overlay_position(*monitor.position(), *monitor.size(), monitor.scale_factor());
        overlay.set_position(PhysicalPosition::new(x, y))?;
    }
    Ok(())
}

fn overlay_position(
    origin: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    scale: f64,
) -> (f64, f64) {
    (
        f64::from(origin.x) + (f64::from(size.width) - OVERLAY_WIDTH * scale) / 2.0,
        f64::from(origin.y) + f64::from(size.height) - (OVERLAY_HEIGHT + 80.0) * scale,
    )
}

pub fn show(app: &AppHandle, status: Status) {
    change(app, |_| Some(status));
}

/// Fortschritt beim Laden des Modells. „Hört zu“ bleibt stehen, solange das Mikrofon aufnimmt.
pub fn show_download(app: &AppHandle, percent: u64) {
    change(app, |current| {
        (*current != Status::Listening).then_some(Status::Downloading(percent))
    });
}

/// Nach getaner Arbeit; eine inzwischen begonnene neue Aufnahme hat Vorrang.
pub fn finish(app: &AppHandle, result: Result<(), String>) {
    let ui = app.state::<Ui>();
    change(app, |current| {
        after_work(current, result, &mut ui.missed.lock().unwrap())
    });
}

/// Ein Fehler während einer Aufnahme wird gemerkt und erst nach ihr gezeigt.
fn after_work(
    current: &Status,
    result: Result<(), String>,
    missed: &mut Option<String>,
) -> Option<Status> {
    let error = result.err().or(missed.take());
    if *current == Status::Listening {
        *missed = error;
        return None;
    }
    Some(error.map_or(Status::Ready, Status::Failed))
}

fn change(app: &AppHandle, next: impl FnOnce(&Status) -> Option<Status>) {
    let ui = app.state::<Ui>();
    // Bis zum Ende gesperrt, damit sich zwei Wechsel auf dem Bildschirm nicht überholen.
    let mut current = ui.status.lock().unwrap();
    let Some(status) = next(&current) else {
        return;
    };
    let number = ui.changes.fetch_add(1, Ordering::SeqCst) + 1;
    if let Status::Failed(e) = &status {
        log(&format!("Fehler: {e}"));
        clear_later(app.clone(), number);
    }
    if let Err(e) = render(app, &ui, &current, &status) {
        log(&format!("Anzeige: {e}"));
    }
    *current = status;
}

/// Blendet einen Fehler wieder aus, wenn seitdem nichts anderes angezeigt wurde.
fn clear_later(app: AppHandle, number: u64) {
    thread::spawn(move || {
        thread::sleep(ERROR_TIME);
        let changes = &app.state::<Ui>().changes;
        change(&app, |_| {
            (changes.load(Ordering::SeqCst) == number).then_some(Status::Ready)
        });
    });
}

fn render(app: &AppHandle, ui: &Ui, previous: &Status, status: &Status) -> tauri::Result<()> {
    let view = StatusView::from(status);
    let title = format!("Redewelle: {}", view.text);
    if previous.kind() != status.kind() {
        let icon = Some(status.icon());
        // Ohne Farbe passt macOS das Symbol selbst an eine helle oder dunkle Menüleiste an.
        match status {
            Status::Ready | Status::Failed(_) => ui.tray.set_icon_templated(icon)?,
            _ => ui.tray.set_icon(icon)?,
        }
    }
    ui.tray.set_tooltip(Some(&title))?;
    ui.line.set_text(&title)?;
    app.emit("status", view)?;
    if let Some(overlay) = app.get_webview_window("overlay") {
        // Der Download steht im Tray und im Einstellungsfenster, er soll nicht stören.
        match status {
            Status::Ready | Status::Downloading(_) => overlay.hide()?,
            _ => {
                // Jedes Mal neu, denn Monitore kommen und gehen.
                if matches!(previous, Status::Ready | Status::Downloading(_)) {
                    place(&overlay)?;
                }
                overlay.show()?;
            }
        }
    }
    Ok(())
}

pub fn open_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("settings") {
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let app = app.clone();
    // Windows blockiert, wenn das Fenster direkt im Menü-Ereignis entsteht.
    thread::spawn(move || {
        let window = WebviewWindowBuilder::new(&app, "settings", WebviewUrl::default())
            .title("Redewelle – Einstellungen")
            .inner_size(520.0, 460.0)
            .resizable(false)
            .build();
        if let Err(e) = window {
            log(&format!("Einstellungsfenster: {e}"));
        }
    });
}

#[derive(Serialize)]
struct ModelView {
    id: &'static str,
    label: &'static str,
}

#[derive(Serialize)]
pub struct SettingsView {
    hotkey: String,
    system_hotkey_dialog: bool,
    microphone: Option<String>,
    microphones: Vec<Microphone>,
    autostart: bool,
    model: String,
    models: Vec<ModelView>,
    status: StatusView,
}

#[tauri::command(async)]
pub fn settings(app: AppHandle) -> Result<SettingsView, String> {
    let state = app.state::<State>();
    let status = StatusView::from(&*app.state::<Ui>().status.lock().unwrap());
    let config = state.config();
    Ok(SettingsView {
        hotkey: state
            .platform
            .get()
            .map(Platform::hotkey)
            .unwrap_or_default(),
        system_hotkey_dialog: Current::SYSTEM_HOTKEY_DIALOG,
        microphone: config.microphone,
        microphones: audio::microphones()?,
        autostart: config.autostart,
        model: config.model,
        models: MODELS
            .iter()
            .map(|Model { id, label, .. }| ModelView { id, label })
            .collect(),
        status,
    })
}

#[tauri::command(async)]
pub fn set_microphone(app: AppHandle, id: Option<String>) -> Result<(), String> {
    app.state::<State>()
        .update_config(|config| config.microphone = id)
}

#[tauri::command(async)]
pub fn set_model(app: AppHandle, id: String) -> Result<(), String> {
    let state = app.state::<State>();
    state.update_config(|config| config.model = id)?;
    // Gleich laden, damit der Download nicht erst beim nächsten Diktat beginnt.
    state.jobs.send(Job::Prepare).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    apply_autostart(&app, enabled)?;
    app.state::<State>()
        .update_config(|config| config.autostart = enabled)
}

pub fn apply_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let autostart = app.autolaunch();
    let result = if enabled {
        autostart.enable()
    } else if autostart.is_enabled().unwrap_or(false) {
        autostart.disable()
    } else {
        Ok(())
    };
    result.map_err(|e| format!("Autostart: {e}"))
}

#[tauri::command(async)]
pub fn change_hotkey(app: AppHandle, hotkey: String) -> Result<(), String> {
    let state = app.state::<State>();
    state
        .platform
        .get()
        .ok_or("Redewelle startet noch")?
        .change_hotkey(&hotkey)?;
    if Current::SYSTEM_HOTKEY_DIALOG {
        return Ok(());
    }
    state.update_config(|config| config.hotkey = hotkey)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_is_never_hidden() {
        let mut missed = None;
        let failed = Err("kaputt".to_owned());
        assert_eq!(after_work(&Status::Listening, failed, &mut missed), None);
        assert_eq!(after_work(&Status::Listening, Ok(()), &mut missed), None);
        // Nach der Aufnahme erscheint der Fehler genau einmal.
        let shown = after_work(&Status::Working, Ok(()), &mut missed);
        assert_eq!(shown, Some(Status::Failed("kaputt".into())));
        let shown = after_work(&Status::Working, Ok(()), &mut missed);
        assert_eq!(shown, Some(Status::Ready));
    }

    #[test]
    fn overlay_stays_on_its_monitor() {
        let size = PhysicalSize::new(1920, 1080);
        let place = |x, y, scale| overlay_position(PhysicalPosition::new(x, y), size, scale);
        assert_eq!(place(0, 0, 1.0), (790.0, 910.0));
        assert_eq!(place(2560, -200, 1.0), (3350.0, 710.0));
        assert_eq!(place(0, 0, 2.0), (620.0, 740.0));
    }
}
