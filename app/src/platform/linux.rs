//! Linux/Wayland über die Desktop-Portale (ADR 0003 und 0004).

use std::{
    fs,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    pin::pin,
    sync::{Arc, Mutex},
    time::Duration,
};

use ashpd::{
    AppID,
    desktop::{
        PersistMode, Session,
        clipboard::{Clipboard, SelectionOwnerChanged, SetSelectionOptions},
        global_shortcuts::{GlobalShortcuts, NewShortcut, Shortcut},
        remote_desktop::{DeviceType, KeyState, RemoteDesktop, SelectDevicesOptions},
    },
};
use futures_util::StreamExt;
use tauri::async_runtime;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{Mutex as AsyncMutex, Notify, OnceCell, mpsc as tokio_mpsc, oneshot},
    time::{sleep, timeout},
};

use super::{Platform, Setup};
use crate::{Event, log};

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
/// Größere Inhalte der Zwischenablage werden nicht gesichert.
const MAX_SAVED: u64 = 64 * 1024 * 1024;

type Content = Vec<(String, Vec<u8>)>;

pub struct Portal {
    hotkey: Arc<Mutex<String>>,
    configure: tokio_mpsc::UnboundedSender<()>,
    paster: Arc<AsyncMutex<Option<Paster>>>,
    registered: Arc<OnceCell<()>>,
    token_file: PathBuf,
}

impl Platform for Portal {
    const SYSTEM_HOTKEY_DIALOG: bool = true;

    fn start(setup: Setup) -> Self {
        let hotkey = Arc::new(Mutex::new(String::new()));
        let (configure, requests) = tokio_mpsc::unbounded_channel();
        let portal = Self {
            hotkey: Arc::clone(&hotkey),
            configure,
            paster: Arc::default(),
            registered: Arc::default(),
            token_file: setup.data_dir.join("fernsteuerung.token"),
        };

        let registered = Arc::clone(&portal.registered);
        let paster = Arc::clone(&portal.paster);
        let token_file = portal.token_file.clone();
        async_runtime::spawn(async move {
            register(&registered, &setup.app).await;
            // Nacheinander, damit nie zwei Systemdialoge gleichzeitig offen sind.
            match Paster::open(&token_file).await {
                Ok(opened) => *paster.lock().await = Some(opened),
                Err(e) => log(&format!("Einfügen noch nicht möglich: {e}")),
            }
            let events = setup.events.clone();
            if let Err(e) = listen(setup, hotkey, requests).await {
                let _ = events.send(Event::Failed(format!("Taste nicht verfügbar: {e}")));
            }
        });
        portal
    }

    fn insert(&self, text: &str) -> Result<(), String> {
        async_runtime::block_on(async {
            let mut paster = self.paster.lock().await;
            // Der Benutzer kann die Fernsteuerung jederzeit über die Kopfleiste beenden.
            for _ in 0..2 {
                if paster.is_none() {
                    *paster = Some(
                        Paster::open(&self.token_file)
                            .await
                            .map_err(|e| format!("Einfügen nicht erlaubt: {e}"))?,
                    );
                }
                match paster.as_ref().expect("gerade geöffnet").paste(text).await {
                    Ok(()) => return Ok(()),
                    Err(e) => {
                        log(&format!("Einfügen fehlgeschlagen, öffne Sitzung neu: {e}"));
                        *paster = None;
                    }
                }
            }
            Err("Einfügen fehlgeschlagen".into())
        })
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
async fn register(registered: &OnceCell<()>, app: &tauri::AppHandle) {
    registered
        .get_or_init(|| async {
            if let Err(e) = write_desktop_file(app) {
                log(&format!(".desktop-Datei nicht geschrieben: {e}"));
            }
            match ashpd::register_host_app(AppID::try_from(APP_ID).expect("gültige App-ID")).await
            {
                Ok(()) => log("App-ID beim Portal registriert"),
                Err(e) => log(&format!("App-ID nicht registriert: {e}")),
            }
        })
        .await;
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
    mut configure: tokio_mpsc::UnboundedReceiver<()>,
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

    loop {
        tokio::select! {
            Some(e) = pressed.next() => {
                log(&format!("Taste gedrückt (t={} ms)", e.timestamp().as_millis()));
                let _ = setup.events.send(Event::Pressed);
            }
            Some(e) = released.next() => {
                log(&format!("Taste losgelassen (t={} ms)", e.timestamp().as_millis()));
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
    /// Was whispr gerade in der Zwischenablage anbietet.
    offered: Mutex<Content>,
    /// Formate, die ein anderes Programm anbietet; `None`, solange whispr anbietet.
    foreign: Mutex<Option<Vec<String>>>,
    /// Ein Programm hat den angebotenen Inhalt gelesen.
    read: Notify,
}

impl Shared {
    fn owner_changed(&self, change: &SelectionOwnerChanged) {
        let own = change.session_is_owner().unwrap_or(false);
        log(&format!(
            "Zwischenablage gewechselt, eigene: {own}, Formate: {}",
            change.mime_types().len()
        ));
        *self.foreign.lock().unwrap() = (!own).then(|| change.mime_types().to_vec());
    }

    async fn transfer(
        &self,
        clipboard: &Clipboard,
        session: &Session<RemoteDesktop>,
        mime: &str,
        serial: u32,
    ) {
        let data = {
            let offered = self.offered.lock().unwrap();
            offered
                .iter()
                .find(|(m, _)| m == mime)
                .map(|(_, data)| data.clone())
        };
        let written = match data {
            Some(data) => write_selection(clipboard, session, serial, &data)
                .await
                .is_ok(),
            None => false,
        };
        log(&format!("Zwischenablage gelesen als {mime}: {written}"));
        let _ = clipboard
            .selection_write_done(session, serial, written)
            .await;
        if written {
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
            let streams = tokio::try_join!(
                clipboard.receive_selection_owner_changed::<RemoteDesktop>(),
                clipboard.receive_selection_transfer::<RemoteDesktop>(),
            );
            let (owners, transfers) = match streams {
                Ok(streams) => streams,
                Err(e) => {
                    let _ = ready.send(Err(e));
                    return;
                }
            };
            let _ = ready.send(Ok(()));
            let (mut owners, mut transfers) = (pin!(owners), pin!(transfers));
            loop {
                tokio::select! {
                    Some((_, change)) = owners.next() => shared.owner_changed(&change),
                    Some((_, mime, serial)) = transfers.next() => {
                        shared.transfer(&clipboard, &session, &mime, serial).await;
                    }
                    else => return,
                }
            }
        }));
        subscribed.await.unwrap_or(Ok(()))
    }

    async fn paste(&self, text: &str) -> ashpd::Result<()> {
        let saved = self.save().await;
        let text = text.as_bytes().to_vec();
        self.offer(TEXT_TYPES.map(|m| (m.to_owned(), text.clone())).into())
            .await?;
        // Eine alte Meldung verwerfen, damit nur der neue Text zählt.
        let _ = timeout(Duration::ZERO, self.shared.read.notified()).await;

        self.key(KEY_CONTROL, KeyState::Pressed).await?;
        let pressed = self.key(KEY_V, KeyState::Pressed).await;
        // Auch nach einem Fehler loslassen, sonst bleibt die Taste hängen.
        let released = self.key(KEY_V, KeyState::Released).await;
        self.key(KEY_CONTROL, KeyState::Released).await?;
        pressed.and(released)?;

        if timeout(Duration::from_secs(1), self.shared.read.notified())
            .await
            .is_err()
        {
            log("Kein Programm hat den Text abgeholt");
        }
        // Manche Programme lesen mehrfach oder in mehreren Formaten.
        sleep(Duration::from_millis(200)).await;
        if !saved.is_empty() {
            self.offer(saved).await?;
        }
        Ok(())
    }

    async fn key(&self, keysym: i32, state: KeyState) -> ashpd::Result<()> {
        self.remote
            .notify_keyboard_keysym(&self.session, keysym, state, Default::default())
            .await
    }

    async fn offer(&self, content: Content) -> ashpd::Result<()> {
        let types: Vec<String> = content.iter().map(|(m, _)| m.clone()).collect();
        let types: Vec<&str> = types.iter().map(String::as_str).collect();
        *self.shared.offered.lock().unwrap() = content;
        self.clipboard
            .set_selection(
                &self.session,
                SetSelectionOptions::default().set_mime_types(&types),
            )
            .await
    }

    /// Bisheriger Inhalt der Zwischenablage in allen angebotenen Formaten.
    async fn save(&self) -> Content {
        let Some(types) = self.shared.foreign.lock().unwrap().clone() else {
            // whispr bietet noch den zuletzt wiederhergestellten Inhalt an.
            return self.shared.offered.lock().unwrap().clone();
        };
        let mut content = Content::new();
        for mime in types {
            match timeout(Duration::from_millis(500), self.read(&mime)).await {
                Ok(Ok(data)) => content.push((mime, data)),
                Ok(Err(e)) => log(&format!("Format {mime} nicht gesichert: {e}")),
                Err(_) => log(&format!(
                    "Format {mime} nicht gesichert: Zeitüberschreitung"
                )),
            }
        }
        log(&format!(
            "Zwischenablage gesichert, Formate: {}",
            content.len()
        ));
        content
    }

    async fn read(&self, mime: &str) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>> {
        let fd = self.clipboard.selection_read(&self.session, mime).await?;
        let mut data = Vec::new();
        tokio::fs::File::from_std(std::os::fd::OwnedFd::from(fd).into())
            .take(MAX_SAVED + 1)
            .read_to_end(&mut data)
            .await?;
        if data.len() as u64 > MAX_SAVED {
            return Err("zu groß".into());
        }
        Ok(data)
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
