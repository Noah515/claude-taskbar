//! `--hook` mode (SessionStart command hook): read the payload from stdin, add process-ancestry and
//! window info, forward to the running app. Never prints, never fails, never blocks for long.
use crate::{config, facts};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

fn read_stdin() -> Option<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = std::io::stdin().lock().take(1 << 20).read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    rx.recv_timeout(Duration::from_millis(300)).ok()
}

#[derive(Clone)]
pub struct Proc { pub pid: u32, pub ppid: u32, pub name: String }

#[cfg(windows)]
mod sys {
    use super::Proc;
    #[repr(C)]
    struct ProcessEntry {
        size: u32, usage: u32, pid: u32, heap: usize, module: u32, threads: u32, ppid: u32,
        pri: i32, flags: u32, exe: [u16; 260],
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
        fn Process32FirstW(h: isize, e: *mut ProcessEntry) -> i32;
        fn Process32NextW(h: isize, e: *mut ProcessEntry) -> i32;
        fn CloseHandle(h: isize) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(cb: unsafe extern "system" fn(isize, isize) -> i32, l: isize) -> i32;
        fn IsWindowVisible(h: isize) -> i32;
        fn GetWindow(h: isize, cmd: u32) -> isize;
        fn GetWindowLongPtrW(h: isize, i: i32) -> isize;
        fn GetWindowTextLengthW(h: isize) -> i32;
        fn GetWindowThreadProcessId(h: isize, pid: *mut u32) -> u32;
    }

    pub fn processes() -> Vec<Proc> {
        let mut out = vec![];
        unsafe {
            let h = CreateToolhelp32Snapshot(2, 0); // TH32CS_SNAPPROCESS
            if h == -1 { return out; }
            let mut e: ProcessEntry = std::mem::zeroed();
            e.size = std::mem::size_of::<ProcessEntry>() as u32;
            let mut ok = Process32FirstW(h, &mut e);
            while ok != 0 {
                let n = e.exe.iter().position(|&c| c == 0).unwrap_or(260);
                out.push(Proc { pid: e.pid, ppid: e.ppid, name: String::from_utf16_lossy(&e.exe[..n]) });
                ok = Process32NextW(h, &mut e);
            }
            CloseHandle(h);
        }
        out
    }

    unsafe extern "system" fn collect(h: isize, l: isize) -> i32 {
        let v = &mut *(l as *mut Vec<(isize, u32)>);
        let tool = GetWindowLongPtrW(h, -20) & 0x80 != 0; // GWL_EXSTYLE & WS_EX_TOOLWINDOW
        if IsWindowVisible(h) != 0 && GetWindow(h, 4) == 0 && !tool && GetWindowTextLengthW(h) > 0 {
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            v.push((h, pid));
        }
        1
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(pid: u32) -> i32;
        fn FreeConsole() -> i32;
        fn GetConsoleWindow() -> isize;
    }
    #[link(name = "user32")]
    extern "system" { fn GetAncestor(h: isize, flags: u32) -> isize; }

    /// The visible window hosting our parent's console. Windows Terminal runs every window in one
    /// process, so the pid alone can't tell its windows apart; its ConPTY pseudo-window is owned by the real one.
    pub fn console_owner() -> Option<(isize, u32)> {
        unsafe {
            let attached = AttachConsole(u32::MAX) != 0; // ATTACH_PARENT_PROCESS
            let c = GetConsoleWindow();
            if attached { FreeConsole(); }
            if c == 0 { return None; }
            let h = GetAncestor(c, 3); // GA_ROOTOWNER
            if h == 0 || IsWindowVisible(h) == 0 { return None; }
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            Some((h, pid))
        }
    }

    /// Visible, unowned, titled top-level windows as (hwnd, pid).
    pub fn windows() -> Vec<(isize, u32)> {
        let mut v: Vec<(isize, u32)> = vec![];
        unsafe { EnumWindows(collect, &mut v as *mut _ as isize); }
        v
    }
}
#[cfg(not(windows))]
mod sys {
    pub fn processes() -> Vec<super::Proc> { vec![] }
    pub fn windows() -> Vec<(isize, u32)> { vec![] }
    pub fn console_owner() -> Option<(isize, u32)> { None }
}

/// Ancestors of `start` (nearest first), max 12 hops, stopping at the shell/login processes.
pub fn ancestry(procs: &[Proc], start: u32) -> Vec<Proc> {
    let mut chain = vec![];
    let mut pid = start;
    for _ in 0..12 {
        let Some(p) = procs.iter().find(|p| p.pid == pid) else { break };
        let n = p.name.to_ascii_lowercase();
        if n == "explorer.exe" || n == "winlogon.exe" || p.pid == 0 { break; }
        chain.push(p.clone());
        pid = p.ppid;
    }
    chain
}

/// (claude_pid, window_pid, hwnd) for the chain; claude = first claude.exe/node.exe else the direct parent.
pub fn pick(chain: &[Proc], windows: &[(isize, u32)]) -> (Option<u32>, Option<u32>, Option<isize>) {
    let claude = chain.iter().find(|p| matches!(p.name.to_ascii_lowercase().as_str(), "claude.exe" | "node.exe"))
        .or(chain.first()).map(|p| p.pid);
    let win = chain.iter().find_map(|p| windows.iter().find(|w| w.1 == p.pid).map(|w| (p.pid, w.0)));
    (claude, win.map(|w| w.0), win.map(|w| w.1))
}

fn send(addr: SocketAddr, token: &str, body: &[u8]) -> std::io::Result<()> {
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(50))?;
    s.set_write_timeout(Some(Duration::from_millis(100)))?;
    s.set_read_timeout(Some(Duration::from_millis(100)))?;
    let head = format!("POST /h HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Taskbar-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    s.write_all(head.as_bytes())?;
    s.write_all(body)?;
    let mut ack = [0u8; 12];
    let _ = s.read(&mut ack); // wait for the reply so the app has the event before we exit
    Ok(())
}

fn dbg(m: &str) { if std::env::var_os("CLAUDE_TASKBAR_DEBUG").is_some() { eprintln!("hook: {m}"); } }

fn forward() -> Option<()> {
    let raw = read_stdin()?;
    dbg("stdin read");
    let mut payload: Value = serde_json::from_slice(&raw).ok().filter(Value::is_object)?;
    let ep: Value = serde_json::from_slice(&std::fs::read(config::dir().join("endpoint.json")).ok()?).ok()?;
    let (port, token, app_pid) = (ep["port"].as_u64()? as u16, ep["token"].as_str()?, ep["pid"].as_u64()? as u32);
    dbg("endpoint ok");
    if facts::process_created_ms(app_pid).is_none() { dbg("app dead"); return None; } // app is dead: skip the connect
    let procs = sys::processes();
    let chain = ancestry(&procs, procs.iter().find(|p| p.pid == std::process::id())?.ppid);
    dbg("chain built");
    let (claude_pid, mut window_pid, mut hwnd) = pick(&chain, &sys::windows());
    // prefer the console's owner window, but only when it belongs to a process in our chain (the terminal)
    if let Some((h, pid)) = sys::console_owner().filter(|w| chain.iter().any(|p| p.pid == w.1)) { window_pid = Some(pid); hwnd = Some(h); }
    payload["widget"] = json!({
        "claude_pid": claude_pid, "claude_created_ms": claude_pid.and_then(facts::process_created_ms),
        "window_pid": window_pid, "hwnd": hwnd,
    });
    send(SocketAddr::from(([127, 0, 0, 1], port)), token, payload.to_string().as_bytes()).ok()
}

pub fn run() {
    let ok = forward().is_some();
    if !ok && std::env::var_os("CLAUDE_TASKBAR_DEBUG").is_some() { eprintln!("claude-taskbar --hook: not forwarded"); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(pid: u32, ppid: u32, name: &str) -> Proc { Proc { pid, ppid, name: name.into() } }

    #[test] fn ancestry_stops_at_explorer_and_caps_hops() {
        let procs = [p(1, 0, "System"), p(2, 1, "explorer.exe"), p(3, 2, "WindowsTerminal.exe"), p(4, 3, "pwsh.exe"), p(5, 4, "claude.exe"), p(6, 5, "hook.exe")];
        let names: Vec<_> = ancestry(&procs, 5).iter().map(|x| x.pid).collect();
        assert_eq!(names, [5, 4, 3]);
        let cyc = [p(1, 2, "a.exe"), p(2, 1, "b.exe")];
        assert_eq!(ancestry(&cyc, 1).len(), 12);
    }
    #[test] fn pick_prefers_claude_and_nearest_window() {
        let chain = [p(5, 4, "claude.exe"), p(4, 3, "pwsh.exe"), p(3, 2, "WindowsTerminal.exe")];
        let wins = [(900, 3), (901, 77)];
        assert_eq!(pick(&chain, &wins), (Some(5), Some(3), Some(900)));
        let chain = [p(9, 8, "cmd.exe")];
        assert_eq!(pick(&chain, &[]), (Some(9), None, None), "falls back to direct parent, no window");
    }
}
