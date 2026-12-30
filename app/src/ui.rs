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
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, Wry,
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
    model::MODELS,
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
    /// Zählt Statuswechsel, damit eine alte Fehlermeldung keine neue Anzeige löscht.
    changes: AtomicU64,
}

#[derive(Clone, Serialize)]
struct StatusView {
    kind: &'static str,
    text: String,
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
    // Unten in der Mitte. Wayland ignoriert das und entscheidet selbst.
    if let Some(monitor) = overlay.primary_monitor()? {
        let size = monitor.size().to_logical::<f64>(monitor.scale_factor());
        overlay.set_position(tauri::LogicalPosition::new(
            (size.width - OVERLAY_WIDTH) / 2.0,
            size.height - OVERLAY_HEIGHT - 80.0,
        ))?;
    }

    app.manage(Ui {
        tray,
        line,
        status: Mutex::new(Status::Ready),
        changes: AtomicU64::new(0),
    });
    Ok(())
}

pub fn show(app: &AppHandle, status: Status) {
    let ui = app.state::<Ui>();
    let change = ui.changes.fetch_add(1, Ordering::SeqCst) + 1;
    let previous = std::mem::replace(&mut *ui.status.lock().unwrap(), status.clone());
    if let Status::Failed(e) = &status {
        log(&format!("Fehler: {e}"));
        let app = app.clone();
        thread::spawn(move || {
            thread::sleep(ERROR_TIME);
            if app.state::<Ui>().changes.load(Ordering::SeqCst) == change {
                show(&app, Status::Ready);
            }
        });
    }
    if let Err(e) = render(app, &ui, &previous, &status) {
        log(&format!("Anzeige: {e}"));
    }
}

/// Nach getaner Arbeit; eine inzwischen begonnene neue Aufnahme hat Vorrang.
pub fn finish(app: &AppHandle, result: Result<(), String>) {
    let listening = *app.state::<Ui>().status.lock().unwrap() == Status::Listening;
    match result {
        Err(e) => show(app, Status::Failed(e)),
        Ok(()) if !listening => show(app, Status::Ready),
        Ok(()) => {}
    }
}

fn render(app: &AppHandle, ui: &Ui, previous: &Status, status: &Status) -> tauri::Result<()> {
    let text = status.text();
    let title = format!("Redewelle: {text}");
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
    app.emit(
        "status",
        StatusView {
            kind: status.kind(),
            text,
        },
    )?;
    if let Some(overlay) = app.get_webview_window("overlay") {
        // Der Download steht im Tray und im Einstellungsfenster, er soll nicht stören.
        match status {
            Status::Ready | Status::Downloading(_) => overlay.hide()?,
            _ => overlay.show()?,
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
pub struct SettingsView {
    hotkey: String,
    system_hotkey_dialog: bool,
    microphone: Option<String>,
    microphones: Vec<Microphone>,
    autostart: bool,
    model: String,
    /// Kennung und Beschriftung.
    models: Vec<(&'static str, &'static str)>,
    status: StatusView,
}

#[tauri::command(async)]
pub fn settings(app: AppHandle) -> Result<SettingsView, String> {
    let state = app.state::<State>();
    let status = app.state::<Ui>().status.lock().unwrap().clone();
    // Nur einmal sperren: Mehrere Sperren in einem Ausdruck gelten bis zu dessen Ende und
    // blockieren sich gegenseitig.
    let config = state.config.lock().unwrap().clone();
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
        models: MODELS.iter().map(|m| (m.id, m.label)).collect(),
        status: StatusView {
            kind: status.kind(),
            text: status.text(),
        },
    })
}

#[tauri::command(async)]
pub fn set_microphone(app: AppHandle, id: Option<String>) -> Result<(), String> {
    let state = app.state::<State>();
    let mut config = state.config.lock().unwrap();
    config.microphone = id;
    config
        .save(&state.config_path)
        .map_err(|e| format!("Einstellungen nicht gespeichert: {e}"))
}

#[tauri::command(async)]
pub fn set_model(app: AppHandle, id: String) -> Result<(), String> {
    let state = app.state::<State>();
    {
        let mut config = state.config.lock().unwrap();
        config.model = id;
        config
            .save(&state.config_path)
            .map_err(|e| format!("Einstellungen nicht gespeichert: {e}"))?;
    }
    // Gleich laden, damit der Download nicht erst beim nächsten Diktat beginnt.
    state.jobs.send(Job::Prepare).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    apply_autostart(&app, enabled)?;
    let state = app.state::<State>();
    let mut config = state.config.lock().unwrap();
    config.autostart = enabled;
    config
        .save(&state.config_path)
        .map_err(|e| format!("Einstellungen nicht gespeichert: {e}"))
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
    let mut config = state.config.lock().unwrap();
    config.hotkey = hotkey;
    config
        .save(&state.config_path)
        .map_err(|e| format!("Einstellungen nicht gespeichert: {e}"))
}
