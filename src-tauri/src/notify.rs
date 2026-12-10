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
        NotifyKind::Permission | NotifyKind::NeedsInput => Chime::Permission,
        NotifyKind::Done => {
            if n.subagent || n.turn_ms < MIN_DONE_TURN_MS { return none; }
            Chime::Done
        }
    };
    Plan { toast: true, chime: n.sounds.then_some(chime) }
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

#[cfg(windows)]
fn toast(title: &str, body: &str) {
    // shortcut: shown under the PowerShell app identity until the app registers its own AppUserModelID
    let _ = tauri_winrt_notification::Toast::new(tauri_winrt_notification::Toast::POWERSHELL_APP_ID)
        .title(title).text1(body).show();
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
            subagent: false, sounds: true, hwnd: Some(100) }
    }
    #[test] fn permission_and_question_toast_and_chime() {
        for k in [NotifyKind::Permission, NotifyKind::NeedsInput] {
            assert_eq!(plan(&n(k), 5), Plan { toast: true, chime: Some(Chime::Permission) });
        }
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
    #[test] fn embedded_chimes_are_wav_files() {
        assert!(PERMISSION_WAV.starts_with(b"RIFF") && DONE_WAV.starts_with(b"RIFF"));
    }
}
