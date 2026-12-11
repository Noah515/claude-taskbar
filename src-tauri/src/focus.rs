//! Bring a session's terminal window to the front. Call only from the click handler:
//! Windows allows SetForegroundWindow for the process that just received user input.
use crate::model::WindowRef;
use crate::win32::*;
use serde::Serialize;

#[derive(Serialize, Debug, PartialEq)]
pub struct FocusResult { pub ok: bool, pub reason: Option<&'static str> }
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
/// The terminal window we last brought to the front (0 = none / minimized since).
static LAST: AtomicIsize = AtomicIsize::new(0);
const fn fail(r: &'static str) -> FocusResult { FocusResult { ok: false, reason: Some(r) } }

struct Search { pid: u32, best: H, area: i64 }
unsafe extern "system" fn each(h: H, l: isize) -> i32 {
    let s = &mut *(l as *mut Search);
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, &mut pid);
    // visible, unowned, not a tool window
    if pid == s.pid && IsWindowVisible(h) != 0 && GetWindow(h, 4) == 0 && GetWindowLongPtrW(h, -20) & 0x80 == 0 {
        let r = rect(h);
        let a = (r.r - r.l) as i64 * (r.b - r.t) as i64;
        if a > s.area { s.area = a; s.best = h; }
    }
    1
}

/// The stored hwnd if it still belongs to `pid`, else the largest visible top-level window of `pid`.
fn resolve(w: WindowRef) -> Option<H> {
    unsafe {
        let h = w.hwnd as H;
        let mut pid = 0u32;
        if h != 0 && IsWindow(h) != 0 { GetWindowThreadProcessId(h, &mut pid); if pid == w.pid { return Some(h); } }
        let mut s = Search { pid: w.pid, best: 0, area: 0 };
        EnumWindows(each, &mut s as *mut Search as isize);
        (s.best != 0).then_some(s.best)
    }
}

pub fn focus_session(win: Option<WindowRef>) -> FocusResult {
    let Some(w) = win else { return fail("unavailable") };
    let Some(h) = resolve(w.clone()) else { return fail(if pid_alive(w.pid) { "no-window" } else { "dead" }) };
    unsafe {
        let fg = GetForegroundWindow();
        let mut fg_pid = 0u32;
        let fg_thread = GetWindowThreadProcessId(fg, &mut fg_pid);
        // a click can activate our own strip/WebView, so "ours is in front and we last raised h" also counts as in front
        let in_front = fg == h || (fg_pid == std::process::id() && LAST.load(Relaxed) == h);
        if in_front && IsIconic(h) == 0 {
            ShowWindow(h, 6); // SW_MINIMIZE
            LAST.store(0, Relaxed);
            return FocusResult { ok: true, reason: Some("minimized") };
        }
        if IsIconic(h) != 0 { ShowWindow(h, 9); } // SW_RESTORE
        // the click may have gone to the WebView process, not ours, so borrow the foreground thread's input state
        let me = GetCurrentThreadId();
        let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, 1) != 0;
        BringWindowToTop(h);
        SetForegroundWindow(h);
        if attached { AttachThreadInput(me, fg_thread, 0); }
        std::thread::sleep(std::time::Duration::from_millis(150));
        if GetForegroundWindow() == h { LAST.store(h, Relaxed); return FocusResult { ok: true, reason: None }; }
        // denied: flash the taskbar button instead (FLASHW_ALL | FLASHW_TIMERNOFG)
        FlashWindowEx(&FlashInfo { size: std::mem::size_of::<FlashInfo>() as u32, hwnd: h, flags: 3 | 12, count: 3, timeout: 0 });
    }
    fail("denied")
}

/// Another app came to the front: forget the last-raised terminal so a click raises it again instead of minimizing.
pub fn foreground_changed(fg: H) {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(fg, &mut pid); }
    if fg != LAST.load(Relaxed) && pid != std::process::id() { LAST.store(0, Relaxed); }
}
