//! Daily stats from local transcripts (~/.claude/projects/**/*.jsonl): sessions, tokens, estimated cost,
//! the last 7 days of tokens, streak, plus a running total per session. Incremental and deduplicated by message.
use serde::{Deserialize, Serialize};
use crate::model::SessionMetrics;
use serde_json::Value;
use std::collections::{hash_map::DefaultHasher, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

const DAY_MS: i64 = 86_400_000;
const LOOKBACK: Duration = Duration::from_secs(60 * 86_400);
const STREAK_CAP: u32 = 60;
const REFRESH_AFTER: Duration = Duration::from_secs(30);

#[derive(Serialize, Default, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Tokens { pub input: u64, pub output: u64, pub cache_read: u64, pub cache_write: u64, pub total: u64 }

#[derive(Serialize, Default, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SessionTotal { pub tokens: u64, pub est_cost_usd: f64, pub messages: u32 }

#[derive(Serialize, Default, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub day_start_ms: u64, pub sessions: u32, pub messages: u32, pub tokens: Tokens, pub est_cost_usd: f64,
    /// total tokens per local day, exactly 7 entries, oldest first, last = today
    pub daily: Vec<u64>, pub week_tokens: u64, pub week_est_cost_usd: f64, pub streak_days: u32,
    pub unpriced_models: Vec<String>, pub price_table_version: String,
    /// running total per session id over everything scanned (not only today): for the hover card
    pub by_session: HashMap<String, SessionTotal>,
    /// true until the first scan has finished (the numbers are then empty)
    pub computing: bool,
}

// ---- prices ----
#[derive(Deserialize, Clone, Copy, Default)]
struct Price { input: f64, output: f64, cache_read: f64, cache_write_5m: f64, cache_write_1h: f64 }
#[derive(Deserialize)]
struct PriceTable { version: String, default: Price, models: HashMap<String, Price> }

fn prices() -> &'static PriceTable {
    static T: OnceLock<PriceTable> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(include_str!("../prices.json")).expect("prices.json is valid"))
}

/// Longest model key that prefixes `model`; None = unpriced (cost counted at the zero default).
fn price_for(model: &str) -> Option<Price> {
    prices().models.iter().filter(|(k, _)| model.starts_with(k.as_str())).max_by_key(|(k, _)| k.len()).map(|(_, p)| *p)
}

// ---- scan ----
struct Msg { day: i64, ts: u64, side: bool, session: String, model: String, t: [u64; 5] } // input, output, cache_read, write 5m, write 1h

#[derive(Default)]
pub struct ScanCache { files: HashMap<PathBuf, (u64, u64)>, msgs: HashMap<u64, Msg> }

fn field(v: &Value, k: &str) -> u64 { v.get(k).and_then(Value::as_u64).unwrap_or(0) }

impl ScanCache {
    fn ingest(&mut self, line: &str, tz_min: i32) {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return };
        if v["type"] != "assistant" { return; }
        let m = &v["message"];
        let (Some(id), u) = (m["id"].as_str(), &m["usage"]) else { return };
        if !u.is_object() { return; }
        let key = { let mut h = DefaultHasher::new(); (id, v["requestId"].as_str().unwrap_or("")).hash(&mut h); h.finish() };
        let cc = &u["cache_creation"];
        let (w5, w1) = if cc.is_object() { (field(cc, "ephemeral_5m_input_tokens"), field(cc, "ephemeral_1h_input_tokens")) }
                       else { (field(u, "cache_creation_input_tokens"), 0) };
        let t = [field(u, "input_tokens"), field(u, "output_tokens"), field(u, "cache_read_input_tokens"), w5, w1];
        if let Some(old) = self.msgs.get_mut(&key) {
            for (o, n) in old.t.iter_mut().zip(t) { *o = (*o).max(n); } // repeated rows only ever add the positive delta
            return;
        }
        let Some(ms) = v["timestamp"].as_str().and_then(crate::usage::parse_rfc3339_ms) else { return };
        let local = ms as i64 + tz_min as i64 * 60_000;
        self.msgs.insert(key, Msg { day: local.div_euclid(DAY_MS), ts: ms, side: v["isSidechain"].as_bool().unwrap_or(false),
            session: v["sessionId"].as_str().unwrap_or("").to_owned(), model: m["model"].as_str().unwrap_or("").to_owned(), t });
    }

    fn scan_file(&mut self, path: &Path, tz_min: i32) {
        let Ok(meta) = std::fs::metadata(path) else { return };
        let len = meta.len();
        let (known_len, mut offset) = self.files.get(path).copied().unwrap_or((0, 0));
        if len < known_len { offset = 0; } // truncated or replaced: rescan this file
        if len == offset { self.files.insert(path.to_owned(), (len, offset)); return; }
        let Ok(mut f) = std::fs::File::open(path) else { return };
        if f.seek(SeekFrom::Start(offset)).is_err() { return; }
        let mut buf = Vec::new();
        if f.read_to_end(&mut buf).is_err() { return; }
        let Some(end) = buf.iter().rposition(|&b| b == b'\n') else { return }; // only complete lines
        for line in String::from_utf8_lossy(&buf[..end]).lines() {
            if line.contains("\"assistant\"") && line.contains("\"usage\"") { self.ingest(line, tz_min); }
        }
        self.files.insert(path.to_owned(), (len, offset + end as u64 + 1));
    }

    fn scan(&mut self, root: &Path, tz_min: i32) {
        let cutoff = SystemTime::now() - LOOKBACK;
        let mut stack = vec![root.to_owned()];
        while let Some(dir) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_dir() { stack.push(p); }
                else if p.extension().is_some_and(|x| x == "jsonl")
                    && e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= cutoff) { self.scan_file(&p, tz_min); }
            }
        }
    }
}

fn cost(model: &str, t: &[u64; 5]) -> f64 {
    let p = price_for(model).unwrap_or(prices().default);
    (t[0] as f64 * p.input + t[1] as f64 * p.output + t[2] as f64 * p.cache_read
        + t[3] as f64 * p.cache_write_5m + t[4] as f64 * p.cache_write_1h) / 1e6
}

pub fn compute(root: &Path, now_ms: u64, tz_offset_min: i32, cache: &mut ScanCache) -> Stats {
    cache.scan(root, tz_offset_min);
    let today = (now_ms as i64 + tz_offset_min as i64 * 60_000).div_euclid(DAY_MS);
    let mut s = Stats { day_start_ms: (today * DAY_MS - tz_offset_min as i64 * 60_000).max(0) as u64, daily: vec![0; 7],
        price_table_version: prices().version.clone(), ..Default::default() };
    let (mut sessions, mut unpriced, mut days) = (HashSet::new(), HashSet::new(), HashSet::new());
    for m in cache.msgs.values() {
        let c = cost(&m.model, &m.t);
        let st = s.by_session.entry(m.session.clone()).or_default();
        st.tokens += m.t.iter().sum::<u64>();
        st.est_cost_usd += c;
        st.messages += 1;
        if price_for(&m.model).is_none() { unpriced.insert(m.model.clone()); }
        if m.t.iter().sum::<u64>() > 0 { days.insert(m.day); } // streak = days the bars count (zero-usage rows such as synthetic messages do not)
        if (today - 6..=today).contains(&m.day) {
            let tok = m.t.iter().sum::<u64>();
            s.daily[(m.day - (today - 6)) as usize] += tok;
            s.week_tokens += tok;
            s.week_est_cost_usd += c;
        }
        if m.day != today { continue; }
        sessions.insert(m.session.clone());
        s.messages += 1;
        s.tokens.input += m.t[0];
        s.tokens.output += m.t[1];
        s.tokens.cache_read += m.t[2];
        s.tokens.cache_write += m.t[3] + m.t[4];
        s.est_cost_usd += c;
    }
    s.tokens.total = s.tokens.input + s.tokens.output + s.tokens.cache_read + s.tokens.cache_write;
    s.sessions = sessions.len() as u32;
    let mut d = if days.contains(&today) { today } else { today - 1 };
    while days.contains(&d) && s.streak_days < STREAK_CAP { s.streak_days += 1; d -= 1; }
    let mut u: Vec<String> = unpriced.into_iter().filter(|m| !m.is_empty()).collect();
    u.sort();
    s.unpriced_models = u;
    s
}

#[cfg(windows)]
fn local_offset_min() -> i32 {
    #[repr(C)] struct Tzi { bias: i32, std_name: [u16; 32], std_date: [u16; 8], std_bias: i32, dst_name: [u16; 32], dst_date: [u16; 8], dst_bias: i32 }
    #[link(name = "kernel32")] extern "system" { fn GetTimeZoneInformation(t: *mut Tzi) -> u32; }
    unsafe {
        let mut t: Tzi = std::mem::zeroed();
        let r = GetTimeZoneInformation(&mut t);
        -(t.bias + if r == 2 { t.dst_bias } else { t.std_bias })
    }
}
#[cfg(not(windows))]
fn local_offset_min() -> i32 { 0 }

pub fn projects_root() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".claude").join("projects")
}

struct Shared { stats: Option<Stats>, at: Option<Instant>, busy: bool }
fn shared() -> &'static Mutex<Shared> {
    static S: OnceLock<Mutex<Shared>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(Shared { stats: None, at: None, busy: false }))
}

fn cache() -> &'static Mutex<ScanCache> {
    static CACHE: OnceLock<Mutex<ScanCache>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

const WINDOW_200K: u64 = 200_000;
const WINDOW_1M: u64 = 1_000_000;
const BURN_SPAN_MS: u64 = 60 * 60_000;
const CACHE_MSGS: usize = 20;

/// Per-session numbers for the given live sessions from the shared scan: context fill, cache hit ratio over the
/// last 20 messages, and tokens burnt in the last 60 minutes (subagent rows count toward burn only).
pub fn session_metrics(cache: &ScanCache, ids: &[String], now_ms: u64) -> HashMap<String, SessionMetrics> {
    let mut by: HashMap<&str, Vec<&Msg>> = HashMap::new();
    for m in cache.msgs.values() {
        if ids.iter().any(|i| *i == m.session) { by.entry(m.session.as_str()).or_default().push(m); }
    }
    let ctx = |m: &Msg| m.t[0] + m.t[2] + m.t[3] + m.t[4];
    let mut out = HashMap::new();
    for (id, msgs) in by {
        let burn_tokens = msgs.iter().filter(|m| now_ms.saturating_sub(m.ts) <= BURN_SPAN_MS).map(|m| m.t.iter().sum::<u64>()).sum();
        let mut main: Vec<&Msg> = msgs.into_iter().filter(|m| !m.side).collect();
        main.sort_by_key(|m| m.ts);
        // shortcut: the transcript's model id does not say [1m], so a session seen above 200k is taken to have the 1M window
        let window = if main.iter().any(|m| ctx(m) > WINDOW_200K) { WINDOW_1M } else { WINDOW_200K };
        let context_pct = main.last().map(|m| (ctx(m) * 100 / window).min(100) as u8);
        let recent = &main[main.len().saturating_sub(CACHE_MSGS)..];
        let (read, all): (u64, u64) = recent.iter().fold((0, 0), |(r, a), m| (r + m.t[2], a + ctx(m)));
        let cache_hit_pct = (!recent.is_empty()).then(|| if all == 0 { 0 } else { ((read * 100 + all / 2) / all) as u8 });
        out.insert(id.to_owned(), SessionMetrics { context_pct, cache_hit_pct, burn_tokens });
    }
    out
}

/// Incremental refresh (at most every 30 s) plus metrics for the live sessions. Runs on the facts thread.
pub fn live_metrics(ids: &[String]) -> HashMap<String, SessionMetrics> {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut cache = cache().lock().unwrap();
    let mut last = LAST.lock().unwrap();
    if (*last).is_none_or(|t| t.elapsed() >= REFRESH_AFTER) {
        cache.scan(&projects_root(), local_offset_min());
        *last = Some(Instant::now());
    }
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as u64;
    session_metrics(&cache, ids, now)
}

fn refresh_async() {
    {
        let mut g = shared().lock().unwrap();
        if g.busy { return; }
        g.busy = true;
    }
    std::thread::spawn(|| {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as u64;
        let s = compute(&projects_root(), now, local_offset_min(), &mut cache().lock().unwrap());
        *shared().lock().unwrap() = Shared { stats: Some(s), at: Some(Instant::now()), busy: false };
    });
}

/// Start the first scan in the background (call once at startup so the first popover is not empty).
pub fn warm() { refresh_async(); }

/// Never blocks: returns the last result (empty with `computing: true` before the first scan) and refreshes
/// in the background when it is older than 30 s.
pub fn compute_today() -> Stats {
    let (cur, stale) = {
        let g = shared().lock().unwrap();
        (g.stats.clone(), g.at.is_none_or(|t| t.elapsed() > REFRESH_AFTER))
    };
    if stale { refresh_async(); }
    cur.unwrap_or_else(|| Stats { daily: vec![0; 7], computing: true, price_table_version: prices().version.clone(), ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, req: &str, session: &str, ts: &str, model: &str, usage: &str) -> String {
        format!("{{\"type\":\"assistant\",\"sessionId\":\"{session}\",\"requestId\":\"{req}\",\"timestamp\":\"{ts}\",\"message\":{{\"id\":\"{id}\",\"model\":\"{model}\",\"usage\":{usage}}}}}\n")
    }
    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ct-stats-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("proj/s1/subagents")).unwrap();
        d
    }
    // 2026-12-10 12:00 UTC
    const NOW: u64 = 1_796_904_000_000;

    #[test]
    fn duplicated_rows_count_once_and_tokens_cost_and_week_match_a_hand_count() {
        let d = dir("main");
        let u1 = r#"{"input_tokens":100,"output_tokens":10,"cache_read_input_tokens":1000,"cache_creation_input_tokens":500,"cache_creation":{"ephemeral_5m_input_tokens":200,"ephemeral_1h_input_tokens":300}}"#;
        let u2 = r#"{"input_tokens":100,"output_tokens":400,"cache_read_input_tokens":1000,"cache_creation_input_tokens":500,"cache_creation":{"ephemeral_5m_input_tokens":200,"ephemeral_1h_input_tokens":300}}"#;
        let mut main = String::new();
        // one streamed message written as 3 rows: output grows, the last row is the real total
        for u in [u1, u1, u2] { main += &row("m1", "r1", "s1", "2026-12-10T09:15:00.000Z", "claude-sonnet-4-6", u); }
        main += &row("m2", "r2", "s1", "2026-12-10T09:45:00Z", "claude-sonnet-4-6", r#"{"input_tokens":50,"output_tokens":50,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}"#);
        main += "{\"type\":\"user\",\"message\":{}}\nnot json at all\n";
        main += &row("old", "r0", "s0", "2026-12-08T10:00:00Z", "claude-opus-5-5", r#"{"input_tokens":10,"output_tokens":10}"#);
        main += &row("odd", "r9", "s1", "2026-12-10T01:00:00Z", "made-up-model", r#"{"input_tokens":1000000,"output_tokens":0}"#);
        std::fs::write(d.join("proj/s1.jsonl"), main).unwrap();
        // subagent transcript repeats m2 (same id + request) and adds m3
        let mut sub = row("m2", "r2", "s1", "2026-12-10T09:45:00Z", "claude-sonnet-4-6", r#"{"input_tokens":50,"output_tokens":50}"#);
        sub += &row("m3", "r3", "s1", "2026-12-10T10:05:00Z", "claude-sonnet-4-6", r#"{"input_tokens":0,"output_tokens":1000000}"#);
        std::fs::write(d.join("proj/s1/subagents/agent-a.jsonl"), sub).unwrap();

        let mut cache = ScanCache::default();
        let s = compute(&d, NOW, 0, &mut cache);
        assert_eq!((s.sessions, s.messages), (1, 4), "m1 (3 rows) + m2 (2 files) + m3 + odd");
        assert_eq!(s.tokens.input, 100 + 50 + 1_000_000);
        assert_eq!(s.tokens.output, 400 + 50 + 1_000_000);
        assert_eq!((s.tokens.cache_read, s.tokens.cache_write), (1000, 500));
        assert_eq!(s.tokens.total, s.tokens.input + s.tokens.output + 1000 + 500);
        // sonnet-4-6: 3 / 15 / 0.3 / 3.75 / 6 per MTok
        let sonnet = (100.0 * 3.0 + 400.0 * 15.0 + 1000.0 * 0.3 + 200.0 * 3.75 + 300.0 * 6.0) / 1e6
            + (50.0 * 3.0 + 50.0 * 15.0) / 1e6 + 15.0;
        assert!((s.est_cost_usd - sonnet).abs() < 1e-9, "{} vs {sonnet}", s.est_cost_usd);
        assert_eq!(s.unpriced_models, ["made-up-model"]);
        // week = Dec 4..=10; the Dec 8 opus row (20 tokens) is two days back
        assert_eq!(s.daily.len(), 7);
        assert_eq!((s.daily[4], s.daily[6]), (20, s.tokens.total));
        assert_eq!(s.week_tokens, 20 + s.tokens.total);
        assert!((s.week_est_cost_usd - (s.est_cost_usd + (10.0 * 4.0 + 10.0 * 20.0) / 1e6)).abs() < 1e-9);
        assert_eq!(s.streak_days, 1, "today only: Dec 9 is empty");
        assert_eq!(s.day_start_ms, NOW - 12 * 3_600_000);
        let t = &s.by_session["s1"];
        assert_eq!((t.messages, t.tokens), (4, s.tokens.total));
        assert_eq!(s.by_session["s0"].messages, 1, "per-session totals cover earlier days too");
    }

    #[test]
    fn incremental_scan_reads_only_appended_complete_lines() {
        let d = dir("inc");
        let p = d.join("proj/a.jsonl");
        let r1 = row("a1", "q", "s", "2026-12-10T08:00:00Z", "claude-haiku-4-5", r#"{"input_tokens":10,"output_tokens":1}"#);
        std::fs::write(&p, &r1).unwrap();
        let mut cache = ScanCache::default();
        assert_eq!(compute(&d, NOW, 0, &mut cache).messages, 1);
        let r2 = row("a2", "q", "s", "2026-12-10T08:30:00Z", "claude-haiku-4-5", r#"{"input_tokens":10,"output_tokens":1}"#);
        let half = &r2[..r2.len() / 2];
        std::fs::write(&p, format!("{r1}{half}")).unwrap(); // writer is mid-line
        assert_eq!(compute(&d, NOW, 0, &mut cache).messages, 1, "partial line not counted");
        std::fs::write(&p, format!("{r1}{r2}")).unwrap();
        assert_eq!(compute(&d, NOW, 0, &mut cache).messages, 2, "completed line is picked up");
        assert_eq!(compute(&d, NOW, 0, &mut cache).messages, 2, "no double counting on rescan");
        std::fs::write(&p, &r1).unwrap(); // truncated file
        assert_eq!(compute(&d, NOW, 0, &mut cache).messages, 2, "records already seen stay (dedupe key)");
    }

    #[test]
    fn local_time_and_streak() {
        let d = dir("tz");
        let mut body = String::new();
        // timestamps UTC 23:30 on Dec 8, 9 and 10 = 18:30 local at UTC-5; plus a gap on Dec 6
        for (i, day) in ["02", "03", "06", "08", "09", "10"].iter().enumerate() {
            body += &row(&format!("m{i}"), "r", "s", &format!("2026-12-{day}T23:30:00Z"), "claude-haiku-4-5", r#"{"input_tokens":1,"output_tokens":1}"#);
        }
        // day boundary at UTC-5: 04:59Z is 23:59 local the day before, 05:00Z is 00:00 local
        for (i, ts) in ["2026-12-10T04:59:00Z", "2026-12-10T05:00:00Z"].iter().enumerate() {
            body += &row(&format!("b{i}"), "r", "s", ts, "claude-haiku-4-5", r#"{"input_tokens":1,"output_tokens":1}"#);
        }
        std::fs::write(d.join("proj/t.jsonl"), body).unwrap();
        let s = compute(&d, NOW + 10 * 3_600_000, -300, &mut ScanCache::default()); // 22:00 UTC = 17:00 local
        assert_eq!(s.streak_days, 3);
        // 2 tokens per message; window = Dec 4..=10 local; Dec 2 and 3 are outside, the gap on Dec 7 is 0
        assert_eq!(s.daily, [0, 0, 2, 0, 2, 4, 4]);
        assert_eq!(s.week_tokens, 12);
        // nothing yet today: the streak still counts up to yesterday
        let s = compute(&d, NOW + 24 * 3_600_000, -300, &mut ScanCache::default());
        assert_eq!((s.messages, s.streak_days), (0, 3));
        assert_eq!(s.daily, [0, 2, 0, 2, 4, 4, 0], "the window slides with the day");
    }


    #[test]
    fn streak_only_counts_days_with_tokens_like_the_bars() {
        let d = dir("zero");
        let mut body = String::new();
        // Dec 8 and Dec 10 have usage; Dec 9 only a zero-usage row (e.g. a synthetic message)
        body += &row("a", "r", "s", "2026-12-08T10:00:00Z", "claude-haiku-4-5", r#"{"input_tokens":1,"output_tokens":1}"#);
        body += &row("b", "r", "s", "2026-12-09T10:00:00Z", "<synthetic>", r#"{"input_tokens":0,"output_tokens":0}"#);
        body += &row("c", "r", "s", "2026-12-10T10:00:00Z", "claude-haiku-4-5", r#"{"input_tokens":1,"output_tokens":1}"#);
        std::fs::write(d.join("proj/z.jsonl"), body).unwrap();
        let s = compute(&d, NOW, 0, &mut ScanCache::default());
        assert_eq!(s.daily[5], 0, "Dec 9 bar is empty");
        assert_eq!(s.streak_days, 1, "so Dec 9 must not extend the streak");
    }
    fn metrics_fixture(name: &str, body: String) -> (ScanCache, PathBuf) {
        let d = dir(name);
        std::fs::write(d.join("proj/m.jsonl"), body).unwrap();
        let mut c = ScanCache::default();
        c.scan(&d, 0);
        (c, d)
    }
    fn mrow(id: &str, session: &str, side: bool, ts: &str, usage: &str) -> String {
        row(id, id, session, ts, "claude-opus-5-5", usage).replacen("{\"type\":\"assistant\"", &format!("{{\"isSidechain\":{side},\"type\":\"assistant\""), 1)
    }
    fn tok(i: u64, o: u64, r: u64, w: u64) -> String { format!(r#"{{"input_tokens":{i},"output_tokens":{o},"cache_read_input_tokens":{r},"cache_creation_input_tokens":{w}}}"#) }

    #[test]
    fn context_pct_uses_the_latest_message_and_upgrades_to_a_1m_window_above_200k() {
        let mut b = mrow("a", "s1", false, "2026-12-10T10:00:00Z", &tok(10, 5, 90_000, 10_000));
        let ids = ["s1".to_string()];
        let (c, _) = metrics_fixture("ctx1", b.clone());
        assert_eq!(session_metrics(&c, &ids, NOW)["s1"].context_pct, Some(50), "100k of 200k");
        // a sidechain (subagent) message later on does not change the main context
        b += &mrow("b", "s1", true, "2026-12-10T10:05:00Z", &tok(1, 1, 150_000, 0));
        let (c, _) = metrics_fixture("ctx2", b.clone());
        assert_eq!(session_metrics(&c, &ids, NOW)["s1"].context_pct, Some(50));
        // above 200k the window is taken to be 1M, and stays so when the context later shrinks
        b += &mrow("c", "s1", false, "2026-12-10T10:10:00Z", &tok(0, 1, 250_000, 0));
        let (c, _) = metrics_fixture("ctx3", b.clone());
        assert_eq!(session_metrics(&c, &ids, NOW)["s1"].context_pct, Some(25));
        b += &mrow("d", "s1", false, "2026-12-10T10:20:00Z", &tok(0, 1, 100_000, 0));
        let (c, _) = metrics_fixture("ctx4", b);
        assert_eq!(session_metrics(&c, &ids, NOW)["s1"].context_pct, Some(10));
        assert!(session_metrics(&c, &["other".to_string()], NOW).is_empty());
    }

    #[test]
    fn cache_hit_pct_covers_only_the_last_20_messages() {
        let mut b = String::new();
        // 5 old messages with no cache reads, then 20 with 3/4 of the input read from cache
        for i in 0..5 { b += &mrow(&format!("o{i}"), "s1", false, &format!("2026-12-10T08:0{i}:00Z"), &tok(1_000, 1, 0, 0)); }
        for i in 0..20 { b += &mrow(&format!("n{i}"), "s1", false, &format!("2026-12-10T09:{i:02}:00Z"), &tok(100, 1, 300, 0)); }
        let (c, _) = metrics_fixture("cache", b);
        assert_eq!(session_metrics(&c, &["s1".to_string()], NOW)["s1"].cache_hit_pct, Some(75));
    }

    #[test]
    fn burn_tokens_cover_the_last_hour_including_subagent_rows() {
        let mut b = mrow("x", "s1", false, "2026-12-10T10:30:00Z", &tok(100, 100, 0, 0)); // 90 min before NOW: out
        b += &mrow("y", "s1", false, "2026-12-10T11:30:00Z", &tok(10, 20, 30, 40));
        b += &mrow("z", "s1", true, "2026-12-10T11:45:00Z", &tok(1, 2, 3, 4));
        let (c, _) = metrics_fixture("burn", b);
        assert_eq!(session_metrics(&c, &["s1".to_string()], NOW)["s1"].burn_tokens, 110);
    }

    #[test]
    fn price_matching_prefers_the_longest_key() {
        assert_eq!(price_for("claude-opus-4-1-20250805").unwrap().input, 15.0);
        assert_eq!(price_for("claude-opus-4-5-20251101").unwrap().input, 5.0);
        assert_eq!(price_for("claude-opus-5-5").unwrap().output, 20.0);
        assert!(price_for("gpt-whatever").is_none());
        assert!(prices().version.starts_with("estimate"));
    }

    #[test]
    fn serializes_to_the_camel_case_contract() {
        let v = serde_json::to_value(compute_today()).unwrap();
        for k in ["dayStartMs", "sessions", "messages", "tokens", "estCostUsd", "daily", "weekTokens", "weekEstCostUsd", "streakDays", "unpricedModels", "priceTableVersion", "bySession", "computing"] {
            assert!(v.get(k).is_some(), "{k}");
        }
        assert!(v["tokens"].get("cacheRead").is_some());
    }
}
