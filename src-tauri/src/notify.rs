//! Toast + chime for permission prompts, questions and finished turns.
use crate::model::{Notify, NotifyKind};

static PERMISSION_WAV: &[u8] = include_bytes!("../assets/permission.wav");
static DONE_WAV: &[u8] = include_bytes!("../assets/done.wav");

const MIN_DONE_TURN_MS: u64 = 10_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chime { Permission, Done }

#[derive(PartialEq, Eq, Debug)]
pub struct Plan { pub toast: bool, pub chime: Option<Chime> }

/// What to do for `n` when `foreground` is the window the user is looking at. Pure.
pub fn plan(n: &Notify, foreground: i64) -> Plan {
    let none = Plan { toast: false, chime: None };
    // the user is already looking at that session
    if foreground != 0 && n.hwnd == Some(foreground) { return none; }
    let chime = match n.kind {
        NotifyKind::Permission | NotifyKind::NeedsInput | NotifyKind::UsageWarn => Chime::Permission,
        NotifyKind::UsageReset => Chime::Done,
        NotifyKind::Done => {
            if n.subagent || n.turn_ms < MIN_DONE_TURN_MS { return none; }
            Chime::Done
        }
    };
    Plan { toast: n.toast, chime: n.sounds.then_some(chime) }
}

#[cfg(windows)]
fn foreground() -> i64 { unsafe { crate::win32::GetForegroundWindow() as i64 } }
#[cfg(not(windows))]
fn foreground() -> i64 { 0 }

#[cfg(windows)]
fn chime(c: Chime) {
    #[link(name = "winmm")]
    extern "system" { fn PlaySoundW(sound: *const u8, module: isize, flags: u32) -> i32; }
    let wav = match c { Chime::Permission => PERMISSION_WAV, Chime::Done => DONE_WAV };
    // SND_ASYNC | SND_NODEFAULT | SND_MEMORY; the buffer is 'static so async playback stays valid
    unsafe { PlaySoundW(wav.as_ptr(), 0, 0x1 | 0x2 | 0x4); }
}
#[cfg(not(windows))]
fn chime(_: Chime) { let _ = (PERMISSION_WAV, DONE_WAV); }

pub const APP_ID: &str = "ClaudeTaskbar.Widget";

/// Registers the AppUserModelID (HKCU\\Software\\Classes\\AppUserModelId\\<id>\\DisplayName) so toasts are
/// labelled "Claude Taskbar" instead of "Windows PowerShell". Idempotent, per-user, no admin needed.
#[cfg(windows)]
pub fn register_app_id() -> bool {
    #[link(name = "advapi32")]
    extern "system" {
        fn RegCreateKeyExW(key: isize, sub: *const u16, reserved: u32, class: *const u16, options: u32, sam: u32,
            sec: *const u8, out: *mut isize, disp: *mut u32) -> i32;
        fn RegSetValueExW(key: isize, name: *const u16, reserved: u32, ty: u32, data: *const u8, len: u32) -> i32;
        fn RegCloseKey(key: isize) -> i32;
    }
    let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain([0]).collect() };
    let (sub_key, name, value) = (w(&format!("Software\\Classes\\AppUserModelId\\{APP_ID}")), w("DisplayName"), w("Claude Taskbar"));
    unsafe {
        let mut key = 0isize;
        // HKEY_CURRENT_USER, KEY_WRITE
        if RegCreateKeyExW(0x8000_0001u32 as i32 as isize, sub_key.as_ptr(), 0, std::ptr::null(), 0, 0x20006, std::ptr::null(), &mut key, std::ptr::null_mut()) != 0 { return false; }
        let ok = RegSetValueExW(key, name.as_ptr(), 0, 1, value.as_ptr() as *const u8, (value.len() * 2) as u32) == 0;
        RegCloseKey(key);
        ok
    }
}
#[cfg(not(windows))]
pub fn register_app_id() -> bool { false }

#[cfg(windows)]
fn toast(title: &str, body: &str) {
    // registered once, on the first toast; if that fails, toasts keep the PowerShell identity
    static ID: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    let id = *ID.get_or_init(|| if register_app_id() { APP_ID } else { tauri_winrt_notification::Toast::POWERSHELL_APP_ID });
    let _ = tauri_winrt_notification::Toast::new(id).title(title).text1(body).show();
}
#[cfg(not(windows))]
fn toast(_: &str, _: &str) {}

/// Called from the core's notification thread, never from the state thread.
pub fn handle(n: Notify) {
    let p = plan(&n, foreground());
    if p.toast { toast(&n.title, &n.body); }
    if let Some(c) = p.chime { chime(c); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn n(kind: NotifyKind) -> Notify {
        Notify { kind, session_id: "s".into(), title: "t".into(), body: "b".into(), turn_ms: 30_000,
            subagent: false, toast: true, sounds: true, hwnd: Some(100) }
    }
    #[test] fn permission_and_question_toast_and_chime() {
        for k in [NotifyKind::Permission, NotifyKind::NeedsInput] {
            assert_eq!(plan(&n(k), 5), Plan { toast: true, chime: Some(Chime::Permission) });
        }
    }
    #[test] fn usage_notices_always_show_and_follow_the_sounds_setting() {
        let mut u = n(NotifyKind::UsageWarn);
        u.hwnd = None;
        u.turn_ms = 0;
        assert_eq!(plan(&u, 100), Plan { toast: true, chime: Some(Chime::Permission) });
        u.kind = NotifyKind::UsageReset;
        assert_eq!(plan(&u, 100), Plan { toast: true, chime: Some(Chime::Done) });
        u.sounds = false;
        assert_eq!(plan(&u, 100), Plan { toast: true, chime: None });
    }
    #[test] fn done_needs_a_turn_of_ten_seconds() {
        let mut d = n(NotifyKind::Done);
        assert_eq!(plan(&d, 5), Plan { toast: true, chime: Some(Chime::Done) });
        d.turn_ms = 9_999;
        assert_eq!(plan(&d, 5), Plan { toast: false, chime: None });
        d.turn_ms = 10_000;
        assert!(plan(&d, 5).toast);
        d.subagent = true;
        assert!(!plan(&d, 5).toast);
    }
    #[test] fn suppressed_when_the_sessions_window_is_in_front() {
        for k in [NotifyKind::Permission, NotifyKind::NeedsInput, NotifyKind::Done] {
            assert_eq!(plan(&n(k), 100), Plan { toast: false, chime: None }, "{k:?}");
        }
        let mut other = n(NotifyKind::Permission);
        other.hwnd = None; // adopted session, unknown window: never suppressed
        assert!(plan(&other, 100).toast);
        assert!(plan(&n(NotifyKind::Permission), 0).toast, "no foreground window known");
    }
    #[test] fn sounds_setting_silences_the_chime_but_not_the_toast() {
        let mut p = n(NotifyKind::Permission);
        p.sounds = false;
        assert_eq!(plan(&p, 5), Plan { toast: true, chime: None });
    }
    #[test] fn toast_flag_is_independent_of_the_chime() {
        let mut p = n(NotifyKind::Permission);
        p.toast = false;
        assert_eq!(plan(&p, 5), Plan { toast: false, chime: Some(Chime::Permission) });
    }
    #[cfg(windows)]
    #[test] fn app_id_registers_in_hkcu() {
        assert!(register_app_id());
        assert!(register_app_id(), "idempotent");
    }
    #[test] fn embedded_chimes_are_wav_files() {
        assert!(PERMISSION_WAV.starts_with(b"RIFF") && DONE_WAV.starts_with(b"RIFF"));
    }
}
