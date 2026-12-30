//! Linux/Wayland über die Desktop-Portale (ADR 0003 und 0004).

use std::{
    fs,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    pin::pin,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use ashpd::{
    AppID,
    desktop::{
        PersistMode, Session,
        clipboard::{Clipboard, SetSelectionOptions},
        global_shortcuts::{GlobalShortcuts, NewShortcut, Shortcut},
        remote_desktop::{DeviceType, KeyState, RemoteDesktop, SelectDevicesOptions},
    },
};
use futures_util::StreamExt;
use tauri::async_runtime;
use tokio::{
    io::AsyncWriteExt,
    sync::{Notify, mpsc, oneshot},
    time::{sleep, timeout},
};

use super::{Platform, Setup};
use crate::{Event, clipboard::Saved, log};

const APP_ID: &str = "io.github.kimbo0o.whispr";
const SHORTCUT: &str = "zuhoeren";

const KEY_CONTROL: i32 = 0xffe3;
const KEY_V: i32 = 0x76;

const TEXT_TYPES: [&str; 4] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
];
pub struct Portal {
    hotkey: Arc<Mutex<String>>,
    configure: mpsc::UnboundedSender<()>,
    /// Bleibt offen, weil whispr den wiederhergestellten Inhalt selbst anbietet.
    clipboard: Mutex<Option<arboard::Clipboard>>,
    token_file: PathBuf,
}

impl Platform for Portal {
    const SYSTEM_HOTKEY_DIALOG: bool = true;

    fn start(setup: Setup) -> Self {
        let hotkey = Arc::new(Mutex::new(String::new()));
        let (configure, requests) = mpsc::unbounded_channel();
        let clipboard = arboard::Clipboard::new()
            .inspect_err(|e| log(&format!("Zwischenablage nicht wiederherstellbar: {e}")))
            .ok();
        let portal = Self {
            hotkey: Arc::clone(&hotkey),
            configure,
            clipboard: Mutex::new(clipboard),
            token_file: setup.data_dir.join("fernsteuerung.token"),
        };

        let token_file = portal.token_file.clone();
        async_runtime::spawn(async move {
            register(&setup.app).await;
            // Die Erlaubnis gleich beim ersten Start einholen, nicht mitten im Diktat.
            // Danach erst die Taste, damit nie zwei Systemdialoge gleichzeitig offen sind.
            if !token_file.exists()
                && let Err(e) = Paster::open(&token_file).await
            {
                log(&format!("Einfügen noch nicht erlaubt: {e}"));
            }
            let events = setup.events.clone();
            if let Err(e) = listen(setup, hotkey, requests).await {
                let _ = events.send(Event::Failed(format!("Taste nicht verfügbar: {e}")));
            }
        });
        portal
    }

    fn insert(&self, text: &str) -> Result<(), String> {
        let mut clipboard = self.clipboard.lock().unwrap();
        let saved = clipboard.as_mut().map(Saved::take);
        // GNOME zeigt die Fernsteuerung in der Kopfleiste an, solange die Sitzung offen ist.
        // Daher gibt es sie nur für die Dauer des Einfügens.
        let paster = async_runtime::block_on(Paster::open(&self.token_file))
            .map_err(|e| format!("Einfügen nicht erlaubt: {e}"))?;
        let pasted = async_runtime::block_on(paster.paste(text));
        if let (Some(clipboard), Some(saved)) = (clipboard.as_mut(), saved) {
            log(&format!(
                "Zwischenablage wiederherstellen: {}",
                saved.kind()
            ));
            if let Err(e) = saved.restore(clipboard) {
                log(&format!("Zwischenablage nicht wiederhergestellt: {e}"));
            }
        }
        pasted.map_err(|e| format!("Einfügen fehlgeschlagen: {e}"))
    }

    fn change_hotkey(&self, _: &str) -> Result<(), String> {
        self.configure
            .send(())
            .map_err(|_| "Die Tastenerfassung läuft nicht".into())
    }

    fn hotkey(&self) -> String {
        self.hotkey.lock().unwrap().clone()
    }
}

/// Ohne App-ID samt `.desktop`-Datei kann das Portal nichts dauerhaft zuordnen.
async fn register(app: &tauri::AppHandle) {
    if let Err(e) = write_desktop_file(app) {
        log(&format!(".desktop-Datei nicht geschrieben: {e}"));
    }
    match ashpd::register_host_app(AppID::try_from(APP_ID).expect("gültige App-ID")).await {
        Ok(()) => log("App-ID beim Portal registriert"),
        Err(e) => log(&format!("App-ID nicht registriert: {e}")),
    }
}

fn write_desktop_file(app: &tauri::AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    use tauri::Manager;
    let path = app
        .path()
        .data_dir()?
        .join(format!("applications/{APP_ID}.desktop"));
    let program = std::env::current_exe()?;
    let content = format!(
        "[Desktop Entry]\nType=Application\nName=whispr\nComment=Lokale Spracheingabe per Tastendruck\n\
         Exec=\"{}\"\nIcon=whispr\nCategories=Utility;\nStartupNotify=false\n",
        program.display()
    );
    if fs::read_to_string(&path).is_ok_and(|old| old == content) {
        return Ok(());
    }
    fs::create_dir_all(path.parent().expect("Ordner vorhanden"))?;
    fs::write(path, content)?;
    Ok(())
}

async fn listen(
    setup: Setup,
    hotkey: Arc<Mutex<String>>,
    mut configure: mpsc::UnboundedReceiver<()>,
) -> ashpd::Result<()> {
    let portal = GlobalShortcuts::new().await?;
    let mut pressed = portal.receive_activated().await?;
    let mut released = portal.receive_deactivated().await?;
    let mut changed = portal.receive_shortcuts_changed().await?;
    let session = portal.create_session(Default::default()).await?;

    let show = |shortcuts: &[Shortcut]| {
        if let Some(s) = shortcuts.iter().find(|s| s.id() == SHORTCUT) {
            log(&format!("Taste laut System: {}", s.trigger_description()));
            *hotkey.lock().unwrap() = s.trigger_description().to_owned();
        }
    };
    let wanted = NewShortcut::new(SHORTCUT, "Gedrückt halten und sprechen")
        .preferred_trigger(setup.hotkey.as_str());
    let bound = portal
        .bind_shortcuts(&session, &[wanted], None, Default::default())
        .await?
        .response()?;
    show(bound.shortcuts());

    let mut held = false;
    loop {
        tokio::select! {
            // GNOME meldet eine gehaltene Taste alle 30 ms erneut.
            Some(_) = pressed.next() => if !held {
                held = true;
                log("Taste gedrückt");
                let _ = setup.events.send(Event::Pressed);
            },
            Some(_) = released.next() => {
                held = false;
                log("Taste losgelassen");
                let _ = setup.events.send(Event::Released);
            }
            Some(e) = changed.next() => show(e.shortcuts()),
            Some(()) = configure.recv() => {
                if let Err(e) = portal.configure_shortcuts(&session, None, Default::default()).await {
                    let _ = setup.events.send(Event::Failed(format!("Tastendialog: {e}")));
                }
            }
            else => return Ok(()),
        }
    }
}

/// Fernsteuerungs-Sitzung, die nur Tastatur und Zwischenablage nutzt.
struct Paster {
    remote: RemoteDesktop,
    clipboard: Clipboard,
    session: Arc<Session<RemoteDesktop>>,
    shared: Arc<Shared>,
    tasks: Vec<async_runtime::JoinHandle<()>>,
}

#[derive(Default)]
struct Shared {
    /// Der Text, den whispr gerade in der Zwischenablage anbietet.
    text: Mutex<String>,
    /// Jemand hat den Text gelesen.
    read: Notify,
}

impl Shared {
    async fn transfer(&self, clipboard: &Clipboard, session: &Session<RemoteDesktop>, serial: u32) {
        let text = self.text.lock().unwrap().clone();
        let written = write_selection(clipboard, session, serial, text.as_bytes()).await;
        if let Err(e) = &written {
            log(&format!("Text nicht übergeben: {e}"));
        }
        let _ = clipboard
            .selection_write_done(session, serial, written.is_ok())
            .await;
        if written.is_ok() {
            self.read.notify_one();
        }
    }
}

impl Drop for Paster {
    fn drop(&mut self) {
        self.tasks.iter().for_each(|t| t.abort());
        let session = Arc::clone(&self.session);
        async_runtime::spawn(async move {
            let _ = session.close().await;
        });
    }
}

impl Paster {
    async fn open(token_file: &Path) -> ashpd::Result<Self> {
        let remote = RemoteDesktop::new().await?;
        let clipboard = Clipboard::new().await?;
        let session = Arc::new(remote.create_session(Default::default()).await?);
        let token = fs::read_to_string(token_file).ok();
        log(&format!(
            "Fernsteuerung anfragen, Token vorhanden: {}",
            token.is_some()
        ));
        remote
            .select_devices(
                &session,
                SelectDevicesOptions::default()
                    .set_devices(DeviceType::KEYBOARD)
                    .set_persist_mode(PersistMode::ExplicitlyRevoked)
                    .set_restore_token(token.as_deref()),
            )
            .await?
            .response()?;
        clipboard.request(&session, Default::default()).await?;

        let shared = Arc::new(Shared::default());
        let mut paster = Self {
            remote,
            clipboard,
            session,
            shared,
            tasks: Vec::new(),
        };
        paster.serve().await?;
        let selected = paster
            .remote
            .start(&paster.session, None, Default::default())
            .await?
            .response()?;
        log(&format!(
            "Fernsteuerung erlaubt: {:?}, Zwischenablage: {}, neues Token: {}",
            selected.devices(),
            selected.is_clipboard_enabled(),
            selected.restore_token().is_some()
        ));
        // Jedes Token gilt nur einmal.
        if let Some(token) = selected.restore_token()
            && let Err(e) = save_private(token_file, token)
        {
            log(&format!("Token nicht gespeichert: {e}"));
        }
        Ok(paster)
    }

    /// Beantwortet im Hintergrund Anfragen an die Zwischenablage.
    async fn serve(&mut self) -> ashpd::Result<()> {
        let clipboard = Clipboard::new().await?;
        let session = Arc::clone(&self.session);
        let shared = Arc::clone(&self.shared);
        let (ready, subscribed) = oneshot::channel();
        self.tasks.push(async_runtime::spawn(async move {
            let mut transfers = match clipboard
                .receive_selection_transfer::<RemoteDesktop>()
                .await
            {
                Ok(transfers) => pin!(transfers),
                Err(e) => {
                    let _ = ready.send(Err(e));
                    return;
                }
            };
            let _ = ready.send(Ok(()));
            while let Some((_, _, serial)) = transfers.next().await {
                shared.transfer(&clipboard, &session, serial).await;
            }
        }));
        subscribed.await.unwrap_or(Ok(()))
    }

    async fn paste(&self, text: &str) -> ashpd::Result<()> {
        *self.shared.text.lock().unwrap() = text.to_owned();
        self.clipboard
            .set_selection(
                &self.session,
                SetSelectionOptions::default().set_mime_types(&TEXT_TYPES),
            )
            .await?;
        // GNOME legt sofort selbst eine Kopie an. Erst der nächste Zugriff ist das Zielprogramm.
        let copied = self.wait_for_read(Duration::from_millis(100)).await;

        self.key(KEY_CONTROL, KeyState::Pressed).await?;
        let pressed = self.key(KEY_V, KeyState::Pressed).await;
        // Auch nach einem Fehler loslassen, sonst bleibt die Taste hängen.
        let released = self.key(KEY_V, KeyState::Released).await;
        self.key(KEY_CONTROL, KeyState::Released).await?;
        pressed.and(released)?;

        let start = Instant::now();
        let read = self.wait_for_read(Duration::from_secs(1)).await;
        log(&format!(
            "Kopie durch GNOME: {copied}, vom Zielprogramm gelesen: {read} nach {:?}",
            start.elapsed()
        ));
        // Manche Programme lesen mehrfach.
        sleep(Duration::from_millis(150)).await;
        Ok(())
    }

    async fn wait_for_read(&self, limit: Duration) -> bool {
        timeout(limit, self.shared.read.notified()).await.is_ok()
    }

    async fn key(&self, keysym: i32, state: KeyState) -> ashpd::Result<()> {
        self.remote
            .notify_keyboard_keysym(&self.session, keysym, state, Default::default())
            .await
    }
}

async fn write_selection(
    clipboard: &Clipboard,
    session: &Session<RemoteDesktop>,
    serial: u32,
    data: &[u8],
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let fd = clipboard.selection_write(session, serial).await?;
    let mut file = tokio::fs::File::from_std(std::os::fd::OwnedFd::from(fd).into());
    file.write_all(data).await?;
    file.flush().await?;
    Ok(())
}

/// Das Token erlaubt Tastatureingaben, daher darf es nur der Benutzer lesen.
fn save_private(path: &Path, content: &str) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.set_permissions(fs::Permissions::from_mode(0o600))?;
    file.write_all(content.as_bytes())
}
