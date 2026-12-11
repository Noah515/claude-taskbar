//! Thin raw bindings for the handful of Win32 calls used by window.rs, focus.rs and theme.rs.
#![allow(non_snake_case, clippy::too_many_arguments)]
pub type H = isize;

#[repr(C)]
#[derive(Default, Clone, Copy, Debug)]
pub struct Rect { pub l: i32, pub t: i32, pub r: i32, pub b: i32 }
#[repr(C)]
pub struct Msg { pub hwnd: H, pub msg: u32, pub w: usize, pub l: isize, pub time: u32, pub pt: [i32; 2] }
#[repr(C)]
pub struct WndClass {
    pub style: u32,
    pub proc_: unsafe extern "system" fn(H, u32, usize, isize) -> isize,
    pub cb_cls: i32, pub cb_wnd: i32, pub inst: H, pub icon: H, pub cursor: H, pub bg: H,
    pub menu: *const u16, pub name: *const u16,
}
#[repr(C)]
pub struct FlashInfo { pub size: u32, pub hwnd: H, pub flags: u32, pub count: u32, pub timeout: u32 }
#[repr(C)]
pub struct AppBarData { pub size: u32, pub hwnd: H, pub callback: u32, pub edge: u32, pub rc: Rect, pub lparam: isize }

#[link(name = "user32")]
extern "system" {
    pub fn FindWindowW(c: *const u16, t: *const u16) -> H;
    pub fn GetWindowRect(h: H, r: *mut Rect) -> i32;
    pub fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, hh: i32, f: u32) -> i32;
    pub fn GetWindow(h: H, cmd: u32) -> H;
    pub fn IsWindow(h: H) -> i32;
    pub fn IsWindowVisible(h: H) -> i32;
    pub fn IsIconic(h: H) -> i32;
    pub fn ShowWindow(h: H, c: i32) -> i32;
    pub fn GetWindowLongPtrW(h: H, i: i32) -> isize;
    pub fn SetWindowLongPtrW(h: H, i: i32, v: isize) -> isize;
    pub fn SetForegroundWindow(h: H) -> i32;
    pub fn GetForegroundWindow() -> H;
    pub fn BringWindowToTop(h: H) -> i32;
    pub fn AttachThreadInput(a: u32, b: u32, attach: i32) -> i32;
    pub fn GetWindowThreadProcessId(h: H, pid: *mut u32) -> u32;
    pub fn EnumWindows(cb: unsafe extern "system" fn(H, isize) -> i32, l: isize) -> i32;
    pub fn FlashWindowEx(i: *const FlashInfo) -> i32;
    pub fn RegisterWindowMessageW(s: *const u16) -> u32;
    pub fn RegisterClassW(c: *const WndClass) -> u16;
    pub fn CreateWindowExW(ex: u32, c: *const u16, t: *const u16, st: u32, x: i32, y: i32, w: i32, h: i32, p: H, m: H, i: H, l: *const u8) -> H;
    pub fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize;
    pub fn GetMessageW(m: *mut Msg, h: H, a: u32, b: u32) -> i32;
    pub fn TranslateMessage(m: *const Msg) -> i32;
    pub fn DispatchMessageW(m: *const Msg) -> isize;
    pub fn SetTimer(h: H, id: usize, ms: u32, f: usize) -> usize;
    pub fn SetWinEventHook(a: u32, b: u32, m: H, cb: unsafe extern "system" fn(H, u32, H, i32, i32, u32, u32), p: u32, t: u32, f: u32) -> H;
    pub fn GetDpiForWindow(h: H) -> u32;
    pub fn GetSystemMetrics(i: i32) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    pub fn SHQueryUserNotificationState(state: *mut i32) -> i32;
    pub fn SHAppBarMessage(msg: u32, d: *mut AppBarData) -> usize;
}
#[link(name = "advapi32")]
extern "system" {
    pub fn RegGetValueW(key: isize, sub: *const u16, val: *const u16, flags: u32, ty: *mut u32, data: *mut u8, len: *mut u32) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> H;
    pub fn GetExitCodeProcess(h: H, code: *mut u32) -> i32;
    pub fn CloseHandle(h: H) -> i32;
    pub fn GetCurrentThreadId() -> u32;
}

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
pub fn taskbar() -> H { unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), std::ptr::null()) } }
pub fn rect(h: H) -> Rect { let mut r = Rect::default(); unsafe { GetWindowRect(h, &mut r); } r }
pub fn pid_alive(pid: u32) -> bool {
    unsafe {
        let h = OpenProcess(0x1000, 0, pid);
        if h == 0 { return false; }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code) != 0 && code == 259; // STILL_ACTIVE
        CloseHandle(h);
        ok
    }
}

#[link(name = "kernel32")]
extern "system" {
    pub fn CreateMutexW(attr: *const u8, owner: i32, name: *const u16) -> H;
    pub fn GetLastError() -> u32;
    pub fn AttachConsole(pid: u32) -> i32;
}
#[link(name = "advapi32")]
extern "system" {
    pub fn RegCreateKeyExW(key: isize, sub: *const u16, res: u32, class: *const u16, opts: u32, sam: u32, sec: *const u8, out: *mut isize, disp: *mut u32) -> i32;
    pub fn RegSetValueExW(key: isize, name: *const u16, res: u32, ty: u32, data: *const u8, len: u32) -> i32;
    pub fn RegDeleteValueW(key: isize, name: *const u16) -> i32;
    pub fn RegCloseKey(key: isize) -> i32;
}

pub const HKCU: isize = 0x8000_0001u32 as i32 as isize;

/// False when another instance already owns the mutex. The handle is leaked on purpose (lives as long as the process).
/// CLAUDE_TASKBAR_DIR (the test override) gets its own mutex so test instances can run beside a real one.
pub fn single_instance() -> bool {
    let suffix = std::env::var("CLAUDE_TASKBAR_DIR").map(|d| format!("-{:x}", d.bytes().fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32))).unwrap_or_default();
    let name = wide(&format!(r"Local\claude-taskbar{suffix}"));
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        h != 0 && GetLastError() != 183 // ERROR_ALREADY_EXISTS
    }
}
