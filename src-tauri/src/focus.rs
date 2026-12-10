//! Bring a session's terminal window to the front. Call only from the click handler:
//! Windows allows SetForegroundWindow for the process that just received user input.
use crate::model::WindowRef;
use crate::win32::*;
use serde::Serialize;

#[derive(Serialize, Debug, PartialEq)]
pub struct FocusResult { pub ok: bool, pub reason: Option<&'static str> }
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
        // second click on the already-focused terminal minimizes it (the strip is NOACTIVATE, so foreground is still the terminal)
        if GetForegroundWindow() == h && IsIconic(h) == 0 { ShowWindow(h, 6); return FocusResult { ok: true, reason: Some("minimized") }; } // SW_MINIMIZE
        if IsIconic(h) != 0 { ShowWindow(h, 9); } // SW_RESTORE
        SetForegroundWindow(h);
        std::thread::sleep(std::time::Duration::from_millis(150));
        if GetForegroundWindow() == h { return FocusResult { ok: true, reason: None }; }
        // denied: flash the taskbar button instead (FLASHW_ALL | FLASHW_TIMERNOFG)
        FlashWindowEx(&FlashInfo { size: std::mem::size_of::<FlashInfo>() as u32, hwnd: h, flags: 3 | 12, count: 3, timeout: 0 });
    }
    fail("denied")
}
