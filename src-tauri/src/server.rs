//! Loopback HTTP endpoint for Claude Code hooks: POST /h/<token>. One thread per connection, no async.
use crate::{config, model::{Hook, Input}};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::mpsc::Sender;
use std::time::Duration;

const MAX_BODY: usize = 1 << 20;

fn reply(s: &mut TcpStream, status: &str, body: &str) {
    let ctype = if body.is_empty() { "" } else { "Content-Type: application/json\r\n" };
    let _ = write!(s, "HTTP/1.1 {status}\r\n{ctype}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    let _ = s.shutdown(Shutdown::Write);
}

/// Reads one request; returns (method, path, X-Taskbar-Token header, body).
fn read_request(s: &mut TcpStream) -> Option<(String, String, Option<String>, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") { break p + 4; }
        if buf.len() > 16 * 1024 { return None; }
        let n = s.read(&mut chunk).ok()?;
        if n == 0 { return None; }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.lines();
    let mut first = lines.next()?.split_whitespace();
    let (method, path) = (first.next()?.to_owned(), first.next()?.to_owned());
    let headers: Vec<(&str, &str)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k, v.trim())).collect();
    let header = |name: &str| headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.to_string());
    let len = header("content-length").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let token = header("x-taskbar-token");
    if len > MAX_BODY { return None; }
    let mut body = buf[head_end..].to_vec();
    while body.len() < len {
        let n = s.read(&mut chunk).ok()?;
        if n == 0 { return None; }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(len);
    Some((method, path, token, body))
}

fn handle(mut s: TcpStream, token: &str, tx: &Sender<Input>) {
    let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
    let Some((method, path, header_token, body)) = read_request(&mut s) else { return reply(&mut s, "400 Bad Request", "") };
    match (method.as_str(), path.as_str()) {
        ("GET", "/health") => reply(&mut s, "200 OK", concat!("{\"ok\":true,\"version\":\"", env!("CARGO_PKG_VERSION"), "\"}")),
        // the token travels in the X-Taskbar-Token header (so it never shows in a hook error line);
        // `/h/<token>` is still accepted for older installs and the demo replay
        ("POST", p) if p == "/h" || p.starts_with("/h/") => {
            let supplied = header_token.as_deref().or_else(|| p.strip_prefix("/h/"));
            if supplied != Some(token) { return reply(&mut s, "403 Forbidden", ""); }
            let parsed = serde_json::from_slice(&body).ok().and_then(|v| Hook::parse(&v).ok());
            match parsed {
                None => reply(&mut s, "400 Bad Request", ""),
                Some(h) => {
                    if let Some(h) = h { let _ = tx.send(Input::Hook(h)); }
                    reply(&mut s, "200 OK", ""); // never a decision: the widget only observes
                }
            }
        }
        _ => reply(&mut s, "404 Not Found", ""),
    }
}

/// Binds 127.0.0.1:port, writes endpoint.json, serves in the background. Err = bind failed.
pub fn spawn(port: u16, token: String, tx: Sender<Input>) -> std::io::Result<()> {
    let l = TcpListener::bind(("127.0.0.1", port))?;
    let port = l.local_addr()?.port();
    let ep = serde_json::json!({ "port": port, "token": token, "pid": std::process::id(), "version": env!("CARGO_PKG_VERSION") });
    config::write_atomic(&config::dir().join("endpoint.json"), ep.to_string().as_bytes())?;
    std::thread::spawn(move || {
        for conn in l.incoming().flatten() {
            let (token, tx) = (token.clone(), tx.clone());
            std::thread::spawn(move || handle(conn, &token, &tx));
        }
    });
    Ok(())
}
