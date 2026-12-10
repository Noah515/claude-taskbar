//! Golden tests: every run works on a COPY of a fixture in a fresh temp dir.
use claude_taskbar::installer::*;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

fn plan() -> InstallPlan {
    InstallPlan { port: 47800, token: "9f2c1a7e5b3d48f0a6c2e19b7d405e83".into(),
        exe: PathBuf::from(r"C:\Users\test\AppData\Local\claude-taskbar\claude-taskbar.exe") }
}

fn fixture(name: &str) -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name) }

/// Fresh temp dir holding a copy of the fixture as settings.json.
fn copy_of(name: &str) -> (PathBuf, PathBuf) {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("ct-installer-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let p = dir.join("settings.json");
    fs::copy(fixture(name), &p).unwrap();
    (dir, p)
}

fn json(p: &Path) -> Value { serde_json::from_slice(&fs::read(p).unwrap()).unwrap() }

fn ours(h: &Value) -> bool {
    h["url"].as_str().is_some_and(|u| u.starts_with("http://127.0.0.1:") && u.contains("/h"))
        || h["command"].as_str().is_some_and(|c| c.contains("claude-taskbar.exe"))
}

/// Foreign handlers per event, in order.
fn foreign(v: &Value) -> Vec<(String, Value)> {
    let mut out = vec![];
    if let Some(h) = v["hooks"].as_object() {
        for (ev, arr) in h {
            for g in arr.as_array().unwrap() {
                for hh in g["hooks"].as_array().unwrap() { if !ours(hh) { out.push((ev.clone(), hh.clone())); } }
            }
        }
    }
    out
}

fn without_hooks(v: &Value) -> Value { let mut v = v.clone(); v.as_object_mut().unwrap().remove("hooks"); v }

/// `v` with our handlers removed (what uninstall must give back).
fn strip_ours(v: &Value) -> Value {
    let mut v = v.clone();
    if let Some(h) = v.get_mut("hooks").and_then(Value::as_object_mut) {
        for arr in h.values_mut() {
            let a = arr.as_array_mut().unwrap();
            for g in a.iter_mut() { g["hooks"].as_array_mut().unwrap().retain(|x| !ours(x)); }
            a.retain(|g| !g["hooks"].as_array().unwrap().is_empty());
        }
        h.retain(|_, arr| !arr.as_array().unwrap().is_empty());
    }
    if v["hooks"].as_object().is_some_and(|h| h.is_empty()) { v.as_object_mut().unwrap().remove("hooks"); }
    v
}

const VALID: [&str; 4] = ["settings_empty.json", "settings_no_hooks.json", "settings_user_hooks.json", "settings_stale_ours.json"];

#[test]
fn install_preserves_foreign_content_and_adds_all_events() {
    for name in VALID {
        let (_d, p) = copy_of(name);
        let before = json(&p);
        let r = install(&p, &plan()).unwrap();
        assert!(r.changed, "{name}");
        let after = json(&p);
        assert_eq!(without_hooks(&before), without_hooks(&after), "{name}: non-hooks keys");
        assert_eq!(foreign(&before), foreign(&after), "{name}: foreign handlers, in order");
        assert_eq!(status(&p, &plan()).unwrap(), InstallStatus::Installed, "{name}");
        let hooks = after["hooks"].as_object().unwrap();
        assert_eq!(hooks.len() >= 13, true, "{name}");
        assert_eq!(hooks["SessionStart"].as_array().unwrap().last().unwrap()["hooks"][0]["type"], "command");
        assert_eq!(hooks["PreToolUse"].as_array().unwrap().last().unwrap()["matcher"], "*");
        assert!(hooks["Stop"].as_array().unwrap().last().unwrap().get("matcher").is_none());
    }
}

#[test]
fn install_twice_equals_once() {
    for name in VALID {
        let (_d, p) = copy_of(name);
        install(&p, &plan()).unwrap();
        let once = fs::read(&p).unwrap();
        let r = install(&p, &plan()).unwrap();
        assert!(!r.changed && r.backup.is_none(), "{name}");
        assert_eq!(once, fs::read(&p).unwrap(), "{name}: byte-identical");
    }
}

#[test]
fn uninstall_after_install_restores_value() {
    for name in VALID {
        let (_d, p) = copy_of(name);
        let before = json(&p);
        install(&p, &plan()).unwrap();
        let r = uninstall(&p).unwrap();
        assert!(r.changed, "{name}");
        assert_eq!(json(&p), strip_ours(&before), "{name}");
        assert_eq!(status(&p, &plan()).unwrap(), InstallStatus::NotInstalled, "{name}");
        assert!(!uninstall(&p).unwrap().changed, "{name}: second uninstall is a no-op");
    }
}

#[test]
fn stale_port_token_exe_are_refreshed_in_place() {
    let (_d, p) = copy_of("settings_stale_ours.json");
    assert_eq!(status(&p, &plan()).unwrap(), InstallStatus::PortOrTokenStale);
    install(&p, &plan()).unwrap();
    let text = fs::read_to_string(&p).unwrap();
    assert!(!text.contains("00000000000000000000000000000000"), "old token gone");
    assert!(!text.contains("47123") && !text.contains(r"C:\\old\\place"));
    let v = json(&p);
    let stop = v["hooks"]["Stop"].as_array().unwrap();
    assert_eq!(stop[0]["hooks"][0]["command"], "echo mine", "foreign handler kept in its group");
    assert_eq!(stop.len(), 2);
}

#[test]
fn partial_status_lists_missing_events() {
    let (_d, p) = copy_of("settings_stale_ours.json");
    install(&p, &plan()).unwrap();
    // drop one of ours by hand
    let mut v = json(&p);
    v["hooks"].as_object_mut().unwrap().remove("StopFailure");
    fs::write(&p, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    assert_eq!(status(&p, &plan()).unwrap(), InstallStatus::Partial(vec!["StopFailure".into()]));
}

#[test]
fn backup_is_a_byte_copy_and_only_made_on_change() {
    let (d, p) = copy_of("settings_user_hooks.json");
    let original = fs::read(&p).unwrap();
    let r = install(&p, &plan()).unwrap();
    let bak = r.backup.expect("backup on change");
    assert_eq!(fs::read(&bak).unwrap(), original);
    assert!(bak.file_name().unwrap().to_string_lossy().starts_with("settings.json.claude-taskbar.bak."));
    assert!(install(&p, &plan()).unwrap().backup.is_none());
    assert!(!d.join("settings.json.claude-taskbar.tmp").exists(), "no tmp left behind");
}

#[test]
fn only_newest_three_backups_are_kept() {
    let (d, p) = copy_of("settings_no_hooks.json");
    for i in 1..=5 { fs::write(d.join(format!("settings.json.claude-taskbar.bak.2020010{i}-000000")), b"x").unwrap(); }
    install(&p, &plan()).unwrap();
    let n = fs::read_dir(&d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".bak.")).count();
    assert_eq!(n, 3);
}

#[test]
fn indent_and_newline_habits_are_kept() {
    let (_d, p) = copy_of("settings_user_hooks.json"); // tabs, trailing newline
    install(&p, &plan()).unwrap();
    let t = fs::read_to_string(&p).unwrap();
    assert!(t.starts_with("{\n\t\"theme\""), "tab indent kept: {}", &t[..30]);
    assert!(t.ends_with("}\n"));
    let (_d, p) = copy_of("settings_no_hooks.json");
    let raw = fs::read_to_string(&p).unwrap().trim_end().to_string();
    fs::write(&p, &raw).unwrap(); // no trailing newline
    install(&p, &plan()).unwrap();
    assert!(!fs::read_to_string(&p).unwrap().ends_with('\n'));
}

#[test]
fn invalid_files_are_refused_and_left_untouched() {
    for name in ["settings_invalid.json", "settings_hooks_string.json", "settings_event_not_array.json"] {
        let (d, p) = copy_of(name);
        let before = fs::read(&p).unwrap();
        assert!(matches!(install(&p, &plan()), Err(InstallError::Invalid(_))), "{name}");
        assert!(matches!(uninstall(&p), Err(InstallError::Invalid(_))), "{name}");
        assert_eq!(before, fs::read(&p).unwrap(), "{name}");
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "{name}: no backup or tmp written");
    }
}

#[test]
fn missing_and_zero_byte_files_are_created_without_trouble() {
    let (d, p) = copy_of("settings_empty.json");
    fs::remove_file(&p).unwrap();
    let r = install(&p, &plan()).unwrap();
    assert!(r.changed && r.backup.is_none());
    assert!(p.exists());
    let (_d2, p2) = copy_of("settings_empty.json");
    fs::write(&p2, b"").unwrap();
    assert!(install(&p2, &plan()).unwrap().changed);
    assert_eq!(json(&p2)["hooks"].as_object().unwrap().len(), 13);
    drop(d);
}

#[test]
fn golden_user_hooks_output() {
    let (_d, p) = copy_of("settings_user_hooks.json");
    install(&p, &plan()).unwrap();
    let got = fs::read_to_string(&p).unwrap();
    if std::env::var_os("UPDATE_GOLDEN").is_some() { fs::write(fixture("settings_user_hooks.golden.json"), &got).unwrap(); }
    let want = fs::read_to_string(fixture("settings_user_hooks.golden.json")).unwrap();
    assert_eq!(got.replace("\r\n", "\n"), want.replace("\r\n", "\n"));
}

#[test]
fn original_is_kept_forever_and_same_second_backups_do_not_collide() {
    let (d, p) = copy_of("settings_user_hooks.json");
    let original = fs::read(&p).unwrap();
    install(&p, &plan()).unwrap();
    uninstall(&p).unwrap();
    let mut other = plan();
    other.port = 47801;
    install(&p, &other).unwrap();
    install(&p, &plan()).unwrap(); // port change: another changing commit
    for i in 0..6 { // churn past the rotation limit
        let mut pl = plan();
        pl.port = 48000 + i;
        install(&p, &pl).unwrap();
    }
    assert_eq!(fs::read(d.join("settings.json.claude-taskbar.orig")).unwrap(), original, "pristine copy survives rotation");
    let n = fs::read_dir(&d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".bak.")).count();
    assert_eq!(n, 3);
}

#[test]
fn rapid_changes_each_get_their_own_backup() {
    let (d, p) = copy_of("settings_no_hooks.json");
    install(&p, &plan()).unwrap();
    uninstall(&p).unwrap();
    let n = fs::read_dir(&d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".bak.")).count();
    assert_eq!(n, 2, "install then uninstall in the same second");
}

#[test]
fn only_our_own_exe_counts_as_ours() {
    let (_d, p) = copy_of("settings_no_hooks.json");
    let mut v = json(&p);
    v["hooks"] = serde_json::json!({"SessionStart":[{"hooks":[
        {"type":"command","command":"\"C:\\\\tools\\\\other-tool.exe\" --hook"},
        {"type":"command","command":"claude-taskbar-helper.cmd --hook"}]}]});
    fs::write(&p, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    install(&p, &plan()).unwrap();
    uninstall(&p).unwrap();
    assert_eq!(json(&p), v, "lookalike hooks survive install + uninstall");
}
