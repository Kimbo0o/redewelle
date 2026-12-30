//! Linux/Wayland through the desktop portals (ADR 0003 and 0004).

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
use crate::{Event, clipboard::Saved, i18n::tr, log};

const APP_ID: &str = "io.github.kimbo0o.redewelle";
const SHORTCUTS: [(&str, Target); 2] = [
    ("listen", Target::Program),
    ("listen-terminal", Target::Terminal),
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
    /// Stays open because Redewelle itself offers the restored contents.
    clipboard: Mutex<Option<arboard::Clipboard>>,
    token_file: PathBuf,
}

impl Platform for Portal {
    const SYSTEM_HOTKEY_DIALOG: bool = true;

    fn start(setup: Setup) -> Self {
        let hotkey = Arc::new(Mutex::new(String::new()));
        let (configure, mut requests) = mpsc::unbounded_channel();
        let clipboard = arboard::Clipboard::new()
            .inspect_err(|e| log(&format!("Clipboard cannot be restored: {e}")))
            .ok();
        let portal = Self {
            hotkey: Arc::clone(&hotkey),
            configure,
            clipboard: Mutex::new(clipboard),
            token_file: setup.data_dir.join("remote-desktop.token"),
        };

        let token_file = portal.token_file.clone();
        async_runtime::spawn(async move {
            register(&setup.app).await;
            // Ask for permission right at the first start, not in the middle of a dictation.
            // The key comes after that, so that two system dialogs are never open at once.
            if !token_file.exists()
                && let Err(e) = Paster::open(&token_file).await
            {
                log(&format!("Inserting not allowed yet: {e}"));
            }
            loop {
                let error = keep_listening(&setup, &hotkey, &mut requests).await;
                hotkey.lock().unwrap().clear();
                let message = tr!(
                    "Key not available: {error}",
                    "Taste nicht verfügbar: {error}"
                );
                let _ = setup.events.send(Event::Failed(message));
                // The button in the settings starts another attempt.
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
        // GNOME shows remote control in the top bar while the session is open.
        // That is why it only exists for as long as inserting takes.
        let paster = async_runtime::block_on(Paster::open(&self.token_file))
            .map_err(|e| tr!("Inserting not allowed: {e}", "Einfügen nicht erlaubt: {e}"))?;
        let pasted = async_runtime::block_on(async {
            paster.offer(text).await?;
            paster.press_paste(target).await
        });
        if let (Some(clipboard), Some(saved)) = (clipboard.as_mut(), saved) {
            paster.restore(clipboard, saved);
        }
        pasted.map_err(|e| tr!("Inserting failed: {e}", "Einfügen fehlgeschlagen: {e}"))
    }

    fn change_hotkey(&self, _: &str) -> Result<(), String> {
        self.configure.send(()).map_err(|_| {
            tr!(
                "Key capture is not running",
                "Die Tastenerfassung läuft nicht"
            )
        })
    }

    fn hotkey(&self) -> String {
        self.hotkey.lock().unwrap().clone()
    }
}

/// Without an app ID and its `.desktop` file the portal cannot remember anything.
async fn register(app: &tauri::AppHandle) {
    if let Err(e) = write_desktop_file(app) {
        log(&format!(".desktop file not written: {e}"));
    }
    match ashpd::register_host_app(AppID::try_from(APP_ID).expect("valid app ID")).await {
        Ok(()) => log("App ID registered with the portal"),
        Err(e) => log(&format!("App ID not registered: {e}")),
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
        "[Desktop Entry]\nType=Application\nName=Redewelle\nComment=Push-to-talk dictation\n\
         Comment[de]=Diktieren per Tastendruck\n\
         Exec=\"{}\"\nIcon=redewelle\nCategories=Utility;\nStartupNotify=false\nNoDisplay=true\n",
        program.display()
    );
    if fs::read_to_string(&path).is_ok_and(|old| old == content) {
        return Ok(());
    }
    fs::create_dir_all(path.parent().expect("the path has a folder"))?;
    fs::write(path, content)?;
    Ok(())
}

/// Captures the key until that fails for good, then returns the reason.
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
        // Nobody reports the release anymore, so a running recording ends here.
        let _ = setup.events.send(Event::Released);
        // If it ran for a while, it was not one of several failures in a row.
        attempt = if start.elapsed() > Duration::from_secs(60) {
            1
        } else {
            attempt + 1
        };
        let error = match &result {
            Ok(()) => tr!(
                "lost connection to the portal",
                "Verbindung zum Portal verloren"
            ),
            Err(e) => e.to_string(),
        };
        log(&format!("Key capture, attempt {attempt}: {error}"));
        if attempt >= 5 || matches!(result, Err(ashpd::Error::Response(_))) {
            return error;
        }
        // Right after login the portal may not be ready yet.
        sleep(Duration::from_secs(3)).await;
        if result.is_ok() {
            // A restarted portal no longer knows the app ID.
            register(&setup.app).await;
        }
    }
}

/// Waits until the portal exits, for example because of an update or a crash.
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

/// Reports press and release. `Ok` if the session or the portal ends.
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
            // GNOME writes "<Shift>F6".
            Some(text.replace('<', "").replace('>', "+"))
        };
        let [program, terminal] = SHORTCUTS.map(|(id, _)| key(id).unwrap_or_default());
        log(&format!(
            "Keys according to the system: {program:?}, terminal {terminal:?}"
        ));
        *hotkey.lock().unwrap() = if terminal.is_empty() {
            program
        } else {
            tr!(
                "{program}, in terminals {terminal}",
                "{program}, im Terminal {terminal}",
            )
        };
    };
    let wanted = SHORTCUTS.map(|(id, target)| match target {
        Target::Program => {
            NewShortcut::new(id, tr!("Hold and speak", "Gedrückt halten und sprechen"))
                .preferred_trigger(setup.hotkey.as_str())
        }
        Target::Terminal => NewShortcut::new(
            id,
            tr!(
                "Hold and speak into the terminal",
                "Gedrückt halten und ins Terminal sprechen",
            ),
        )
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
            // In this order, so that a waiting message counts before the timeout.
            biased;
            Some(e) = pressed.next() => {
                let id = e.shortcut_id();
                if let Some(&(id, target)) = SHORTCUTS.iter().find(|(known, _)| *known == id)
                    && hold.pressed(id, Instant::now())
                {
                    log(&format!("Key pressed: {target:?}"));
                    let _ = setup.events.send(Event::Pressed(target));
                }
            }
            Some(e) = released.next() => if hold.released(e.shortcut_id()) {
                log("Key released");
                let _ = setup.events.send(Event::Released);
            },
            () = expired => {
                hold.expire();
                log("Key released (no more repeats)");
                let _ = setup.events.send(Event::Released);
            }
            Some(e) = changed.next() => show(e.shortcuts()),
            Some(()) = configure.recv() => {
                if let Err(e) = portal.configure_shortcuts(&session, None, Default::default()).await {
                    let _ = setup.events.send(Event::Failed(tr!("Key dialog: {e}", "Tastendialog: {e}")));
                }
            }
            Some(_) = closed.next() => return Ok(()),
            else => return Ok(()),
        }
    }
}

/// Remote desktop session that only uses the keyboard and the clipboard.
struct Paster {
    remote: RemoteDesktop,
    clipboard: Clipboard,
    session: Arc<Session<RemoteDesktop>>,
    shared: Arc<Shared>,
    tasks: Vec<async_runtime::JoinHandle<()>>,
}

#[derive(Default)]
struct Shared {
    /// The text Redewelle currently offers in the clipboard.
    text: Mutex<String>,
    /// Someone has read the text.
    read: Notify,
    /// Does this session currently own the clipboard?
    owned: watch::Sender<bool>,
}

impl Shared {
    async fn transfer(&self, clipboard: &Clipboard, session: &Session<RemoteDesktop>, serial: u32) {
        let text = self.text.lock().unwrap().clone();
        let written = write_selection(clipboard, session, serial, text.as_bytes()).await;
        if let Err(e) = &written {
            log(&format!("Text not handed over: {e}"));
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
            "Requesting remote desktop, token present: {}",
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
            "Remote desktop granted: {:?}, clipboard: {}, new token: {}",
            selected.devices(),
            selected.is_clipboard_enabled(),
            selected.restore_token().is_some()
        ));
        // Each token is valid only once.
        if let Some(token) = selected.restore_token()
            && let Err(e) = save_private(token_file, token)
        {
            log(&format!("Token not saved: {e}"));
        }
        Ok(paster)
    }

    /// Answers clipboard requests in the background.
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
        // GNOME immediately makes a copy itself. Only the next access is the target program.
        let owned = self.wait_for_owner(true).await;
        let copied = self.wait_for_read(Duration::from_millis(100)).await;
        if !owned || !copied {
            log(&format!(
                "Offer accepted: {owned}, copied by GNOME: {copied}"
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
        // Release all of them even after an error, otherwise a key gets stuck.
        for &key in keys.iter().rev() {
            result = result.and(self.key(key, KeyState::Released).await);
        }
        result?;

        let start = Instant::now();
        let read = self.wait_for_read(Duration::from_secs(1)).await;
        log(&format!(
            "Read by the target program: {read} after {:?}",
            start.elapsed()
        ));
        // Some programs read more than once.
        sleep(Duration::from_millis(150)).await;
        Ok(())
    }

    /// Restores the old contents while the session is still open.
    ///
    /// The session may only end once GNOME has reported the change. Otherwise the clipboard counts
    /// as orphaned, and GNOME fills it with its own copy of the dictated text.
    fn restore(&self, clipboard: &mut arboard::Clipboard, saved: Saved) {
        let kind = saved.kind();
        if let Err(e) = saved.restore(clipboard) {
            log(&format!("Clipboard not restored: {e}"));
            return;
        }
        let taken = async_runtime::block_on(self.wait_for_owner(false));
        log(&format!("Clipboard restored ({kind}): {taken}"));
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

/// The token permits keyboard input, so only the user may read it.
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
                .map_err(|_| "timeout")?
                .map_err(|e| e.to_string())?;
            Ok(text)
        }
    }

    /// Runs through inserting without the key press, so that no text ends up anywhere.
    /// `REDEWELLE_TEST_TOKEN` points to the token file of the app; without a valid token GNOME asks.
    #[test]
    #[ignore = "needs GNOME and a granted permission"]
    fn clipboard_survives_the_session() {
        let token = PathBuf::from(std::env::var("REDEWELLE_TEST_TOKEN").unwrap());
        async_runtime::block_on(ashpd::register_host_app(AppID::try_from(APP_ID).unwrap()))
            .unwrap();
        let mut clipboard = arboard::Clipboard::new().unwrap();
        let original = Saved::take(&mut clipboard);
        println!("Previous contents: {}", original.kind());
        assert!(!matches!(original, Saved::Nothing), "cannot be saved");

        let mut results = Vec::new();
        for round in 0..ROUNDS {
            let before = format!("before {round} ") + &"Grüße ".repeat(round % 3 * 20_000);
            if round % 2 == 0 {
                // As if copied by another program: GNOME takes over the text of the session.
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
            // Empty or impossible to save: the dictated text must not remain afterwards.
            let (saved, before) = if round % 6 == 5 {
                (Saved::Nothing, String::new())
            } else {
                (Saved::take(&mut clipboard), before)
            };
            let paster = async_runtime::block_on(Paster::open(&token)).unwrap();
            async_runtime::block_on(paster.offer("dictated")).unwrap();
            paster.restore(&mut clipboard, saved);
            drop(paster);
            std::thread::sleep(Duration::from_millis(300));
            // Read through the portal: this is what Wayland programs see.
            let seen = async_runtime::block_on(async {
                let reader = Paster::open(&token).await.unwrap();
                reader.read("text/plain;charset=utf-8").await
            });
            let shown = seen
                .as_ref()
                .map(|t| t.chars().take(12).collect::<String>());
            println!(
                "Round {round}: {shown:?}, matches: {}",
                seen.as_ref() == Ok(&before)
            );
            results.push(seen.is_ok_and(|text| text == before));
        }
        original.restore(&mut clipboard).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(results, [true; ROUNDS]);
    }
}
