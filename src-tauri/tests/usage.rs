//! Usage poller against a local fake endpoint and a fake credentials file (no real token, no real network).
use claude_taskbar::model::*;
use claude_taskbar::usage::poll;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc;

const BODY: &str = r#"{"five_hour":{"utilization":61.2,"resets_at":"2026-12-09T20:00:00+00:00"},"seven_day":{"utilization":23,"resets_at":"2026-12-12T00:00:00Z"}}"#;

/// Serves one canned response, reports the raw request text.
fn fake_server(status: &str, extra_header: &str, body: &str) -> (String, mpsc::Receiver<String>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}/api/oauth/usage", l.local_addr().unwrap().port());
    let (tx, rx) = mpsc::channel();
    let resp = format!("HTTP/1.1 {status}\r\n{extra_header}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut buf = [0u8; 4096];
        let n = s.read(&mut buf).unwrap();
        let _ = tx.send(String::from_utf8_lossy(&buf[..n]).into_owned());
        let _ = s.write_all(resp.as_bytes());
    });
    (url, rx)
}

fn creds(expires_at: u64) -> PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let d = std::env::temp_dir().join(format!("ct-usage-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join("creds.json");
    std::fs::write(&p, format!(r#"{{"claudeAiOauth":{{"accessToken":"fake-token-for-tests","expiresAt":{expires_at},"refreshToken":"never-read"}},"other":{{"secret":"x"}}}}"#)).unwrap();
    p
}

const NOW: u64 = 1_796_800_000_000;

#[test]
fn success_sends_the_expected_request_and_fills_the_view() {
    let (url, req) = fake_server("200 OK", "", BODY);
    let mut failures = 3;
    let (v, delay) = poll(&url, &creds(NOW + 3_600_000), &UsageView::default(), NOW, &mut failures, true);
    let req = req.recv().unwrap().to_ascii_lowercase();
    assert!(req.contains("authorization: bearer fake-token-for-tests") && req.contains("anthropic-beta: oauth-2025-04-20"));
    assert!(!req.contains("never-read") && !req.contains("secret"), "only the access token is used");
    assert_eq!((v.status, v.reason, failures, delay), (UsageStatus::Ok, None, 0, 240_000));
    assert_eq!((v.five_hour.unwrap().pct, v.seven_day.unwrap().pct), (61, 23));
    assert_eq!(v.fetched_at_ms, Some(NOW));
}

#[test]
fn failures_map_to_reasons_and_keep_the_last_good_value() {
    let good = {
        let (url, _rx) = fake_server("200 OK", "", BODY);
        poll(&url, &creds(NOW + 3_600_000), &UsageView::default(), NOW, &mut 0, true).0
    };
    for (status, extra, want) in [("401 Unauthorized", "", UsageReason::Expired), ("429 Too Many Requests", "Retry-After: 600\r\n", UsageReason::RateLimited),
                                  ("500 Oops", "", UsageReason::BadResponse), ("200 OK", "", UsageReason::BadResponse)] {
        let (url, _rx) = fake_server(status, extra, if status == "200 OK" { "{\"nope\":1}" } else { "" });
        let mut failures = 0;
        let (v, delay) = poll(&url, &creds(NOW + 3_600_000), &good, NOW + 1000, &mut failures, true);
        assert_eq!((v.status, v.reason, failures), (UsageStatus::Stale, Some(want), 1), "{status}");
        assert_eq!(v.five_hour, good.five_hour);
        assert_eq!(v.next_poll_at_ms, Some(NOW + 1000 + delay));
        if want == UsageReason::RateLimited { assert_eq!(delay, 600_000, "Retry-After honoured"); }
    }
}

#[test]
fn expired_missing_and_unreachable_never_panic_and_say_unavailable() {
    let mut f = 0;
    let (v, _) = poll("http://127.0.0.1:1/x", &creds(NOW), &UsageView::default(), NOW, &mut f, false);
    assert_eq!((v.status, v.reason), (UsageStatus::Unavailable, Some(UsageReason::Expired)), "expired token: no request made");
    let (v, _) = poll("http://127.0.0.1:1/x", &PathBuf::from("does-not-exist.json"), &UsageView::default(), NOW, &mut f, false);
    assert_eq!(v.reason, Some(UsageReason::NoToken));
    let (v, d) = poll("http://127.0.0.1:1/x", &creds(NOW + 3_600_000), &UsageView::default(), NOW, &mut f, false);
    assert_eq!((v.status, v.reason), (UsageStatus::Unavailable, Some(UsageReason::Network)));
    assert_eq!((f, d), (3, 480_000), "consecutive failures back off");
}

/// Real endpoint with the real credentials. Prints percentages only. Run: cargo test --test usage live -- --ignored --nocapture
#[test]
#[ignore]
fn live_usage_check() {
    let mut f = 0;
    let now = claude_taskbar::core::now_ms();
    let (v, _) = poll(claude_taskbar::usage::USAGE_URL, &claude_taskbar::usage::credentials_path(), &UsageView::default(), now, &mut f, true);
    println!("status={:?} reason={:?} 5h={:?}% 7d={:?}%", v.status, v.reason, v.five_hour.map(|w| w.pct), v.seven_day.map(|w| w.pct));
    println!("5h resets in {:?} min", v.five_hour.and_then(|w| w.resets_at_ms).map(|r| r.saturating_sub(now) / 60_000));
    assert_eq!(v.status, UsageStatus::Ok);
}
