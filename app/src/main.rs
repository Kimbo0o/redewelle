#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod clipboard;
mod config;
mod model;
mod platform;
mod transcribe;
mod ui;

use std::{
    path::PathBuf,
    sync::{Mutex, OnceLock, mpsc},
    thread,
    time::Instant,
};

use tauri::{AppHandle, Manager, RunEvent};

use config::Config;
use platform::{Current, Platform, Setup, Target};
use transcribe::Transcriber;
use ui::Status;

pub enum Event {
    Pressed(Target),
    Released,
    Failed(String),
}

pub enum Job {
    /// Gewähltes Modell bereitstellen, bevor gesprochen wird.
    Prepare,
    Transcribe(Vec<f32>, Target),
}

pub struct State {
    config: Mutex<Config>,
    config_path: PathBuf,
    data_dir: PathBuf,
    platform: OnceLock<Current>,
    jobs: mpsc::Sender<Job>,
}

impl State {
    /// Kopie der Einstellungen, damit niemand die Sperre länger als nötig hält.
    fn config(&self) -> Config {
        self.config.lock().unwrap().clone()
    }

    fn update_config(&self, change: impl FnOnce(&mut Config)) -> Result<(), String> {
        let mut config = self.config.lock().unwrap();
        change(&mut config);
        config
            .save(&self.config_path)
            .map_err(|e| format!("Einstellungen nicht gespeichert: {e}"))
    }
}

/// Meldungen mit Zeitstempel. Erkannter Text gehört hier nicht hinein.
pub fn log(message: &str) {
    static START: OnceLock<Instant> = OnceLock::new();
    let elapsed = START.get_or_init(Instant::now).elapsed();
    eprintln!("[{:9.3}] {message}", elapsed.as_secs_f64());
}

fn main() {
    // Nur über XWayland darf das Overlay den Fokus ablehnen und seinen Platz wählen (ADR 0005).
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_some() && std::env::var_os("GDK_BACKEND").is_none() {
        // SAFETY: Es läuft noch kein weiterer Thread.
        unsafe { std::env::set_var("GDK_BACKEND", "x11") };
    }

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            ui::open_settings(app);
        }))
        .plugin(tauri_plugin_autostart::Builder::new().build());
    #[cfg(not(target_os = "linux"))]
    let builder = builder.plugin(tauri_plugin_global_shortcut::Builder::new().build());

    builder
        .invoke_handler(tauri::generate_handler![
            ui::settings,
            ui::set_microphone,
            ui::set_autostart,
            ui::set_model,
            ui::change_hotkey
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let config_path = app.path().app_config_dir()?.join("config.json");
            let data_dir = app.path().app_local_data_dir()?;
            let config = Config::load(&config_path);
            let hotkey = config.hotkey.clone();
            // Bei jedem Start, damit der Eintrag auf das gerade benutzte Programm zeigt.
            if let Err(e) = ui::apply_autostart(app.handle(), config.autostart) {
                log(&e);
            }
            let (jobs, queue) = mpsc::channel();
            app.manage(State {
                config: Mutex::new(config),
                config_path,
                data_dir: data_dir.clone(),
                platform: OnceLock::new(),
                jobs: jobs.clone(),
            });
            ui::create(app.handle())?;

            let (events, received) = mpsc::channel();
            let _ = jobs.send(Job::Prepare);
            let handle = app.handle().clone();
            thread::spawn(move || record(&handle, &received, &jobs));
            let handle = app.handle().clone();
            thread::spawn(move || work(&handle, &queue));

            let platform = Current::start(Setup {
                app: app.handle().clone(),
                hotkey,
                data_dir,
                events,
            });
            let _ = app.state::<State>().platform.set(platform);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Redewelle lässt sich nicht starten")
        .run(|_, event| {
            // Ohne Fenster weiterlaufen; nur „Beenden“ im Tray setzt einen Code.
            if let RunEvent::ExitRequested {
                api, code: None, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}

/// Nimmt auf, solange die Taste gehalten wird.
fn record(app: &AppHandle, events: &mpsc::Receiver<Event>, jobs: &mpsc::Sender<Job>) {
    let mut recording = None;
    for event in events {
        match event {
            // Tastenwiederholung darf die laufende Aufnahme nicht neu starten.
            Event::Pressed(_) if recording.is_some() => {}
            Event::Pressed(target) => {
                let microphone = app.state::<State>().config().microphone;
                let start = Instant::now();
                match audio::Recording::start(microphone.as_deref()) {
                    Ok(started) => {
                        log(&format!("Aufnahme läuft nach {:?}", start.elapsed()));
                        recording = Some((started, target));
                        ui::show(app, Status::Listening);
                    }
                    Err(e) => ui::show(app, Status::Failed(e)),
                }
            }
            Event::Released => {
                let Some((finished, target)) = recording.take() else {
                    continue;
                };
                ui::show(app, Status::Working);
                match finished.finish() {
                    Ok(samples) => {
                        let _ = jobs.send(Job::Transcribe(samples, target));
                    }
                    Err(e) => ui::show(app, Status::Failed(e)),
                }
            }
            Event::Failed(e) => ui::show(app, Status::Failed(e)),
        }
    }
}

/// Wandelt Aufnahmen der Reihe nach um und fügt den Text ein.
fn work(app: &AppHandle, jobs: &mpsc::Receiver<Job>) {
    let mut loaded = None;
    for job in jobs {
        let result = process(app, &mut loaded, job);
        ui::finish(app, result);
    }
}

/// Stellt das Modell bereit, wandelt die Aufnahme um und fügt den Text ein.
fn process(
    app: &AppHandle,
    loaded: &mut Option<(&'static str, Transcriber)>,
    job: Job,
) -> Result<(), String> {
    let state = app.state::<State>();
    let model = model::find(&state.config().model);
    // Nach einem gescheiterten Download versucht es der nächste Tastendruck erneut.
    let transcriber = match loaded {
        Some((id, ready)) if *id == model.id => ready,
        _ => {
            let mut shown = None;
            let models = state.data_dir.join("models");
            let speech = model::SPEECH_MODEL.ensure(&models, |_| ())?;
            let path = model.ensure(&models, |done| {
                let percent = done * 100 / model.size;
                if shown.replace(percent) != Some(percent) {
                    ui::show_download(app, percent);
                }
            })?;
            // Das alte Modell zuerst freigeben, damit nie zwei im Speicher liegen.
            *loaded = None;
            let ready = Transcriber::load(&path, &speech)?;
            log(&format!("Modell geladen: {}", model.id));
            &mut loaded.insert((model.id, ready)).1
        }
    };
    let Job::Transcribe(samples, target) = job else {
        return Ok(());
    };
    let seconds = samples.len() as f32 / audio::WHISPER_RATE as f32;
    let start = Instant::now();
    let text = transcriber.transcribe(&samples)?;
    log(&format!(
        "{seconds:.1} s Aufnahme in {:?} umgewandelt, Text: {}",
        start.elapsed(),
        text.is_some()
    ));
    match text {
        Some(text) => state
            .platform
            .get()
            .ok_or("Redewelle startet noch")?
            .insert(&text, target),
        None => Ok(()),
    }
}
