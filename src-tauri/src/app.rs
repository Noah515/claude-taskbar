//! Wiring: core -> `snapshot` event -> windows, the Tauri commands the UI calls, tray and hook setup.
use crate::{autostart, config, core, focus, hooks_ctl, model::*, server, stats, tray, window};
use std::io::Write;
use std::sync::{mpsc::Sender, Arc, Mutex};
use tauri::{Emitter, Manager, State};

/// Shared with the tray handlers.
pub struct Ctx {
    pub cfg: Mutex<config::Config>,
    pub tx: Sender<Input>,
    /// Persistent tray note, e.g. a busy port.
    pub note: Mutex<Option<String>>,
    pub tray: std::sync::OnceLock<tray::Tray>,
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
    let mut w = s.core.windows.lock().unwrap().get(&session_id).cloned();
    // no recorded window (session predates the widget): find its claude.exe by working folder
    if w.is_none() {
        let cwd = s.last.lock().unwrap().as_ref().and_then(|snap| snap.sessions.iter().find(|x| x.id == session_id).map(|x| x.cwd.clone()));
        w = cwd.and_then(|c| crate::hook_cli::find_window_for_session(&session_id, &c)).map(|(pid, hwnd)| crate::model::WindowRef { pid, hwnd: hwnd as i64 });
    }
    let r = focus::focus_session(w.clone());
    log(&format!("click {session_id}: window={w:?} -> {r:?}"));
    r
}
#[tauri::command]
fn open_settings(app: tauri::AppHandle) { window::open_settings(&app) }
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
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct HooksStatus { state: &'static str, text: String }

fn hooks_status_of(st: &hooks_ctl::HooksState) -> HooksStatus {
    use hooks_ctl::HooksState as H;
    HooksStatus { state: match st { H::Installed => "installed", H::NotInstalled => "not-installed", H::Outdated => "outdated", H::Failed(_) => "failed" }, text: st.text() }
}

fn prefs_of(c: &config::Config) -> Prefs {
    Prefs { sounds_permission: c.sounds_permission, sounds_done: c.sounds_done, toast_permission: c.toast_permission,
        toast_done: c.toast_done, toast_usage: c.toast_usage, usage_warn_pct: c.usage_warn_pct }
}

#[tauri::command]
fn get_settings(ctx: State<Arc<Ctx>>) -> config::Settings { ctx.cfg.lock().unwrap().settings(autostart::is_enabled()) }

#[tauri::command]
fn set_settings(app: tauri::AppHandle, ctx: State<Arc<Ctx>>, settings: config::Settings) -> Result<config::Settings, String> {
    let mut cfg = ctx.cfg.lock().unwrap();
    cfg.apply(&settings);
    config::save(&cfg).map_err(|e| format!("could not save settings: {e}"))?;
    if settings.start_with_windows != autostart::is_enabled() { autostart::set(settings.start_with_windows)?; }
    let _ = ctx.tx.send(Input::Prefs(prefs_of(&cfg)));
    let out = cfg.settings(autostart::is_enabled());
    let _ = app.emit("settings", out.clone());
    Ok(out)
}

fn hooks_now(ctx: &Ctx) -> hooks_ctl::HooksState {
    let cfg = ctx.cfg.lock().unwrap();
    hooks_ctl::state(&hooks_ctl::settings_path(), &hooks_ctl::plan(&cfg))
}

/// Explicit user action (tray or Settings): install or remove the hooks, then refresh the tray status line.
pub fn change_hooks(ctx: &Ctx, install: bool) -> hooks_ctl::HooksState {
    let mut cfg = ctx.cfg.lock().unwrap();
    let path = hooks_ctl::settings_path();
    let res = if install { hooks_ctl::install(&path, &mut cfg) } else { hooks_ctl::uninstall(&path, &mut cfg) };
    let st = match res {
        Ok(r) => { log(&format!("{} hooks: changed={} backup={:?}", if install { "installed" } else { "removed" }, r.changed, r.backup)); if install { hooks_ctl::HooksState::Installed } else { hooks_ctl::HooksState::NotInstalled } }
        Err(e) => { log(&format!("hook setup failed: {e}")); hooks_ctl::HooksState::Failed(e.to_string()) }
    };
    if let Some(t) = ctx.tray.get() { t.show(&st, ctx.note.lock().unwrap().as_deref()); }
    st
}

#[tauri::command]
fn hooks_status(ctx: State<Arc<Ctx>>) -> HooksStatus { hooks_status_of(&hooks_now(&ctx)) }
#[tauri::command]
fn install_hooks(ctx: State<Arc<Ctx>>) -> HooksStatus { hooks_status_of(&change_hooks(&ctx, true)) }
#[tauri::command]
fn uninstall_hooks(ctx: State<Arc<Ctx>>) -> HooksStatus { hooks_status_of(&change_hooks(&ctx, false)) }

pub fn run() {
    if !crate::win32::single_instance() { return; } // already running: exit quietly
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_snapshot, set_strip_width, focus_session, show_card, hide_card, get_card, card_ready, get_stats, get_settings, set_settings, hooks_status, install_hooks, uninstall_hooks, open_settings])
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
            let _ = tx.send(Input::Prefs(prefs_of(&cfg)));

            // hook server: a failed bind is logged and shown in the tray, not swallowed
            let note = server::spawn(cfg.port, cfg.token.clone(), core.tx.clone()).err()
                .map(|e| format!("Port {} unavailable ({e}): hooks inactive", cfg.port));
            if let Some(n) = &note { log(n); }

            // repair hooks the user approved earlier; never installs from scratch
            let settings = hooks_ctl::settings_path();
            if let Some(r) = hooks_ctl::repair_if_approved(&settings, &cfg) { log(&format!("hook repair: {r:?}")); }
            let hooks = hooks_ctl::state(&settings, &hooks_ctl::plan(&cfg));

            let ctx = Arc::new(Ctx { cfg: Mutex::new(cfg), tx: tx.clone(), note: Mutex::new(note.clone()), tray: Default::default() });
            match tray::init(app.handle(), ctx.clone(), hooks, note) { Ok(t) => { let _ = ctx.tray.set(t); } Err(e) => log(&format!("tray: {e}")) }
            app.manage(ctx);

            let tx2 = tx.clone();
            window::init(app.handle(), env, Box::new(move || { let _ = tx2.send(Input::Refresh); }));
            crate::usage::spawn(core.tx.clone(), core.activity.clone(), Arc::new(std::sync::atomic::AtomicBool::new(false)));
            app.manage(Shared { core, last });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("tauri run");
}
