//! Wiring: core -> `snapshot` event -> windows, the Tauri commands the UI calls, tray and hook setup.
use crate::{config, core, focus, hooks_ctl, model::*, server, stats, tray, window};
use std::io::Write;
use std::sync::{mpsc::Sender, Arc, Mutex};
use tauri::{Emitter, Manager, State};

/// Shared with the tray handlers.
pub struct Ctx {
    pub cfg: Mutex<config::Config>,
    pub tx: Sender<Input>,
    /// Persistent tray note, e.g. a busy port.
    pub note: Mutex<Option<String>>,
}

struct Shared { core: core::CoreHandle, last: Arc<Mutex<Option<Snapshot>>> }

/// Append to %APPDATA%\claude-taskbar\widget.log (best effort).
pub fn log(msg: &str) {
    let path = config::dir().join("widget.log");
    let _ = std::fs::create_dir_all(config::dir());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {msg}", core::now_ms());
    }
}

#[tauri::command]
fn get_snapshot(s: State<Shared>) -> Option<Snapshot> { s.last.lock().unwrap().clone() }
#[tauri::command]
fn set_strip_width(app: tauri::AppHandle, width: u32) { window::set_width(&app, width) }
#[tauri::command]
fn focus_session(s: State<Shared>, session_id: String) -> focus::FocusResult {
    let w = s.core.windows.lock().unwrap().get(&session_id).cloned();
    focus::focus_session(w)
}
// async: creating a window from a sync command can deadlock on Windows
#[tauri::command]
async fn show_card(app: tauri::AppHandle, req: window::CardRequest) { window::show_card(&app, &req) }
#[tauri::command]
fn hide_card(app: tauri::AppHandle) { window::hide_card(&app) }
#[tauri::command]
fn get_card() -> Option<window::CardRequest> { window::last_card() }
#[tauri::command]
fn card_ready(app: tauri::AppHandle) { window::card_ready(&app) }
#[tauri::command]
fn get_stats() -> stats::Stats { stats::compute_today() }
#[tauri::command]
fn set_sounds(s: State<Shared>, enabled: bool) { let _ = s.core.tx.send(Input::Sounds(enabled)); }

pub fn run() {
    if !crate::win32::single_instance() { return; } // already running: exit quietly
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_snapshot, set_strip_width, focus_session, show_card, hide_card, get_card, card_ready, get_stats, set_sounds])
        .setup(|app| {
            let cfg = config::load();
            let env = Arc::new(Mutex::new(SnapshotEnv::default()));
            let last: Arc<Mutex<Option<Snapshot>>> = Arc::new(Mutex::new(None));
            let (h, last2) = (app.handle().clone(), last.clone());
            let sink = Box::new(move |snap: Snapshot| {
                *last2.lock().unwrap() = Some(snap.clone());
                let _ = h.emit("snapshot", snap);
            });
            let core = core::spawn(sink, Box::new(crate::notify::handle), env.clone());
            let tx = core.tx.clone();
            stats::warm(); // first transcript scan runs in the background
            let _ = tx.send(Input::Sounds(cfg.sounds));

            // hook server: a failed bind is logged and shown in the tray, not swallowed
            let note = server::spawn(cfg.port, cfg.token.clone(), core.tx.clone()).err()
                .map(|e| format!("Port {} unavailable ({e}): hooks inactive", cfg.port));
            if let Some(n) = &note { log(n); }

            // repair hooks the user approved earlier; never installs from scratch
            let settings = hooks_ctl::settings_path();
            if let Some(r) = hooks_ctl::repair_if_approved(&settings, &cfg) { log(&format!("hook repair: {r:?}")); }
            let hooks = hooks_ctl::state(&settings, &hooks_ctl::plan(&cfg));

            let ctx = Arc::new(Ctx { cfg: Mutex::new(cfg), tx: tx.clone(), note: Mutex::new(note.clone()) });
            if let Err(e) = tray::init(app.handle(), ctx, hooks, note) { log(&format!("tray: {e}")); }

            let tx2 = tx.clone();
            window::init(app.handle(), env, Box::new(move || { let _ = tx2.send(Input::Refresh); }));
            crate::usage::spawn(core.tx.clone(), core.activity.clone(), Arc::new(std::sync::atomic::AtomicBool::new(false)));
            app.manage(Shared { core, last });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("tauri run");
}
