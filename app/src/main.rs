#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod clipboard;
mod config;
mod i18n;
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
use i18n::tr;
use platform::{Current, Platform, Setup, Target};
use transcribe::Transcriber;
use ui::Status;

pub enum Event {
    Pressed(Target),
    Released,
    Failed(String),
}

pub enum Job {
    /// Get the chosen model ready before anyone speaks.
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
    /// Copy of the settings, so that nobody holds the lock longer than necessary.
    fn config(&self) -> Config {
        self.config.lock().unwrap().clone()
    }

    fn update_config(&self, change: impl FnOnce(&mut Config)) -> Result<(), String> {
        let mut config = self.config.lock().unwrap();
        change(&mut config);
        config.save(&self.config_path).map_err(|e| {
            tr!(
                "Settings not saved: {e}",
                "Einstellungen nicht gespeichert: {e}"
            )
        })
    }
}

/// Messages with a timestamp. Recognized text must never end up here.
pub fn log(message: &str) {
    static START: OnceLock<Instant> = OnceLock::new();
    let elapsed = START.get_or_init(Instant::now).elapsed();
    eprintln!("[{:9.3}] {message}", elapsed.as_secs_f64());
}

fn main() {
    // Only under XWayland may the overlay refuse focus and choose its position (ADR 0005).
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_some() && std::env::var_os("GDK_BACKEND").is_none() {
        // SAFETY: No other thread is running yet.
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
            ui::set_language,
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
            // On every start, so that the entry points to the program currently in use.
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
        .expect("Redewelle cannot start")
        .run(|_, event| {
            // Keep running without windows; only "Quit" in the tray sets a code.
            if let RunEvent::ExitRequested {
                api, code: None, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}

/// Records while the key is held.
fn record(app: &AppHandle, events: &mpsc::Receiver<Event>, jobs: &mpsc::Sender<Job>) {
    let mut recording = None;
    for event in events {
        match event {
            // Key repeat must not restart the running recording.
            Event::Pressed(_) if recording.is_some() => {}
            Event::Pressed(target) => {
                let microphone = app.state::<State>().config().microphone;
                let start = Instant::now();
                match audio::Recording::start(microphone.as_deref()) {
                    Ok(started) => {
                        log(&format!("Recording started after {:?}", start.elapsed()));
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

/// Transcribes recordings one after the other and inserts the text.
fn work(app: &AppHandle, jobs: &mpsc::Receiver<Job>) {
    let mut loaded = None;
    for job in jobs {
        let result = process(app, &mut loaded, job);
        ui::finish(app, result);
    }
}

/// Gets the model ready, transcribes the recording and inserts the text.
fn process(
    app: &AppHandle,
    loaded: &mut Option<(&'static str, Transcriber)>,
    job: Job,
) -> Result<(), String> {
    let state = app.state::<State>();
    let config = state.config();
    let model = model::find(&config.model);
    // After a failed download the next key press tries again.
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
            // Free the old model first, so that there are never two in memory.
            *loaded = None;
            let ready = Transcriber::load(&path, &speech)?;
            log(&format!("Model loaded: {}", model.id));
            &mut loaded.insert((model.id, ready)).1
        }
    };
    let Job::Transcribe(samples, target) = job else {
        return Ok(());
    };
    let seconds = samples.len() as f32 / audio::WHISPER_RATE as f32;
    let start = Instant::now();
    let text = transcriber.transcribe(&samples, config.language)?;
    log(&format!(
        "Transcribed {seconds:.1} s of audio in {:?}, text: {}",
        start.elapsed(),
        text.is_some()
    ));
    match text {
        Some(text) => state
            .platform
            .get()
            .ok_or_else(ui::still_starting)?
            .insert(&text, target),
        None => Ok(()),
    }
}
