//! %APPDATA%\claude-taskbar\config.json (override the directory with CLAUDE_TASKBAR_DIR).
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config { pub port: u16, pub token: String, pub sounds: bool, pub first_run_done: bool }

impl Default for Config {
    fn default() -> Self { Config { port: 47800, token: String::new(), sounds: true, first_run_done: false } }
}

pub fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("CLAUDE_TASKBAR_DIR") { return d.into(); }
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("claude-taskbar")
}

#[cfg(windows)]
pub fn random_hex32() -> String {
    #[link(name = "advapi32")]
    extern "system" { fn SystemFunction036(buf: *mut u8, len: u32) -> u8; } // RtlGenRandom
    let mut b = [0u8; 16];
    let ok = unsafe { SystemFunction036(b.as_mut_ptr(), 16) };
    assert!(ok != 0, "OS RNG failed");
    b.iter().map(|x| format!("{x:02x}")).collect()
}
#[cfg(not(windows))]
pub fn random_hex32() -> String {
    // shortcut: non-Windows builds only run unit tests, so a time-derived token is enough
    format!("{:032x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos())
}

/// Atomic write: tmp file + rename.
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() { std::fs::create_dir_all(d)?; }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

pub fn save(c: &Config) -> std::io::Result<()> {
    write_atomic(&dir().join("config.json"), &serde_json::to_vec_pretty(c)?)
}

fn valid_token(t: &str) -> bool {
    t.len() == 32 && t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Missing or unreadable file => defaults. The token is stable: config.json wins, then the token the last
/// run published in endpoint.json (so a lost config does not orphan installed hooks), and only then a new one.
pub fn load() -> Config { load_in(&dir()) }

fn load_in(dir: &std::path::Path) -> Config {
    let mut c: Config = std::fs::read(dir.join("config.json")).ok()
        .and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if !valid_token(&c.token) {
        let old = std::fs::read(dir.join("endpoint.json")).ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| v["token"].as_str().map(str::to_owned))
            .filter(|t| valid_token(t));
        c.token = old.unwrap_or_else(random_hex32);
        let _ = write_atomic(&dir.join("config.json"), &serde_json::to_vec_pretty(&c).unwrap_or_default());
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn token_is_32_lower_hex() {
        let t = random_hex32();
        assert!(t.len() == 32 && t.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert_ne!(t, random_hex32());
    }
    #[test] fn token_survives_a_lost_config_via_endpoint_json_and_never_rotates() {
        let d = std::env::temp_dir().join(format!("ct-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let first = load_in(&d).token;
        assert_eq!(load_in(&d).token, first, "stable across loads");
        std::fs::remove_file(d.join("config.json")).unwrap();
        std::fs::write(d.join("endpoint.json"), format!(r#"{{"port":1,"token":"{first}","pid":1}}"#)).unwrap();
        assert_eq!(load_in(&d).token, first, "recovered from endpoint.json");
        std::fs::write(d.join("config.json"), b"{ broken").unwrap();
        assert_eq!(load_in(&d).token, first, "corrupt config does not rotate it either");
    }
    #[test] fn defaults_fill_missing_keys() {
        let c: Config = serde_json::from_str(r#"{"sounds":false}"#).unwrap();
        assert_eq!((c.port, c.sounds, c.first_run_done), (47800, false, false));
    }
}
