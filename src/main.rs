#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{
    AppHandle, LogicalPosition, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder,
};
use tazyy::engine::{self, Status};
use tazyy::models::{CLEANUP, Model, SPEECH};
use tazyy::platform;

const WIDTH: f64 = 420.0;
const HEIGHT: f64 = 80.0;

struct Last(Mutex<String>);

struct Setup {
    folder: PathBuf,
    speech: Arc<Download>,
    cleanup: Arc<Download>,
}

#[derive(Default)]
struct Download {
    running: AtomicBool,
    done: AtomicU64,
    error: Mutex<Option<String>>,
}

#[derive(Serialize)]
struct SetupState {
    mac: bool,
    hotkey: &'static str,
    notice: Option<&'static str>,
    allowed: bool,
    speech: ModelState,
    cleanup: ModelState,
}

#[derive(Serialize)]
struct ModelState {
    installed: bool,
    running: bool,
    done: u64,
    size: u64,
    error: Option<String>,
}

impl Setup {
    fn find(&self, name: &str) -> Option<(&'static Model, &Arc<Download>)> {
        match name {
            "speech" => Some((&SPEECH, &self.speech)),
            "cleanup" => Some((&CLEANUP, &self.cleanup)),
            _ => None,
        }
    }

    fn state(&self, model: &Model, download: &Download) -> ModelState {
        ModelState {
            installed: model.installed(&self.folder),
            running: download.running.load(Ordering::SeqCst),
            done: download.done.load(Ordering::Relaxed),
            size: model.size,
            error: download.error.lock().unwrap().clone(),
        }
    }
}

#[tauri::command]
fn setup_state(setup: State<Setup>) -> SetupState {
    SetupState {
        mac: cfg!(target_os = "macos"),
        hotkey: platform::HOTKEY,
        notice: platform::notice(),
        allowed: platform::has_permission(false),
        speech: setup.state(&SPEECH, &setup.speech),
        cleanup: setup.state(&CLEANUP, &setup.cleanup),
    }
}

#[tauri::command]
fn download(name: String, setup: State<Setup>) {
    let Some((model, download)) = setup.find(&name) else { return };
    if model.installed(&setup.folder) || download.running.swap(true, Ordering::SeqCst) {
        return;
    }
    *download.error.lock().unwrap() = None;
    let (download, folder) = (download.clone(), setup.folder.clone());
    std::thread::spawn(move || {
        if let Err(err) = model.download(&folder, &download.done) {
            eprintln!("download failed: {err:#}");
            *download.error.lock().unwrap() = Some(err.to_string());
        }
        download.running.store(false, Ordering::SeqCst);
    });
}

#[tauri::command]
fn remove(name: String, setup: State<Setup>) -> Result<(), String> {
    match setup.find(&name) {
        Some((model, _)) => model.remove(&setup.folder).map_err(|err| err.to_string()),
        None => Ok(()),
    }
}

#[tauri::command]
fn allow() {
    platform::has_permission(true);
}

fn main() {
    tauri::Builder::default()
        .manage(Last(Mutex::default()))
        .invoke_handler(tauri::generate_handler![setup_state, download, remove, allow])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let folder = match std::env::var_os("TAZYY_DATA") {
                Some(folder) => folder.into(),
                None => app.path().app_data_dir()?,
            };
            create_dictionary(&folder)?;
            app.manage(Setup {
                folder: folder.clone(),
                speech: Arc::default(),
                cleanup: Arc::default(),
            });

            let pill = WebviewWindowBuilder::new(app, "pill", WebviewUrl::default())
                .inner_size(WIDTH, HEIGHT)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .resizable(false)
                .always_on_top(true)
                .visible_on_all_workspaces(true)
                .skip_taskbar(true)
                .focused(false)
                .focusable(false)
                .build()?;
            pill.set_ignore_cursor_events(true)?;
            if let Some(monitor) = pill.primary_monitor()? {
                let area = monitor.size().to_logical::<f64>(monitor.scale_factor());
                pill.set_position(LogicalPosition::new(
                    (area.width - WIDTH) / 2.0,
                    area.height - HEIGHT - 90.0,
                ))?;
            }

            let hint = format!("Hold {} to dictate", platform::HOTKEY);
            let hint = MenuItem::with_id(app, "hint", hint, false, None::<&str>)?;
            let copy = MenuItem::with_id(app, "copy", "Copy last dictation", true, None::<&str>)?;
            let words = MenuItem::with_id(app, "words", "Edit dictionary", true, None::<&str>)?;
            let setup = MenuItem::with_id(app, "setup", "Setup", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit tazyy", true, None::<&str>)?;
            let dictionary = engine::dictionary_path(&folder);
            TrayIconBuilder::new()
                .icon_templated(app.default_window_icon().unwrap().clone())
                .menu(&Menu::with_items(app, &[&hint, &copy, &words, &setup, &quit])?)
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    "copy" => {
                        let last = app.state::<Last>().0.lock().unwrap().clone();
                        if !last.is_empty() {
                            let _ = platform::copy(&last);
                        }
                    }
                    "words" => platform::open_text(&dictionary),
                    "setup" => open_setup(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            if !SPEECH.installed(&folder)
                || !platform::has_permission(false)
                || platform::notice().is_some()
            {
                open_setup(app.handle());
            }
            let handle = app.handle().clone();
            engine::start(folder, move |status| show(&handle, status));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("could not start tazyy")
        .run(|_, event| match event {
            RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
            // llama.cpp aborts if the process exits normally while its model is still loaded.
            RunEvent::Exit => unsafe { _exit(0) },
            _ => {}
        });
}

unsafe extern "C" {
    fn _exit(code: i32) -> !;
}

fn open_setup(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("setup") {
        let _ = window.set_focus();
        return;
    }
    let window = WebviewWindowBuilder::new(app, "setup", WebviewUrl::App("setup.html".into()))
        .title("tazyy")
        .inner_size(460.0, 440.0)
        .resizable(false)
        .center()
        .build();
    match window {
        Ok(window) => drop(window.set_focus()),
        Err(err) => eprintln!("could not open the setup window: {err}"),
    }
}

fn create_dictionary(folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let path = engine::dictionary_path(folder);
    if !path.exists() {
        std::fs::write(path, "# Names and words tazyy should know, one per line.\n")?;
    }
    Ok(())
}

fn show(app: &AppHandle, status: Status) {
    let (state, message, level) = match status {
        Status::Ready => ("ready", String::new(), 0.0),
        Status::Listening(level) => ("listening", String::new(), level),
        Status::Working => ("working", String::new(), 0.0),
        Status::Done(text) => {
            *app.state::<Last>().0.lock().unwrap() = text;
            ("ready", String::new(), 0.0)
        }
        Status::Failed(message) => {
            eprintln!("{message}");
            ("alert", message, 0.0)
        }
    };
    if let Some(pill) = app.get_webview_window("pill") {
        let script = format!("window.show?.({state:?}, {}, {level})", json(&message));
        let _ = pill.eval(script);
    }
}

fn json(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}
