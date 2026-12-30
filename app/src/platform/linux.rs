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
    net::unix::pipe,
    sync::{Notify, mpsc, oneshot, watch},
    time::{sleep, sleep_until, timeout},
};

use super::{Platform, Setup, Target, hold::Hold};
use crate::{Event, clipboard::Saved, log};

const APP_ID: &str = "io.github.kimbo0o.redewelle";
const SHORTCUTS: [(&str, Target); 2] = [
    ("zuhoeren", Target::Program),
    ("zuhoeren-terminal", Target::Terminal),
];

const KEY_CONTROL: i32 = 0xffe3;
const KEY_SHIFT: i32 = 0xffe1;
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
    /// Bleibt offen, weil Redewelle den wiederhergestellten Inhalt selbst anbietet.
    clipboard: Mutex<Option<arboard::Clipboard>>,
    token_file: PathBuf,
}

impl Platform for Portal {
    const SYSTEM_HOTKEY_DIALOG: bool = true;

    fn start(setup: Setup) -> Self {
        let hotkey = Arc::new(Mutex::new(String::new()));
        let (configure, mut requests) = mpsc::unbounded_channel();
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
            loop {
                let error = keep_listening(&setup, &hotkey, &mut requests).await;
                hotkey.lock().unwrap().clear();
                let message = format!("Taste nicht verfügbar: {error}");
                let _ = setup.events.send(Event::Failed(message));
                // Der Knopf in den Einstellungen startet einen neuen Anlauf.
                if requests.recv().await.is_none() {
                    return;
                }
            }
        });
        portal
    }

    fn insert(&self, text: &str, target: Target) -> Result<(), String> {
        let mut clipboard = self.clipboard.lock().unwrap();
        let saved = clipboard.as_mut().map(Saved::take);
        // GNOME zeigt die Fernsteuerung in der Kopfleiste an, solange die Sitzung offen ist.
        // Daher gibt es sie nur für die Dauer des Einfügens.
        let paster = async_runtime::block_on(Paster::open(&self.token_file))
            .map_err(|e| format!("Einfügen nicht erlaubt: {e}"))?;
        let pasted = async_runtime::block_on(async {
            paster.offer(text).await?;
            paster.press_paste(target).await
        });
        if let (Some(clipboard), Some(saved)) = (clipboard.as_mut(), saved) {
            paster.restore(clipboard, saved);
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
        "[Desktop Entry]\nType=Application\nName=Redewelle\nComment=Diktieren per Tastendruck\n\
         Exec=\"{}\"\nIcon=redewelle\nCategories=Utility;\nStartupNotify=false\nNoDisplay=true\n",
        program.display()
    );
    if fs::read_to_string(&path).is_ok_and(|old| old == content) {
        return Ok(());
    }
    fs::create_dir_all(path.parent().expect("Ordner vorhanden"))?;
    fs::write(path, content)?;
    Ok(())
}

/// Erfasst die Taste, bis es endgültig scheitert, und liefert dann den Grund.
async fn keep_listening(
    setup: &Setup,
    hotkey: &Mutex<String>,
    configure: &mut mpsc::UnboundedReceiver<()>,
) -> String {
    let mut attempt = 0;
    loop {
        let start = Instant::now();
        let result = tokio::select! {
            result = listen(setup, hotkey, configure) => result,
            () = portal_gone() => Ok(()),
        };
        // Das Loslassen meldet jetzt niemand mehr, eine laufende Aufnahme endet daher hier.
        let _ = setup.events.send(Event::Released);
        // Lief es eine Weile, war es keiner der Fehlversuche in Folge.
        attempt = if start.elapsed() > Duration::from_secs(60) {
            1
        } else {
            attempt + 1
        };
        let error = match &result {
            Ok(()) => "Verbindung zum Portal verloren".into(),
            Err(e) => e.to_string(),
        };
        log(&format!("Tastenerfassung, Versuch {attempt}: {error}"));
        if attempt >= 5 || matches!(result, Err(ashpd::Error::Response(_))) {
            return error;
        }
        // Direkt nach dem Anmelden ist das Portal womöglich noch nicht bereit.
        sleep(Duration::from_secs(3)).await;
        if result.is_ok() {
            // Ein neu gestartetes Portal kennt die App-ID nicht mehr.
            register(&setup.app).await;
        }
    }
}

/// Wartet, bis das Portal beendet wird, zum Beispiel durch ein Update oder einen Absturz.
async fn portal_gone() {
    if let Ok(portal) = GlobalShortcuts::new().await
        && let Ok(mut owners) = portal.receive_owner_changed().await
    {
        while let Some(owner) = owners.next().await {
            if owner.is_none() {
                return;
            }
        }
    }
    std::future::pending().await
}

/// Meldet Drücken und Loslassen. `Ok`, wenn die Sitzung oder das Portal endet.
async fn listen(
    setup: &Setup,
    hotkey: &Mutex<String>,
    configure: &mut mpsc::UnboundedReceiver<()>,
) -> ashpd::Result<()> {
    let portal = GlobalShortcuts::new().await?;
    let mut pressed = portal.receive_activated().await?;
    let mut released = portal.receive_deactivated().await?;
    let mut changed = portal.receive_shortcuts_changed().await?;
    let session = portal.create_session(Default::default()).await?;
    let mut closed = pin!(session.receive_closed().await?);

    let show = |shortcuts: &[Shortcut]| {
        let key = |id| {
            let shortcut = shortcuts.iter().find(|s| s.id() == id)?;
            let text = shortcut.trigger_description();
            let text = text.strip_prefix("Press ").unwrap_or(text);
            // GNOME schreibt „<Shift>F6“.
            Some(text.replace('<', "").replace('>', "+"))
        };
        let [program, terminal] = SHORTCUTS.map(|(id, _)| key(id).unwrap_or_default());
        log(&format!(
            "Tasten laut System: {program:?}, Terminal {terminal:?}"
        ));
        *hotkey.lock().unwrap() = if terminal.is_empty() {
            program
        } else {
            format!("{program}, im Terminal {terminal}")
        };
    };
    let wanted = SHORTCUTS.map(|(id, target)| match target {
        Target::Program => NewShortcut::new(id, "Gedrückt halten und sprechen")
            .preferred_trigger(setup.hotkey.as_str()),
        Target::Terminal => NewShortcut::new(id, "Gedrückt halten und ins Terminal sprechen")
            .preferred_trigger(format!("SHIFT+{}", setup.hotkey).as_str()),
    });
    let bound = portal
        .bind_shortcuts(&session, &wanted, None, Default::default())
        .await?
        .response()?;
    show(bound.shortcuts());

    let mut hold = Hold::default();
    loop {
        let deadline = hold.deadline();
        let expired = async {
            match deadline {
                Some(at) => sleep_until(at.into()).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            // In dieser Reihenfolge, damit eine wartende Meldung vor dem Ablauf zählt.
            biased;
            Some(e) = pressed.next() => {
                let id = e.shortcut_id();
                if let Some(&(id, target)) = SHORTCUTS.iter().find(|(known, _)| *known == id)
                    && hold.pressed(id, Instant::now())
                {
                    log(&format!("Taste gedrückt: {target:?}"));
                    let _ = setup.events.send(Event::Pressed(target));
                }
            }
            Some(e) = released.next() => if hold.released(e.shortcut_id()) {
                log("Taste losgelassen");
                let _ = setup.events.send(Event::Released);
            },
            () = expired => {
                hold.expire();
                log("Taste losgelassen (keine Wiederholung mehr)");
                let _ = setup.events.send(Event::Released);
            }
            Some(e) = changed.next() => show(e.shortcuts()),
            Some(()) = configure.recv() => {
                if let Err(e) = portal.configure_shortcuts(&session, None, Default::default()).await {
                    let _ = setup.events.send(Event::Failed(format!("Tastendialog: {e}")));
                }
            }
            Some(_) = closed.next() => return Ok(()),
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
    /// Der Text, den Redewelle gerade in der Zwischenablage anbietet.
    text: Mutex<String>,
    /// Jemand hat den Text gelesen.
    read: Notify,
    /// Gehört die Zwischenablage gerade dieser Sitzung?
    owned: watch::Sender<bool>,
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
                    Some((_, change)) = owners.next() => {
                        let owned = change.session_is_owner().unwrap_or(false);
                        shared.owned.send_replace(owned);
                    }
                    Some((_, _, serial)) = transfers.next() => {
                        shared.transfer(&clipboard, &session, serial).await;
                    }
                    else => return,
                }
            }
        }));
        subscribed.await.unwrap_or(Ok(()))
    }

    async fn offer(&self, text: &str) -> ashpd::Result<()> {
        *self.shared.text.lock().unwrap() = text.to_owned();
        self.clipboard
            .set_selection(
                &self.session,
                SetSelectionOptions::default().set_mime_types(&TEXT_TYPES),
            )
            .await?;
        // GNOME legt sofort selbst eine Kopie an. Erst der nächste Zugriff ist das Zielprogramm.
        let owned = self.wait_for_owner(true).await;
        let copied = self.wait_for_read(Duration::from_millis(100)).await;
        if !owned || !copied {
            log(&format!(
                "Angebot übernommen: {owned}, Kopie durch GNOME: {copied}"
            ));
        }
        Ok(())
    }

    async fn press_paste(&self, target: Target) -> ashpd::Result<()> {
        let keys: &[i32] = match target {
            Target::Program => &[KEY_CONTROL, KEY_V],
            Target::Terminal => &[KEY_CONTROL, KEY_SHIFT, KEY_V],
        };
        let mut result = Ok(());
        for &key in keys {
            result = result.and(self.key(key, KeyState::Pressed).await);
        }
        // Auch nach einem Fehler alle loslassen, sonst bleibt eine Taste hängen.
        for &key in keys.iter().rev() {
            result = result.and(self.key(key, KeyState::Released).await);
        }
        result?;

        let start = Instant::now();
        let read = self.wait_for_read(Duration::from_secs(1)).await;
        log(&format!(
            "Vom Zielprogramm gelesen: {read} nach {:?}",
            start.elapsed()
        ));
        // Manche Programme lesen mehrfach.
        sleep(Duration::from_millis(150)).await;
        Ok(())
    }

    /// Stellt den alten Inhalt wieder her, solange die Sitzung noch offen ist.
    ///
    /// Erst wenn GNOME den Wechsel gemeldet hat, darf die Sitzung enden. Sonst gilt die
    /// Zwischenablage als verwaist, und GNOME füllt sie mit seiner Kopie des diktierten Textes.
    fn restore(&self, clipboard: &mut arboard::Clipboard, saved: Saved) {
        let kind = saved.kind();
        if let Err(e) = saved.restore(clipboard) {
            log(&format!("Zwischenablage nicht wiederhergestellt: {e}"));
            return;
        }
        let taken = async_runtime::block_on(self.wait_for_owner(false));
        log(&format!(
            "Zwischenablage wiederhergestellt ({kind}): {taken}"
        ));
    }

    async fn wait_for_owner(&self, own: bool) -> bool {
        let mut owned = self.shared.owned.subscribe();
        let change = owned.wait_for(|owned| *owned == own);
        timeout(Duration::from_millis(500), change)
            .await
            .is_ok_and(|changed| changed.is_ok())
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
    pipe::Sender::from_owned_fd(fd.into())?
        .write_all(data)
        .await?;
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

#[cfg(test)]
mod tests {
    use super::*;

    const ROUNDS: usize = 24;

    #[test]
    fn app_id_matches_the_bundle() {
        let bundle = include_str!("../../tauri.conf.json");
        assert!(bundle.contains(&format!("\"identifier\": \"{APP_ID}\"")));
    }

    impl Paster {
        async fn read(&self, mime: &str) -> Result<String, String> {
            let fd = self
                .clipboard
                .selection_read(&self.session, mime)
                .await
                .map_err(|e| e.to_string())?;
            let mut file = pipe::Receiver::from_owned_fd(fd.into()).unwrap();
            let mut text = String::new();
            let read = tokio::io::AsyncReadExt::read_to_string(&mut file, &mut text);
            timeout(Duration::from_secs(1), read)
                .await
                .map_err(|_| "Zeitüberschreitung")?
                .map_err(|e| e.to_string())?;
            Ok(text)
        }
    }

    /// Durchläuft das Einfügen ohne den Tastendruck, damit nirgends Text landet.
    /// `REDEWELLE_TEST_TOKEN` zeigt auf die Token-Datei der App; ohne gültiges Token fragt GNOME.
    #[test]
    #[ignore = "braucht GNOME und eine erteilte Erlaubnis"]
    fn clipboard_survives_the_session() {
        let token = PathBuf::from(std::env::var("REDEWELLE_TEST_TOKEN").unwrap());
        async_runtime::block_on(ashpd::register_host_app(AppID::try_from(APP_ID).unwrap()))
            .unwrap();
        let mut clipboard = arboard::Clipboard::new().unwrap();
        let original = Saved::take(&mut clipboard);
        println!("Bisheriger Inhalt: {}", original.kind());
        assert!(!matches!(original, Saved::Nothing), "nicht sicherbar");

        let mut results = Vec::new();
        for round in 0..ROUNDS {
            let before = format!("vorher {round} ") + &"Grüße ".repeat(round % 3 * 20_000);
            if round % 2 == 0 {
                // Wie von einem anderen Programm kopiert: GNOME übernimmt den Text der Sitzung.
                async_runtime::block_on(async {
                    let other = Paster::open(&token).await.unwrap();
                    other.offer(&before).await.unwrap();
                    sleep(Duration::from_millis(50)).await;
                });
            } else {
                let html = format!("<b>{before}</b>");
                clipboard.set().html(html, Some(before.clone())).unwrap();
            }
            std::thread::sleep(Duration::from_millis(150));
            // Leer oder nicht sicherbar: Danach darf der diktierte Text nicht stehen bleiben.
            let (saved, before) = if round % 6 == 5 {
                (Saved::Nothing, String::new())
            } else {
                (Saved::take(&mut clipboard), before)
            };
            let paster = async_runtime::block_on(Paster::open(&token)).unwrap();
            async_runtime::block_on(paster.offer("diktiert")).unwrap();
            paster.restore(&mut clipboard, saved);
            drop(paster);
            std::thread::sleep(Duration::from_millis(300));
            // Über das Portal lesen: Das ist die Sicht der Wayland-Programme.
            let seen = async_runtime::block_on(async {
                let reader = Paster::open(&token).await.unwrap();
                reader.read("text/plain;charset=utf-8").await
            });
            let shown = seen
                .as_ref()
                .map(|t| t.chars().take(12).collect::<String>());
            println!(
                "Runde {round}: {shown:?}, stimmt: {}",
                seen.as_ref() == Ok(&before)
            );
            results.push(seen.is_ok_and(|text| text == before));
        }
        original.restore(&mut clipboard).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(results, [true; ROUNDS]);
    }
}
