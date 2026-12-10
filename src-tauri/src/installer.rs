//! Merges the widget's hooks into Claude Code's settings.json without touching anything else.
//! Safety order: validate -> backup -> write tmp -> re-parse and verify -> recheck original -> rename.
use serde_json::{json, Map, Value};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct InstallPlan { pub port: u16, pub token: String, pub exe: PathBuf }
#[derive(Debug)]
pub struct Report { pub changed: bool, pub backup: Option<PathBuf>, pub events: Vec<String> }
#[derive(Debug, PartialEq)]
pub enum InstallStatus { NotInstalled, Installed, Partial(Vec<String>), PortOrTokenStale }
#[derive(Debug)]
pub enum InstallError { Invalid(String), Io(io::Error), Conflict, Verify(String) }
impl From<io::Error> for InstallError { fn from(e: io::Error) -> Self { InstallError::Io(e) } }
impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Invalid(s) => write!(f, "settings.json not understood: {s}"),
            Self::Io(e) => write!(f, "{e}"),
            Self::Conflict => f.write_str("settings.json changed while installing"),
            Self::Verify(s) => write!(f, "verification failed: {s}"),
        }
    }
}

/// (event, writes a "*" matcher)
const HTTP_EVENTS: [(&str, bool); 12] = [
    ("UserPromptSubmit", false), ("PreToolUse", true), ("PostToolUse", true), ("PostToolUseFailure", true),
    ("PermissionRequest", true), ("PermissionDenied", true), ("Notification", true), ("SubagentStart", false),
    ("SubagentStop", false), ("Stop", false), ("StopFailure", false), ("SessionEnd", false),
];

fn desired(event: &str, plan: &InstallPlan) -> (Option<&'static str>, Value) {
    if event == "SessionStart" {
        let cmd = format!("\"{}\" --hook", plan.exe.display());
        return (None, json!({ "type": "command", "command": cmd, "timeout": 2 }));
    }
    let matcher = HTTP_EVENTS.iter().find(|e| e.0 == event).and_then(|e| e.1.then_some("*"));
    // token in a header, not the URL: Claude Code prints the URL when a hook fails
    (matcher, json!({ "type": "http", "url": format!("http://127.0.0.1:{}/h", plan.port), "timeout": 2,
        "headers": { "X-Taskbar-Token": plan.token } }))
}

fn all_events() -> impl Iterator<Item = &'static str> {
    std::iter::once("SessionStart").chain(HTTP_EVENTS.iter().map(|e| e.0))
}

fn is_ours(h: &Value) -> bool {
    match h.get("type").and_then(Value::as_str) {
        Some("http") => h.get("url").and_then(Value::as_str).is_some_and(|u| {
            let Some(rest) = u.strip_prefix("http://127.0.0.1:") else { return false };
            let Some((port, tail)) = rest.split_once("/h") else { return false };
            // `/h` (current) or `/h/<32 hex>` (older installs)
            let tail_ok = tail.is_empty() || tail.strip_prefix('/').is_some_and(|t| t.len() == 32 && t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
            !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) && tail_ok
        }),
        Some("command") => h.get("command").and_then(Value::as_str).is_some_and(|c| {
            // `"<path>\claude-taskbar.exe" --hook`; underscores tolerated so cargo's test binaries count too
            let Some(exe) = c.trim_end().strip_suffix(" --hook") else { return false };
            let file = exe.trim_matches('"').rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase().replace('_', "-");
            file.starts_with("claude-taskbar") && file.ends_with(".exe")
        }),
        _ => false,
    }
}

fn handlers(group: &Value) -> &[Value] {
    group.get("hooks").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn count_ours(arr: &[Value]) -> usize { arr.iter().flat_map(|g| handlers(g)).filter(|h| is_ours(h)).count() }

/// Removes our handlers from `arr`, dropping groups that only became empty because of us. True if any removed.
fn strip_ours(arr: &mut Vec<Value>) -> bool {
    let mut removed = false;
    arr.retain_mut(|g| {
        let Some(hs) = g.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
        let n = hs.len();
        hs.retain(|h| !is_ours(h));
        if hs.len() == n { return true; }
        removed = true;
        !hs.is_empty()
    });
    removed
}

struct Loaded { root: Map<String, Value>, indent: Vec<u8>, newline: bool, raw: Option<Vec<u8>>, stamp: Option<(u64, SystemTime)> }

/// Note: a UTF-8 BOM is dropped and numbers/escapes are re-serialised, so the text may differ while every value is equal.
fn load(path: &Path) -> Result<Loaded, InstallError> {
    // Stat BEFORE reading: a write that lands between the two makes the stamp stale, which commit() detects.
    let (raw, stamp) = match fs::metadata(path) {
        Ok(m) => (Some(fs::read(path)?), Some((m.len(), m.modified()?))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (None, None),
        Err(e) => return Err(e.into()),
    };
    let Some(bytes) = &raw else {
        return Ok(Loaded { root: Map::new(), indent: b"  ".to_vec(), newline: true, raw, stamp });
    };
    let text = std::str::from_utf8(bytes).map_err(|_| InstallError::Invalid("not UTF-8".into()))?;
    if text.trim().is_empty() {
        return Ok(Loaded { root: Map::new(), indent: b"  ".to_vec(), newline: true, raw, stamp });
    }
    let root = match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(m)) => m,
        Ok(_) => return Err(InstallError::Invalid("root is not an object".into())),
        Err(e) => return Err(InstallError::Invalid(e.to_string())),
    };
    if let Some(h) = root.get("hooks") {
        let o = h.as_object().ok_or_else(|| InstallError::Invalid("`hooks` is not an object".into()))?;
        if let Some((k, _)) = o.iter().find(|(_, v)| !v.is_array()) {
            return Err(InstallError::Invalid(format!("hooks.{k} is not an array")));
        }
    }
    let indent = text.lines().find_map(|l| {
        let ws: String = l.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        (!ws.is_empty() && l[ws.len()..].starts_with('"')).then(|| ws.into_bytes())
    }).unwrap_or_else(|| b"  ".to_vec());
    let newline = text.ends_with('\n');
    Ok(Loaded { root, indent, newline, raw, stamp })
}

fn serialize(root: &Map<String, Value>, indent: &[u8], newline: bool) -> Vec<u8> {
    use serde::Serialize;
    let mut out = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(indent));
    root.serialize(&mut ser).expect("serialize to Vec");
    if newline { out.push(b'\n'); }
    out
}

fn foreign_handlers(root: &Map<String, Value>) -> Vec<(String, Value)> {
    let Some(hooks) = root.get("hooks").and_then(Value::as_object) else { return vec![] };
    hooks.iter().flat_map(|(ev, arr)| {
        arr.as_array().into_iter().flatten().flat_map(|g| handlers(g)).filter(|h| !is_ours(h)).map(move |h| (ev.clone(), h.clone()))
    }).collect()
}

fn timestamp() -> String {
    static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().subsec_millis();
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 1000;
    format!("{}-{ms:03}-{n:03}", timestamp_secs())
}

fn timestamp_secs() -> String {
    // UTC, yyyyMMdd-HHmmss (civil-from-days, no date crate)
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}{m:02}{d:02}-{:02}{:02}{:02}", rem / 3600, rem / 60 % 60, rem % 60)
}

fn backup(path: &Path, raw: &[u8]) -> Result<PathBuf, InstallError> {
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let prefix = format!("{name}.claude-taskbar.bak.");
    // The very first original is kept forever (never rotated, never overwritten).
    let orig = path.with_file_name(format!("{name}.claude-taskbar.orig"));
    if !orig.exists() { fs::write(&orig, raw)?; }
    let bak = path.with_file_name(format!("{prefix}{}", timestamp()));
    fs::write(&bak, raw)?;
    let mut all: Vec<PathBuf> = fs::read_dir(path.parent().unwrap())?.flatten().map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|f| f.to_string_lossy().starts_with(&prefix))).collect();
    all.sort();
    for old in all.iter().rev().skip(3) { let _ = fs::remove_file(old); }
    Ok(bak)
}

/// Applies `edit` to a fresh read of the file and replaces it safely. `edit` returns the touched events.
fn commit(path: &Path, edit: &dyn Fn(&mut Map<String, Value>) -> Vec<String>) -> Result<Report, InstallError> {
    for attempt in 0..2 {
        let l = load(path)?;
        let mut new_root = l.root.clone();
        let events = edit(&mut new_root);
        if new_root == l.root { return Ok(Report { changed: false, backup: None, events: vec![] }); }

        let tmp = path.with_file_name("settings.json.claude-taskbar.tmp");
        let result = (|| -> Result<Option<PathBuf>, InstallError> {
            if let Some(d) = path.parent() { fs::create_dir_all(d)?; }
            let bytes = serialize(&new_root, &l.indent, l.newline);
            {
                let f = fs::File::create(&tmp)?;
                io::Write::write_all(&mut &f, &bytes)?;
                f.sync_all()?;
            }
            let back: Value = serde_json::from_slice(&fs::read(&tmp)?).map_err(|e| InstallError::Verify(e.to_string()))?;
            let back = back.as_object().ok_or_else(|| InstallError::Verify("root not an object".into()))?;
            if back.iter().any(|(k, v)| k != "hooks" && l.root.get(k) != Some(v))
                || l.root.keys().any(|k| k != "hooks" && !back.contains_key(k)) {
                return Err(InstallError::Verify("non-hooks keys differ".into()));
            }
            if foreign_handlers(back) != foreign_handlers(&l.root) {
                return Err(InstallError::Verify("foreign hooks differ".into()));
            }
            let now = fs::metadata(path).ok().and_then(|m| Some((m.len(), m.modified().ok()?)));
            if now != l.stamp { return Err(InstallError::Conflict); }
            let bak = l.raw.as_deref().map(|r| backup(path, r)).transpose()?;
            fs::rename(&tmp, path)?;
            Ok(bak)
        })();
        match result {
            Ok(backup) => return Ok(Report { changed: true, backup, events }),
            Err(InstallError::Conflict) if attempt == 0 => { let _ = fs::remove_file(&tmp); }
            Err(e) => { let _ = fs::remove_file(&tmp); return Err(e); }
        }
    }
    Err(InstallError::Conflict)
}

pub fn install(settings: &Path, plan: &InstallPlan) -> Result<Report, InstallError> {
    commit(settings, &|root| {
        let hooks = root.entry("hooks").or_insert_with(|| Value::Object(Map::new())).as_object_mut().unwrap();
        let mut touched = vec![];
        for ev in all_events() {
            let (matcher, handler) = desired(ev, plan);
            let arr = hooks.entry(ev).or_insert_with(|| json!([])).as_array_mut().unwrap();
            let ok = count_ours(arr) == 1 && arr.iter().any(|g| handlers(g).contains(&handler)
                && g.get("matcher").and_then(Value::as_str) == matcher);
            if ok { continue; }
            strip_ours(arr);
            let mut g = Map::new();
            if let Some(m) = matcher { g.insert("matcher".into(), json!(m)); }
            g.insert("hooks".into(), json!([handler]));
            arr.push(Value::Object(g));
            touched.push(ev.to_string());
        }
        touched
    })
}

pub fn uninstall(settings: &Path) -> Result<Report, InstallError> {
    commit(settings, &|root| {
        let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) else { return vec![] };
        let mut touched = vec![];
        for (ev, arr) in hooks.iter_mut() {
            if let Some(a) = arr.as_array_mut() { if strip_ours(a) { touched.push(ev.clone()); } }
        }
        // shortcut: an event array or `hooks` object that was already empty before us is dropped too
        for ev in &touched { if hooks.get(ev).and_then(Value::as_array).is_some_and(Vec::is_empty) { hooks.remove(ev); } }
        if !touched.is_empty() && hooks.is_empty() { root.remove("hooks"); }
        touched
    })
}

pub fn status(settings: &Path, plan: &InstallPlan) -> Result<InstallStatus, InstallError> {
    let l = load(settings)?;
    let hooks = l.root.get("hooks").and_then(Value::as_object);
    let (mut any, mut stale, mut missing) = (false, false, vec![]);
    for ev in all_events() {
        let arr = hooks.and_then(|h| h.get(ev)).and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        let ours: Vec<&Value> = arr.iter().flat_map(|g| handlers(g)).filter(|h| is_ours(h)).collect();
        any |= !ours.is_empty();
        if ours.is_empty() { missing.push(ev.to_string()); }
        else if ours.iter().any(|h| **h != desired(ev, plan).1) { stale = true; }
    }
    Ok(if !any { InstallStatus::NotInstalled } else if stale { InstallStatus::PortOrTokenStale }
       else if !missing.is_empty() { InstallStatus::Partial(missing) } else { InstallStatus::Installed })
}
