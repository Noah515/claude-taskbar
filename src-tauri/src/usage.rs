//! Plan-usage poller. The only outbound network call in the app.
//! The OAuth access token is read from ~/.claude/.credentials.json right before each request, held in a
//! local variable for that request, and never logged, stored, copied or refreshed.
use crate::model::*;
use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{atomic::{AtomicBool, Ordering}, mpsc::Sender, Arc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const ACTIVE_MS: u64 = 4 * 60_000;
const IDLE_MS: u64 = 15 * 60_000;
const BACKOFF_BASE_MS: u64 = 60_000;
const BACKOFF_MAX_MS: u64 = 30 * 60_000;

// ---- credentials: only these two fields are ever deserialised; no Debug so they cannot be printed by accident ----
#[derive(Deserialize, Default)]
struct Creds { #[serde(default, rename = "claudeAiOauth")] oauth: Option<Oauth> }
#[derive(Deserialize, Default)]
struct Oauth {
    #[serde(default, rename = "accessToken")] access_token: Option<String>,
    #[serde(default, rename = "expiresAt")] expires_at: Option<u64>,
}

pub fn credentials_path() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".claude").join(".credentials.json")
}

pub struct Fail { pub reason: UsageReason, pub retry_after_s: Option<u64> }
fn fail(reason: UsageReason) -> Fail { Fail { reason, retry_after_s: None } }

fn read_token(path: &Path, now_ms: u64) -> Result<String, Fail> {
    let bytes = std::fs::read(path).map_err(|_| fail(UsageReason::NoToken))?;
    let o = serde_json::from_slice::<Creds>(&bytes).ok().and_then(|c| c.oauth).ok_or(fail(UsageReason::NoToken))?;
    let token = o.access_token.filter(|t| !t.is_empty()).ok_or(fail(UsageReason::NoToken))?;
    if o.expires_at.is_some_and(|e| e <= now_ms + 30_000) { return Err(fail(UsageReason::Expired)); }
    Ok(token)
}

// ---- parsing (pure) ----
pub fn parse_rfc3339_ms(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    let num = |a: usize, n: usize| -> Option<i64> { s.get(a..a + n)?.parse().ok() };
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b't' | b' ') || b[13] != b':' || b[16] != b':' { return None; }
    let (y, mo, d, h, mi, se) = (num(0, 4)?, num(5, 2)?, num(8, 2)?, num(11, 2)?, num(14, 2)?, num(17, 2)?);
    let mut i = 19;
    let mut frac_ms = 0i64;
    if b.get(i) == Some(&b'.') {
        let digits: String = s[i + 1..].chars().take_while(char::is_ascii_digit).collect();
        frac_ms = format!("{digits:0<3}")[..3].parse().ok()?;
        i += 1 + digits.len();
    }
    let off = match s.get(i..)? {
        "Z" | "z" => 0,
        t if t.len() == 6 && (t.starts_with('+') || t.starts_with('-')) => {
            let m = t[1..3].parse::<i64>().ok()? * 60 + t[4..6].parse::<i64>().ok()?;
            if t.starts_with('+') { m } else { -m }
        }
        _ => return None,
    };
    let (yy, m2) = if mo <= 2 { (y - 1, mo + 9) } else { (y, mo - 3) };
    let era = yy.div_euclid(400);
    let yoe = yy.rem_euclid(400);
    let doy = (153 * m2 + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    let ms = ((days * 24 + h) * 60 + mi - off) * 60_000 + se * 1000 + frac_ms;
    u64::try_from(ms).ok()
}

fn window(v: &Value) -> Option<UsageWindow> {
    let o = v.as_object()?;
    let util = o.get("utilization").and_then(Value::as_f64);
    let precise = o.get("utilization_precise").and_then(Value::as_f64).or(util)?;
    let pct = util.unwrap_or(precise).round().clamp(0.0, 100.0) as u8;
    let resets_at_ms = o.get("resets_at").and_then(Value::as_str).and_then(parse_rfc3339_ms);
    Some(UsageWindow { pct, precise, resets_at_ms })
}

pub fn parse_usage(body: &str, _now_ms: u64) -> Result<(Option<UsageWindow>, Option<UsageWindow>), ParseError> {
    let v: Value = serde_json::from_str(body).map_err(|_| ParseError("not JSON"))?;
    let (five, seven) = (window(&v["five_hour"]), window(&v["seven_day"]));
    if five.is_none() && seven.is_none() { return Err(ParseError("no usage windows")); }
    Ok((five, seven))
}

// ---- view + schedule (pure) ----
pub fn delay_ms(active: bool, failures: u32, retry_after_s: Option<u64>) -> u64 {
    if failures == 0 { return if active { ACTIVE_MS } else { IDLE_MS }; }
    let backoff = (BACKOFF_BASE_MS << failures.min(10)).min(BACKOFF_MAX_MS);
    backoff.max(retry_after_s.unwrap_or(0).saturating_mul(1000))
}

/// Folds one poll result into the view the UI sees. Success => ok; failure keeps an older good value as `stale`.
pub fn next_view(prev: &UsageView, res: Result<(Option<UsageWindow>, Option<UsageWindow>), Fail>, now_ms: u64, delay: u64) -> UsageView {
    let next_poll_at_ms = Some(now_ms + delay);
    match res {
        Ok((five_hour, seven_day)) => UsageView { status: UsageStatus::Ok, reason: None, five_hour, seven_day,
            fetched_at_ms: Some(now_ms), next_poll_at_ms },
        Err(f) if prev.fetched_at_ms.is_some() => UsageView { status: UsageStatus::Stale, reason: Some(f.reason), next_poll_at_ms, ..prev.clone() },
        Err(f) => UsageView { status: UsageStatus::Unavailable, reason: Some(f.reason), five_hour: None, seven_day: None,
            fetched_at_ms: None, next_poll_at_ms },
    }
}

// ---- network ----
fn fetch(url: &str, token: &str) -> Result<String, Fail> {
    let mut b = ureq::AgentBuilder::new().timeout(Duration::from_secs(5));
    if url.starts_with("https:") {
        let tls = native_tls::TlsConnector::new().map_err(|_| fail(UsageReason::Network))?;
        b = b.tls_connector(Arc::new(tls));
    }
    let r = b.build().get(url)
        .set("Authorization", &format!("Bearer {token}"))
        .set("anthropic-beta", "oauth-2025-04-20")
        .set("Accept", "application/json")
        .set("User-Agent", concat!("claude-taskbar/", env!("CARGO_PKG_VERSION")))
        .call();
    match r {
        Ok(resp) => resp.into_string().map_err(|_| fail(UsageReason::Network)),
        Err(ureq::Error::Status(401 | 403, _)) => Err(fail(UsageReason::Expired)),
        Err(ureq::Error::Status(429, resp)) => Err(Fail { reason: UsageReason::RateLimited,
            retry_after_s: resp.header("retry-after").and_then(|v| v.trim().parse().ok()) }),
        Err(ureq::Error::Status(..)) => Err(fail(UsageReason::BadResponse)),
        Err(ureq::Error::Transport(_)) => Err(fail(UsageReason::Network)),
    }
}

/// One poll: returns the new view and the delay until the next one. `failures` is the consecutive-failure counter.
pub fn poll(url: &str, creds: &Path, prev: &UsageView, now_ms: u64, failures: &mut u32, active: bool) -> (UsageView, u64) {
    let res = read_token(creds, now_ms)
        .and_then(|token| fetch(url, &token))
        .and_then(|body| parse_usage(&body, now_ms).map_err(|_| fail(UsageReason::BadResponse)));
    let retry = res.as_ref().err().and_then(|f| f.retry_after_s);
    *failures = if res.is_ok() { 0 } else { failures.saturating_add(1) };
    let delay = delay_ms(active, *failures, retry);
    (next_view(prev, res, now_ms, delay), delay)
}

fn now_ms() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64 }

/// Polls on a background thread until `stop` is set. `activity` shortens the interval while sessions are busy.
pub fn spawn(tx: Sender<Input>, activity: Arc<AtomicBool>, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let (mut view, mut failures) = (UsageView::default(), 0u32);
        let mut last: Option<(Instant, u64)> = None; // (when, retry-after-aware delay for failures)
        // shortcut: no extra poll right after a Done notification; the regular cadence covers it
        while !stop.load(Ordering::Relaxed) {
            let active = activity.load(Ordering::Relaxed);
            let due = match last {
                None => true,
                Some((t, _)) if failures > 0 => t.elapsed() >= Duration::from_millis(last.unwrap().1),
                Some((t, _)) => t.elapsed() >= Duration::from_millis(delay_ms(active, 0, None)),
            };
            if due {
                let (v, delay) = poll(USAGE_URL, &credentials_path(), &view, now_ms(), &mut failures, active);
                view = v;
                last = Some((Instant::now(), delay));
                if tx.send(Input::UsageChanged(view.clone())).is_err() { break; }
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = r#"{"five_hour":{"utilization":42.3,"resets_at":"2026-12-09T20:00:00.123456+00:00"},
        "seven_day":{"utilization":18.6,"utilization_precise":18.62,"resets_at":"2026-12-12T05:30:00Z"},"extra":{"x":1}}"#;

    #[test] fn parses_both_windows_rounding_and_precise() {
        let (f, s) = parse_usage(BODY, 0).unwrap();
        let (f, s) = (f.unwrap(), s.unwrap());
        assert_eq!((f.pct, f.precise), (42, 42.3));
        assert_eq!((s.pct, s.precise), (19, 18.62));
        assert_eq!(f.resets_at_ms, Some(1_796_846_400_123));
        assert_eq!(s.resets_at_ms, Some(1_797_053_400_000));
    }
    #[test] fn missing_window_is_none_never_zero_and_both_missing_is_an_error() {
        let (f, s) = parse_usage(r#"{"five_hour":{"utilization":5},"seven_day":null}"#, 0).unwrap();
        assert!(f.is_some() && s.is_none());
        assert_eq!(f.unwrap().resets_at_ms, None);
        assert!(parse_usage(r#"{"five_hour":null,"seven_day":{}}"#, 0).is_err());
        assert!(parse_usage("nope", 0).is_err());
    }
    #[test] fn utilization_is_clamped() {
        let (f, _) = parse_usage(r#"{"five_hour":{"utilization":130.2}}"#, 0).unwrap();
        assert_eq!(f.unwrap().pct, 100);
        let (f, _) = parse_usage(r#"{"five_hour":{"utilization":-3}}"#, 0).unwrap();
        assert_eq!(f.unwrap().pct, 0);
    }
    #[test] fn rfc3339_forms() {
        assert_eq!(parse_rfc3339_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_rfc3339_ms("2000-03-01T00:00:00.5Z"), Some(951_868_800_500));
        assert_eq!(parse_rfc3339_ms("2026-12-09T12:00:00-05:00"), parse_rfc3339_ms("2026-12-09T17:00:00Z"));
        assert_eq!(parse_rfc3339_ms("garbage"), None);
        assert_eq!(parse_rfc3339_ms("2026-12-09T12:00:00"), None);
    }
    #[test] fn schedule_and_backoff() {
        assert_eq!(delay_ms(true, 0, None), 240_000);
        assert_eq!(delay_ms(false, 0, None), 900_000);
        assert_eq!(delay_ms(true, 1, None), 120_000);
        assert_eq!(delay_ms(true, 2, None), 240_000);
        assert_eq!(delay_ms(true, 20, None), 1_800_000);
        assert_eq!(delay_ms(true, 1, Some(600)), 600_000, "Retry-After wins when larger");
        assert_eq!(delay_ms(true, 3, Some(1)), 480_000);
    }
    fn good() -> UsageView {
        next_view(&UsageView::default(), Ok(parse_usage(BODY, 0).unwrap()), 1_000, 240_000)
    }
    #[test] fn view_contract_ok_stale_unavailable() {
        let v = good();
        assert_eq!((v.status, v.reason, v.fetched_at_ms, v.next_poll_at_ms), (UsageStatus::Ok, None, Some(1_000), Some(241_000)));
        let s = next_view(&v, Err(fail(UsageReason::Network)), 5_000, 120_000);
        assert_eq!((s.status, s.reason, s.fetched_at_ms, s.next_poll_at_ms), (UsageStatus::Stale, Some(UsageReason::Network), Some(1_000), Some(125_000)));
        assert_eq!(s.five_hour, v.five_hour, "keeps the older good value");
        let u = next_view(&UsageView::default(), Err(fail(UsageReason::NoToken)), 5_000, 120_000);
        assert_eq!((u.status, u.reason, u.five_hour, u.seven_day), (UsageStatus::Unavailable, Some(UsageReason::NoToken), None, None));
        assert_eq!(u.next_poll_at_ms, Some(125_000), "UI can say retrying in N min");
    }
    #[test] fn credentials_paths_never_panic() {
        let d = std::env::temp_dir().join(format!("ct-creds-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("c.json");
        let r = |p: &Path| read_token(p, 1_000_000).err().map(|f| f.reason);
        assert_eq!(r(&d.join("missing.json")), Some(UsageReason::NoToken));
        std::fs::write(&p, "{ broken").unwrap();
        assert_eq!(r(&p), Some(UsageReason::NoToken));
        std::fs::write(&p, r#"{"somethingElse":{"accessToken":"x"}}"#).unwrap();
        assert_eq!(r(&p), Some(UsageReason::NoToken));
        std::fs::write(&p, r#"{"claudeAiOauth":{"accessToken":"fake-token","expiresAt":1000000}}"#).unwrap();
        assert_eq!(r(&p), Some(UsageReason::Expired));
        std::fs::write(&p, r#"{"claudeAiOauth":{"accessToken":"fake-token","expiresAt":9999999999999,"refreshToken":"ignored"}}"#).unwrap();
        assert_eq!(r(&p), None);
        assert_eq!(read_token(&p, 1_000_000).ok().as_deref(), Some("fake-token"));
    }
}
