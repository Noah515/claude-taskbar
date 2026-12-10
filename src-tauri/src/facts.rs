//! I/O for the 5 s tick: process liveness (with creation-time PID-reuse guard) and transcript mtime.
use crate::model::{Facts, SessionFacts, State};
use std::time::UNIX_EPOCH;

#[repr(C)]
#[derive(Default)]
struct FileTime { lo: u32, hi: u32 }

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
    fn CloseHandle(h: isize) -> i32;
    fn GetProcessTimes(h: isize, create: *mut FileTime, exit: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn GetExitCodeProcess(h: isize, code: *mut u32) -> i32;
}

/// Creation time of `pid` as Unix ms, None if the process is gone or inaccessible.
#[cfg(windows)]
pub fn process_created_ms(pid: u32) -> Option<u64> {
    unsafe {
        let h = OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
        if h == 0 { return None; }
        let (mut c, mut e, mut k, mut u) = (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
        let mut code = 0u32;
        let ok = GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) != 0
            && GetExitCodeProcess(h, &mut code) != 0 && code == 259; // STILL_ACTIVE
        CloseHandle(h);
        if !ok { return None; }
        let ticks = (c.hi as u64) << 32 | c.lo as u64; // 100 ns since 1601
        Some(ticks.saturating_sub(116_444_736_000_000_000) / 10_000)
    }
}
#[cfg(not(windows))]
pub fn process_created_ms(_pid: u32) -> Option<u64> { None }

pub fn gather(state: &State) -> Facts {
    let mut f = Facts::default();
    for s in &state.sessions {
        let pid_alive = s.pid.map(|pid| match (process_created_ms(pid), s.created_ms) {
            (None, _) => false,
            // creation times differ => the PID was reused by another process
            (Some(now), Some(then)) => now.abs_diff(then) < 2_000,
            (Some(_), None) => true,
        });
        let transcript_mtime_ms = s.transcript_path.as_ref()
            .and_then(|p| std::fs::metadata(p).ok()?.modified().ok())
            .and_then(|m| m.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64);
        f.sessions.insert(s.id.clone(), SessionFacts { pid_alive, transcript_mtime_ms });
    }
    f
}
