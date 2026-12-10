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

/// Missing or unreadable file => defaults; a missing/invalid token is generated and saved.
pub fn load() -> Config {
    let mut c: Config = std::fs::read(dir().join("config.json")).ok()
        .and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let valid = c.token.len() == 32 && c.token.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !valid {
        c.token = random_hex32();
        let _ = save(&c);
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
    #[test] fn defaults_fill_missing_keys() {
        let c: Config = serde_json::from_str(r#"{"sounds":false}"#).unwrap();
        assert_eq!((c.port, c.sounds, c.first_run_done), (47800, false, false));
    }
}
