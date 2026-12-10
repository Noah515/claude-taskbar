//! Wiring: core -> `snapshot` event -> windows, and the Tauri commands the UI calls.
use crate::{config, core, focus, model::*, server, stats, window};
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager, State};

struct Shared { core: core::CoreHandle, last: Arc<Mutex<Option<Snapshot>>> }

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
fn get_stats() -> stats::Stats { stats::compute_today() }
#[tauri::command]
fn set_sounds(s: State<Shared>, enabled: bool) { let _ = s.core.tx.send(Input::Sounds(enabled)); }

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_snapshot, set_strip_width, focus_session, show_card, hide_card, get_card, get_stats, set_sounds])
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
            let _ = server::spawn(cfg.port, cfg.token, core.tx.clone());
            window::init(app.handle(), env, Box::new(move || { let _ = tx.send(Input::Refresh); }));
            app.manage(Shared { core, last });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("tauri run");
}
