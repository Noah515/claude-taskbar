//! Server + core + reducer end to end with a fake sink, driven by the demo fixture.
use claude_taskbar::{core, model::*, server};
use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

static LOCK: Mutex<()> = Mutex::new(());
const TOKEN: &str = "9f2c1a7e5b3d48f0a6c2e19b7d405e83";

fn http(port: u16, req: &str, body: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    write!(s, "{req} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out
}

fn start() -> (u16, mpsc::Receiver<Snapshot>, core::CoreHandle) {
    let dir = std::env::temp_dir().join(format!("ct-pipeline-{}", std::process::id()));
    std::env::set_var("CLAUDE_TASKBAR_DIR", &dir);
    let (stx, srx) = mpsc::channel();
    let stx = Mutex::new(stx);
    let h = core::spawn(Box::new(move |s| { let _ = stx.lock().unwrap().send(s); }), Box::new(|_| {}),
        Arc::new(Mutex::new(SnapshotEnv::default())));
    let port = { let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); l.local_addr().unwrap().port() };
    server::spawn(port, TOKEN.into(), h.tx.clone()).unwrap();
    (port, srx, h)
}

#[test]
fn basic_fixture_drives_the_expected_state_sequence() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (port, rx, _h) = start();
    let ep: Value = serde_json::from_slice(&std::fs::read(claude_taskbar::config::dir().join("endpoint.json")).unwrap()).unwrap();
    assert_eq!((ep["port"].as_u64(), ep["token"].as_str()), (Some(port as u64), Some(TOKEN)));

    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../demo/fixtures/basic.jsonl");
    let mut seen: Vec<String> = vec![];
    let first = rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(first.sessions.is_empty(), "initial empty snapshot");
    for line in std::fs::read_to_string(fixture).unwrap().lines().filter(|l| !l.trim().is_empty()) {
        let step: Value = serde_json::from_str(line).unwrap();
        let r = http(port, &format!("POST /h/{TOKEN}"), &step["event"].to_string());
        assert!(r.starts_with("HTTP/1.1 200"), "{r}");
        assert!(r.contains("Content-Length: 0"), "empty body = no decision");
        let snap = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let name = |snap: &Snapshot| match snap.sessions.first() {
            Some(s) => serde_json::to_value(s.state).unwrap().as_str().unwrap().to_owned(),
            None => "gone".into(),
        };
        seen.push(name(&snap));
        if step["event"]["hook_event_name"] == "PermissionRequest" {
            // amber only appears once the 2.5 s grace period ends: the core wakes itself, no further input
            let late = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            seen.push(name(&late));
        }
    }
    assert_eq!(seen, ["asleep", "thinking", "thinking", "needs-permission", "thinking", "done", "gone"]);
}

#[test]
fn server_rejects_bad_requests() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (port, _rx, _h) = start();
    let ok = r#"{"hook_event_name":"Stop","session_id":"a"}"#;
    assert!(http(port, "POST /h/wrongtoken", ok).starts_with("HTTP/1.1 403"));
    assert!(http(port, &format!("POST /h/{TOKEN}"), "not json").starts_with("HTTP/1.1 400"));
    assert!(http(port, &format!("POST /h/{TOKEN}"), r#"{"hook_event_name":"Stop"}"#).starts_with("HTTP/1.1 400"));
    assert!(http(port, &format!("POST /h/{TOKEN}"), r#"{"hook_event_name":"Nope","session_id":"a"}"#).starts_with("HTTP/1.1 200"));
    assert!(http(port, &format!("POST /h/{TOKEN}"), r#"{"hook_event_name":"Stop","session_id":"a"}"#).starts_with("HTTP/1.1 200"));
    std::thread::sleep(Duration::from_millis(300));
    let snaps: Vec<Snapshot> = _rx.try_iter().collect();
    assert!(snaps.iter().all(|s| s.sessions.is_empty()), "unknown or closing events create no sprite");
    let hdr = |tok: &str| format!("POST /h HTTP/1.1\r\nX-Taskbar-Token: {tok}\r\nHost: x\r\nContent-Length: {}\r\n\r\n{ok}", ok.len());
    let raw = |msg: String| { let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap(); s.write_all(msg.as_bytes()).unwrap(); let mut o = String::new(); s.read_to_string(&mut o).unwrap(); o };
    assert!(raw(hdr(TOKEN)).starts_with("HTTP/1.1 200"), "token in header");
    assert!(raw(hdr("nope")).starts_with("HTTP/1.1 403"));
    assert!(raw(format!("POST /h HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{ok}", ok.len())).starts_with("HTTP/1.1 403"), "no token at all");
    assert!(http(port, "GET /health", "").contains("{\"ok\":true"));
    assert!(http(port, "GET /elsewhere", "").starts_with("HTTP/1.1 404"));
}

#[test]
fn snapshot_json_matches_the_shared_fixture() {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/snapshot.example.json")).unwrap();
    let snap: Snapshot = serde_json::from_str(&text).expect("fixture decodes into model::Snapshot");
    let again: Snapshot = serde_json::from_value(serde_json::to_value(&snap).unwrap()).unwrap();
    assert_eq!(snap, again);
    // camelCase keys on the wire
    let v = serde_json::to_value(&snap).unwrap();
    assert!(v["sessions"][0]["ownState"].is_string() && v["budgetPx"].is_number() && v["usage"]["fiveHour"]["resetsAtMs"].is_number());
    assert_eq!(v["sessions"][0]["subagents"][0]["type"], "Explore");
}

#[test]
fn hook_exe_reads_piped_stdin_forwards_and_prints_nothing() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_port, rx, _h) = start();
    rx.recv_timeout(Duration::from_secs(2)).unwrap(); // initial snapshot
    let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_claude-taskbar")).arg("--hook")
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped())
        .spawn().unwrap();
    c.stdin.take().unwrap().write_all(br#"{"hook_event_name":"SessionStart","session_id":"cli-1","cwd":"C:/w/proj"}"#).unwrap();
    let out = c.wait_with_output().unwrap();
    assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty());
    let snap = rx.recv_timeout(Duration::from_secs(2)).expect("event reached the core");
    assert_eq!((snap.sessions[0].id.as_str(), snap.sessions[0].project.as_str()), ("cli-1", "proj"));
}

#[test]
fn hook_exe_with_nothing_listening_exits_zero_silently() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("ct-nolisten-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for garbage in [&b"{}"[..], b"", b"not json"] {
        let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_claude-taskbar")).arg("--hook")
            .env("CLAUDE_TASKBAR_DIR", &dir)
            .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped())
            .spawn().unwrap();
        c.stdin.take().unwrap().write_all(garbage).unwrap();
        let out = c.wait_with_output().unwrap();
        assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty());
    }
}
