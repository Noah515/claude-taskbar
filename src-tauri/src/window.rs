//! The strip window over the left of the primary taskbar and the lazily created card window above it.
//! One hidden top-level window on a dedicated thread receives TaskbarCreated / display / DPI / settings
//! messages and a 1 s timer; the timer re-asserts TOPMOST and polls theme + visibility.
use crate::model::{SnapshotEnv, Theme};
use crate::win32::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CardRequest { pub kind: String, pub session_id: Option<String>, pub anchor_x: f64, pub width: f64, pub height: f64 }

const NOACTIVATE: isize = 0x0800_0000;
const TOOLWINDOW: isize = 0x80;
const TOPMOST: H = -1;
const FLAGS_ASSERT: u32 = 0x1 | 0x2 | 0x10 | 0x200; // NOMOVE NOSIZE NOACTIVATE NOOWNERZORDER
const FLAGS_PLACE: u32 = 0x10 | 0x200;
const CARD_IDLE_DESTROY: Duration = Duration::from_secs(120);
const MARGIN_LOGICAL: f32 = 8.0;
/// Must match additionalBrowserArgs in tauri.conf.json: windows with different args cannot share a WebView2 process.
/// --disable-gpu drops about 30 MB (the GPU process) and transparency still renders.
const BROWSER_ARGS: &str = "--disable-gpu --renderer-process-limit=1 --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";

static STRIP: AtomicIsize = AtomicIsize::new(0);
static WIDTH: AtomicU32 = AtomicU32::new(360);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static APP: OnceLock<AppHandle> = OnceLock::new();
static ENV: OnceLock<Arc<Mutex<SnapshotEnv>>> = OnceLock::new();
static REFRESH: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
static CARD: Mutex<Option<(CardRequest, Instant)>> = Mutex::new(None);

fn env() -> Arc<Mutex<SnapshotEnv>> { ENV.get().expect("window::init not called").clone() }
fn scale() -> f32 { let h = STRIP.load(SeqCst); if h == 0 { 1.0 } else { unsafe { GetDpiForWindow(h) as f32 / 96.0 } } }
fn visible() -> bool { env().lock().unwrap().visible }

/// Free width left of the first taskbar button (UI Automation), minus margins; 360 until measured.
fn budget_px(dpr: f32) -> u32 {
    match crate::uia::left_px() {
        Some(l) => ((l as f32 / dpr) as i32 - 16).clamp(300, 440) as u32,
        None => 360,
    }
}

fn place() {
    let me = STRIP.load(SeqCst);
    if me == 0 { return; }
    let (r, s) = (rect(taskbar()), scale());
    let budget = env().lock().unwrap().budget_px;
    let w = WIDTH.load(SeqCst).clamp(40, budget.max(40));
    let (x, wpx, hpx) = (r.l + (MARGIN_LOGICAL * s) as i32, (w as f32 * s) as i32, r.b - r.t);
    let cur = rect(me);
    if (cur.l, cur.t, cur.r - cur.l, cur.b - cur.t) == (x, r.t, wpx, hpx) { return; } // no-op moves still cost a repaint
    unsafe { SetWindowPos(me, TOPMOST, x, r.t, wpx, hpx, FLAGS_PLACE); }
}

fn reassert() {
    if visible() { unsafe { SetWindowPos(STRIP.load(SeqCst), TOPMOST, 0, 0, 0, 0, FLAGS_ASSERT); } }
}

/// Hide while a full-screen app/presentation is up or the taskbar is auto-hidden and tucked away.
fn should_show() -> bool {
    unsafe {
        let mut st = 0i32;
        if SHQueryUserNotificationState(&mut st) == 0 && matches!(st, 2 | 3 | 4) { return false; }
        let mut d: AppBarData = std::mem::zeroed();
        d.size = std::mem::size_of::<AppBarData>() as u32;
        let autohide = SHAppBarMessage(4, &mut d) & 1 != 0; // ABM_GETSTATE, ABS_AUTOHIDE
        !(autohide && rect(taskbar()).t >= GetSystemMetrics(1) - 4)
    }
}

/// Re-read theme, DPI and visibility; notify the core and show/hide the strip when anything changed.
fn update_env() {
    let Some(app) = APP.get() else { return };
    let (theme, vis, dpr) = (if crate::theme::taskbar_is_light() { Theme::Light } else { Theme::Dark }, should_show(), scale());
    let budget = budget_px(dpr);
    let changed = {
        let e = env();
        let mut e = e.lock().unwrap();
        let c = e.theme != theme || e.visible != vis || (e.dpr - dpr).abs() > f32::EPSILON || e.budget_px != budget;
        (e.theme, e.visible, e.dpr, e.budget_px) = (theme, vis, dpr, budget);
        c
    };
    place();
    if changed {
        if let Some(w) = app.get_webview_window("strip") { let _ = if vis { w.show() } else { w.hide() }; }
        if vis { reassert(); }
        if let Some(f) = REFRESH.get() { f(); }
    }
}

fn card_gc() {
    let expired = matches!(&*CARD.lock().unwrap(), Some((_, t)) if t.elapsed() > CARD_IDLE_DESTROY);
    if !expired { return; }
    if let Some(w) = APP.get().and_then(|a| a.get_webview_window("card")) {
        if w.is_visible().unwrap_or(false) { return; }
        let _ = w.close();
    }
    *CARD.lock().unwrap() = None;
}

unsafe extern "system" fn on_foreground(_: H, _: u32, fg: H, _: i32, _: i32, _: u32, _: u32) { crate::focus::foreground_changed(fg); reassert(); }

unsafe extern "system" fn wndproc(h: H, m: u32, wp: usize, lp: isize) -> isize {
    const WM_TIMER: u32 = 0x113; const WM_DISPLAYCHANGE: u32 = 0x7E; const WM_DPICHANGED: u32 = 0x2E0; const WM_SETTINGCHANGE: u32 = 0x1A;
    let tc = TASKBAR_CREATED.load(SeqCst);
    if (tc != 0 && m == tc) || m == WM_DISPLAYCHANGE || m == WM_DPICHANGED || m == WM_SETTINGCHANGE {
        update_env();
    } else if m == WM_TIMER {
        reassert();
        update_env();
        card_gc();
    }
    DefWindowProcW(h, m, wp, lp)
}

fn message_thread() {
    unsafe {
        TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), SeqCst);
        let cls = wide("ClaudeTaskbarMsg");
        let wc = WndClass { style: 0, proc_: wndproc, cb_cls: 0, cb_wnd: 0, inst: 0, icon: 0, cursor: 0, bg: 0, menu: std::ptr::null(), name: cls.as_ptr() };
        RegisterClassW(&wc);
        // hidden top-level window (message-only windows do not receive broadcasts)
        let h = CreateWindowExW(0, cls.as_ptr(), cls.as_ptr(), 0, 0, 0, 0, 0, 0, 0, 0, std::ptr::null());
        SetWinEventHook(3, 3, 0, on_foreground, 0, 0, 0); // EVENT_SYSTEM_FOREGROUND
        SetTimer(h, 1, 2000, 0);
        let mut m: Msg = std::mem::zeroed();
        while GetMessageW(&mut m, 0, 0, 0) > 0 { TranslateMessage(&m); DispatchMessageW(&m); }
    }
}

fn no_activate(hwnd: H) { unsafe { SetWindowLongPtrW(hwnd, -20, GetWindowLongPtrW(hwnd, -20) | NOACTIVATE | TOOLWINDOW); } }

pub fn init(app: &AppHandle, env_: Arc<Mutex<SnapshotEnv>>, refresh: Box<dyn Fn() + Send + Sync>) {
    let _ = (APP.set(app.clone()), ENV.set(env_), REFRESH.set(refresh));
    let win = app.get_webview_window("strip").expect("strip window missing from tauri.conf.json");
    let hwnd = win.hwnd().expect("strip hwnd").0 as isize;
    STRIP.store(hwnd, SeqCst);
    no_activate(hwnd);
    env().lock().unwrap().visible = false; // update_env shows the window once it knows
    update_env();
    crate::uia::spawn();
    std::thread::spawn(message_thread);
}

/// Logical px, from the UI after each layout change.
pub fn set_width(_app: &AppHandle, logical: u32) { WIDTH.store(logical, SeqCst); place(); }

static CARD_STATS: AtomicBool = AtomicBool::new(false);
static CARD_GEN: AtomicU32 = AtomicU32::new(0);
static CARD_PENDING: AtomicBool = AtomicBool::new(false);
static CARD_BLUR_AT: Mutex<Option<Instant>> = Mutex::new(None);

pub fn show_card(app: &AppHandle, req: &CardRequest) {
    let stats = req.kind == "stats";
    let existing = app.get_webview_window("card");
    if stats {
        // second click on the meter closes; a click that just blurred the popover counts as that second click
        let open = existing.as_ref().map_or(false, |w| w.is_visible().unwrap_or(false)) && CARD_STATS.load(SeqCst);
        let blurred = matches!(*CARD_BLUR_AT.lock().unwrap(), Some(t) if t.elapsed() < Duration::from_millis(400));
        if open || blurred { hide_card(app); return; }
    }
    let fresh = existing.is_none();
    let win = match existing {
        Some(w) => w,
        None => {
            let b = tauri::WebviewWindowBuilder::new(app, "card", tauri::WebviewUrl::App("card.html".into()))
                .transparent(true).decorations(false).always_on_top(true).skip_taskbar(true)
                .shadow(false).resizable(false).focused(false).visible(false).additional_browser_args(BROWSER_ARGS)
                .inner_size(req.width, req.height);
            let Ok(w) = b.build() else { return };
            let a = app.clone();
            w.on_window_event(move |e| {
                if let tauri::WindowEvent::Focused(false) = e {
                    if CARD_STATS.load(SeqCst) { *CARD_BLUR_AT.lock().unwrap() = Some(Instant::now()); hide_card(&a); }
                }
            });
            w
        }
    };
    let Ok(hw) = win.hwnd().map(|h| h.0 as isize) else { return };
    // hide and blank the old content first so the other card's contents never show
    let _ = win.hide();
    unsafe {
        let ex = GetWindowLongPtrW(hw, -20) | TOOLWINDOW;
        SetWindowLongPtrW(hw, -20, if stats { ex & !NOACTIVATE } else { ex | NOACTIVATE }); // popover takes focus, hover card never does
    }
    let (s, tb, strip) = (scale(), rect(taskbar()), rect(STRIP.load(SeqCst)));
    let (w, h) = ((req.width as f32 * s) as i32, (req.height as f32 * s) as i32);
    let x = strip.l + (req.anchor_x as f32 * s) as i32;
    let y = tb.t - (MARGIN_LOGICAL * s) as i32 - h;
    unsafe { SetWindowPos(hw, TOPMOST, x, y, w, h, FLAGS_PLACE); }
    CARD_STATS.store(stats, SeqCst);
    CARD_PENDING.store(true, SeqCst);
    let gen = CARD_GEN.fetch_add(1, SeqCst) + 1;
    *CARD.lock().unwrap() = Some((req.clone(), Instant::now()));
    let _ = app.emit_to("card", "card", req.clone());
    // a freshly created page may not be listening yet (it can also call get_card()); and never wait forever for card_ready
    let (a, r) = (app.clone(), req.clone());
    std::thread::spawn(move || {
        if fresh { std::thread::sleep(Duration::from_millis(500)); let _ = a.emit_to("card", "card", r); }
        std::thread::sleep(Duration::from_millis(if fresh { 600 } else { 500 }));
        if CARD_GEN.load(SeqCst) == gen { card_ready(&a); }
    });
}

/// The page has painted the new content: show the window now.
pub fn card_ready(app: &AppHandle) {
    if !CARD_PENDING.swap(false, SeqCst) { return; }
    let Some(win) = app.get_webview_window("card") else { return };
    let _ = win.show();
    if CARD_STATS.load(SeqCst) { if let Ok(h) = win.hwnd() { unsafe { SetForegroundWindow(h.0 as isize); } } }
}

/// Tray "Settings…": a normal window (focus, taskbar button, not topmost) created on open and destroyed on close.
pub fn open_settings(app: &AppHandle) {
    let app = app.clone();
    // building a window from the menu callback can deadlock, so hop to the async runtime like show_card does
    tauri::async_runtime::spawn(async move {
        if let Some(w) = app.get_webview_window("settings") {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
            return;
        }
        let b = tauri::WebviewWindowBuilder::new(&app, "settings", tauri::WebviewUrl::App("settings.html".into()))
            .title("Claude Taskbar settings").inner_size(420.0, 440.0).resizable(false).maximizable(false).center()
            .additional_browser_args(BROWSER_ARGS);
        if let Err(e) = b.build() { crate::app::log(&format!("settings window: {e}")); }
    });
}

pub fn hide_card(app: &AppHandle) {
    CARD_PENDING.store(false, SeqCst);
    CARD_STATS.store(false, SeqCst);
    if let Some(w) = app.get_webview_window("card") { let _ = w.hide(); }
    let _ = app.emit_to("strip", "card_hidden", ()); // keeps the strip's open flag honest
    if let Some((_, t)) = CARD.lock().unwrap().as_mut() { *t = Instant::now(); }
}

pub fn last_card() -> Option<CardRequest> { CARD.lock().unwrap().as_ref().map(|(r, _)| r.clone()) }
