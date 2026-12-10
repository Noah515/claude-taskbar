#![windows_subsystem = "windows"]
// THROWAWAY risk spike. Control server on 127.0.0.1:47800: /status /hook /mode?m= /target?h= /focus /reassert
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicIsize, AtomicU32, AtomicU8, Ordering::*};
use std::thread;
use std::time::Duration;
use tauri::Manager;

type H = isize;
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Rect { l: i32, t: i32, r: i32, b: i32 }
#[repr(C)]
struct Msg { hwnd: H, msg: u32, w: usize, l: isize, time: u32, pt: [i32; 2] }
#[repr(C)]
struct WndClass {
    style: u32,
    proc_: unsafe extern "system" fn(H, u32, usize, isize) -> isize,
    cb_cls: i32, cb_wnd: i32, inst: H, icon: H, cursor: H, bg: H,
    menu: *const u16, name: *const u16,
}
#[link(name = "user32")]
extern "system" {
    fn FindWindowW(c: *const u16, t: *const u16) -> H;
    fn GetWindowRect(h: H, r: *mut Rect) -> i32;
    fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, hh: i32, f: u32) -> i32;
    fn GetWindow(h: H, cmd: u32) -> H;
    fn IsWindowVisible(h: H) -> i32;
    fn IsIconic(h: H) -> i32;
    fn ShowWindow(h: H, c: i32) -> i32;
    fn GetWindowLongPtrW(h: H, i: i32) -> isize;
    fn SetWindowLongPtrW(h: H, i: i32, v: isize) -> isize;
    fn SetForegroundWindow(h: H) -> i32;
    fn GetForegroundWindow() -> H;
    fn RegisterWindowMessageW(s: *const u16) -> u32;
    fn RegisterClassW(c: *const WndClass) -> u16;
    fn CreateWindowExW(ex: u32, c: *const u16, t: *const u16, st: u32, x: i32, y: i32, w: i32, h: i32, p: H, m: H, i: H, l: *const u8) -> H;
    fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize;
    fn GetMessageW(m: *mut Msg, h: H, a: u32, b: u32) -> i32;
    fn TranslateMessage(m: *const Msg) -> i32;
    fn DispatchMessageW(m: *const Msg) -> isize;
    fn SetWinEventHook(a: u32, b: u32, m: H, cb: unsafe extern "system" fn(H, u32, H, i32, i32, u32, u32), p: u32, t: u32, f: u32) -> H;
    fn GetDpiForWindow(h: H) -> u32;
}

static HWND: AtomicIsize = AtomicIsize::new(0);
static TARGET: AtomicIsize = AtomicIsize::new(0);
static MODE: AtomicU8 = AtomicU8::new(0); // 0 none, 1 timer(1s), 2 event, 3 event+timer
static HOOKS: AtomicU32 = AtomicU32::new(0);
static FGEVENTS: AtomicU32 = AtomicU32::new(0);
static REASSERTS: AtomicU32 = AtomicU32::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static TC_MSG: AtomicU32 = AtomicU32::new(0);
static FOCUS_OK: AtomicIsize = AtomicIsize::new(-1);

fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
fn taskbar() -> H { unsafe { FindWindowW(w("Shell_TrayWnd").as_ptr(), std::ptr::null()) } }

fn place() {
    unsafe {
        let me = HWND.load(SeqCst);
        let mut r = Rect::default();
        GetWindowRect(taskbar(), &mut r);
        let scale = GetDpiForWindow(me) as f32 / 96.0;
        let (ww, hh) = ((240.0 * scale) as i32, r.b - r.t);
        // 0x10 NOACTIVATE | 0x200 NOOWNERZORDER ; -1 = HWND_TOPMOST
        SetWindowPos(me, -1, r.l + (8.0 * scale) as i32, r.t, ww, hh, 0x10 | 0x200);
    }
}
fn reassert() {
    unsafe { SetWindowPos(HWND.load(SeqCst), -1, 0, 0, 0, 0, 0x1 | 0x2 | 0x10 | 0x200); }
    REASSERTS.fetch_add(1, SeqCst);
}
fn above_taskbar() -> bool {
    unsafe {
        let me = HWND.load(SeqCst);
        let mut h = GetWindow(taskbar(), 3); // GW_HWNDPREV
        while h != 0 { if h == me { return true; } h = GetWindow(h, 3); }
        false
    }
}

unsafe extern "system" fn fg_cb(_: H, _: u32, _: H, _: i32, _: i32, _: u32, _: u32) {
    FGEVENTS.fetch_add(1, SeqCst);
    if MODE.load(SeqCst) & 2 != 0 { reassert(); }
}
unsafe extern "system" fn wndproc(h: H, m: u32, wp: usize, lp: isize) -> isize {
    if m == TC_MSG.load(SeqCst) && m != 0 {
        TASKBAR_CREATED.fetch_add(1, SeqCst);
        thread::sleep(Duration::from_millis(0));
        place();
    }
    DefWindowProcW(h, m, wp, lp)
}
fn msg_thread() {
    unsafe {
        TC_MSG.store(RegisterWindowMessageW(w("TaskbarCreated").as_ptr()), SeqCst);
        let cls = w("SpikeMsg");
        let wc = WndClass { style: 0, proc_: wndproc, cb_cls: 0, cb_wnd: 0, inst: 0, icon: 0, cursor: 0, bg: 0, menu: std::ptr::null(), name: cls.as_ptr() };
        RegisterClassW(&wc);
        // hidden top-level (not message-only: broadcasts do not reach those)
        CreateWindowExW(0, cls.as_ptr(), cls.as_ptr(), 0, 0, 0, 0, 0, 0, 0, 0, std::ptr::null());
        SetWinEventHook(3, 3, 0, fg_cb, 0, 0, 0); // EVENT_SYSTEM_FOREGROUND, out of context
        let mut m: Msg = std::mem::zeroed();
        while GetMessageW(&mut m, 0, 0, 0) > 0 { TranslateMessage(&m); DispatchMessageW(&m); }
    }
}
fn timer_thread() {
    loop {
        thread::sleep(Duration::from_secs(1));
        if MODE.load(SeqCst) & 1 != 0 { reassert(); }
    }
}
fn focus() {
    unsafe {
        let t = TARGET.load(SeqCst);
        if t == 0 { return; }
        if IsIconic(t) != 0 { ShowWindow(t, 9); }
        let r = SetForegroundWindow(t);
        thread::sleep(Duration::from_millis(150));
        FOCUS_OK.store(if GetForegroundWindow() == t { 1 } else { 0 }, SeqCst);
        let _ = r;
    }
}
fn status() -> String {
    unsafe {
        let me = HWND.load(SeqCst);
        let mut r = Rect::default();
        GetWindowRect(me, &mut r);
        let ex = GetWindowLongPtrW(me, -20);
        format!(
            "{{\"hwnd\":{},\"visible\":{},\"topmost\":{},\"above_taskbar\":{},\"rect\":[{},{},{},{}],\"mode\":{},\"hooks\":{},\"fg_events\":{},\"reasserts\":{},\"taskbar_created\":{},\"focus_ok\":{},\"fg\":{}}}",
            me, IsWindowVisible(me) != 0, ex & 0x8 != 0, above_taskbar(), r.l, r.t, r.r, r.b,
            MODE.load(SeqCst), HOOKS.load(SeqCst), FGEVENTS.load(SeqCst), REASSERTS.load(SeqCst),
            TASKBAR_CREATED.load(SeqCst), FOCUS_OK.load(SeqCst), GetForegroundWindow()
        )
    }
}
fn serve() {
    let l = TcpListener::bind("127.0.0.1:47800").unwrap();
    for s in l.incoming().flatten() {
        let mut s = s;
        let mut buf = vec![0u8; 8192];
        let n = s.read(&mut buf).unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]).to_string();
        let line = req.lines().next().unwrap_or("").to_string();
        let q = |k: &str| line.split(&format!("{}=", k)).nth(1).map(|v| v.split(|c| c == ' ' || c == '&').next().unwrap().to_string());
        let body = if line.contains("/hook") { HOOKS.fetch_add(1, SeqCst); String::new() }
        else if line.contains("/mode") { MODE.store(q("m").and_then(|v| v.parse().ok()).unwrap_or(0), SeqCst); status() }
        else if line.contains("/target") { TARGET.store(q("h").and_then(|v| v.parse().ok()).unwrap_or(0), SeqCst); status() }
        else if line.contains("/focus") { focus(); status() }
        else if line.contains("/reassert") { reassert(); status() }
        else if line.contains("/place") { place(); status() }
        else { status() };
        let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{}", body.len(), body).as_bytes());
    }
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let win = app.get_webview_window("main").unwrap();
            let h = win.hwnd().unwrap().0 as isize;
            HWND.store(h, SeqCst);
            unsafe { SetWindowLongPtrW(h, -20, GetWindowLongPtrW(h, -20) | 0x08000000 | 0x80); } // NOACTIVATE | TOOLWINDOW
            place();
            match std::env::var("SPIKE_VARIANT").as_deref() {
                Ok("noanim") => { let _ = win.eval("document.querySelectorAll('.s').forEach(e=>e.style.animation='none')"); }
                Ok("hidden") => { let w2 = win.clone(); thread::spawn(move || { thread::sleep(Duration::from_secs(3)); let _ = w2.hide(); }); }
                _ => {}
            }
            thread::spawn(serve);
            thread::spawn(msg_thread);
            thread::spawn(timer_thread);
            Ok(())
        })
        .run(tauri::generate_context!())
        .unwrap();
}
