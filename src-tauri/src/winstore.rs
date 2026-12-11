//! Remembers which terminal window belongs to which session across widget restarts
//! (%APPDATA%\claude-taskbar\windows.json), so clicking a Pip still focuses after an update.
use crate::model::{SavedWindow, State};
use std::path::PathBuf;

fn path() -> PathBuf { crate::config::dir().join("windows.json") }

/// True while the saved process still exists and is the same one (creation time guards against pid reuse).
pub fn still_valid(w: &SavedWindow) -> bool {
    crate::facts::process_created_ms(w.claude_pid).is_some_and(|c| c.abs_diff(w.claude_created_ms) < 2_000)
}

/// Saved entries whose process is still alive (dead or reused pids are dropped).
pub fn load() -> Vec<SavedWindow> {
    let Ok(text) = std::fs::read_to_string(path()) else { return vec![] };
    let all: Vec<SavedWindow> = serde_json::from_str(&text).unwrap_or_default();
    all.into_iter().filter(still_valid).collect()
}

/// Live sessions' focus info plus saved entries nobody has claimed yet.
pub fn entries(st: &State) -> Vec<SavedWindow> {
    let mut v: Vec<SavedWindow> = st.sessions.iter().filter_map(|s| {
        let (pid, created, w) = (s.pid?, s.created_ms?, s.window?);
        Some(SavedWindow { session_id: s.id.clone(), claude_pid: pid, claude_created_ms: created, window_pid: w.pid, hwnd: w.hwnd })
    }).collect();
    v.extend(st.saved.iter().filter(|w| !v.iter().any(|x| x.session_id == w.session_id)).cloned().collect::<Vec<_>>());
    v
}

/// Atomic write (temp file + rename); failures are ignored, the next change retries.
pub fn save(entries: &[SavedWindow]) {
    let p = path();
    let Ok(text) = serde_json::to_string(entries) else { return };
    let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
    let tmp = p.with_extension("json.tmp");
    if std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, &p).is_err() { let _ = std::fs::remove_file(&tmp); }
}
