//! Installing and removing the widget's Claude Code hooks on the user's behalf.
//! Nothing here runs on its own: the first write to the real settings.json only happens after the
//! user picks "Install Claude Code hooks" (tray) or runs `claude-taskbar.exe --install-hooks`.
use crate::config::{self, Config};
use crate::installer::{self, InstallError, InstallPlan, InstallStatus, Report};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub enum HooksState { Installed, NotInstalled, Outdated, Failed(String) }

impl HooksState {
    pub fn text(&self) -> String {
        match self {
            Self::Installed => "Hooks installed".into(),
            Self::NotInstalled => "Hooks not installed".into(),
            Self::Outdated => "Hooks out of date".into(),
            Self::Failed(e) => format!("Setup failed: {e}"),
        }
    }
}

/// %USERPROFILE%\.claude\settings.json; CLAUDE_TASKBAR_SETTINGS overrides it (tests, dry runs).
pub fn settings_path() -> PathBuf {
    if let Some(p) = std::env::var_os("CLAUDE_TASKBAR_SETTINGS") { return p.into(); }
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".claude").join("settings.json")
}

pub fn plan(cfg: &Config) -> InstallPlan {
    InstallPlan { port: cfg.port, token: cfg.token.clone(), exe: std::env::current_exe().unwrap_or_default() }
}

pub fn state(settings: &Path, plan: &InstallPlan) -> HooksState {
    match installer::status(settings, plan) {
        Ok(InstallStatus::Installed) => HooksState::Installed,
        Ok(InstallStatus::NotInstalled) => HooksState::NotInstalled,
        Ok(_) => HooksState::Outdated,
        Err(e) => HooksState::Failed(e.to_string()),
    }
}

/// Explicit user action. Remembers the approval so later launches may repair stale entries.
pub fn install(settings: &Path, cfg: &mut Config) -> Result<Report, InstallError> {
    let r = installer::install(settings, &plan(cfg))?;
    cfg.first_run_done = true;
    let _ = config::save(cfg);
    Ok(r)
}

pub fn uninstall(settings: &Path, cfg: &mut Config) -> Result<Report, InstallError> {
    let r = installer::uninstall(settings)?;
    cfg.first_run_done = false;
    let _ = config::save(cfg);
    Ok(r)
}

/// At startup: if the user approved the hooks before but port/token/exe changed, repair them.
/// Never installs from scratch (that needs the explicit action above).
pub fn repair_if_approved(settings: &Path, cfg: &Config) -> Option<Result<Report, InstallError>> {
    if !cfg.first_run_done { return None; }
    let p = plan(cfg);
    match installer::status(settings, &p) {
        Ok(InstallStatus::PortOrTokenStale | InstallStatus::Partial(_)) => Some(installer::install(settings, &p)),
        _ => None,
    }
}

/// `--install-hooks` / `--uninstall-hooks`: scriptable, and usable when the widget cannot start.
pub fn cli(args: &[String]) -> i32 {
    unsafe { crate::win32::AttachConsole(0xFFFF_FFFF); } // print into the parent console, if any
    let mut cfg = config::load();
    let path = settings_path();
    let res = if args.iter().any(|a| a == "--install-hooks") { install(&path, &mut cfg) } else { uninstall(&path, &mut cfg) };
    match res {
        Ok(r) => { println!("ok: changed={} backup={:?} file={}", r.changed, r.backup, path.display()); 0 }
        Err(e) => { println!("failed: {e} (file untouched: {})", path.display()); 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ct-hooks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("settings.json")
    }
    fn cfg(token: &str) -> Config { Config { port: 47800, token: token.into(), sounds: true, first_run_done: false } }
    const T1: &str = "11111111111111111111111111111111";
    const T2: &str = "22222222222222222222222222222222";

    #[test] fn install_needs_the_explicit_call_and_uninstall_restores() {
        let p = tmp("flow");
        let original = r#"{"theme":"dark","hooks":{"Stop":[{"hooks":[{"type":"command","command":"echo hi"}]}]}}"#;
        std::fs::write(&p, original).unwrap();
        let mut c = cfg(T1);
        assert_eq!(state(&p, &plan(&c)), HooksState::NotInstalled);
        assert!(repair_if_approved(&p, &c).is_none(), "never installs on its own");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), original, "untouched");
        std::env::set_var("CLAUDE_TASKBAR_DIR", p.parent().unwrap()); // keep config.json in the temp dir
        install(&p, &mut c).unwrap();
        assert!(c.first_run_done);
        assert_eq!(state(&p, &plan(&c)), HooksState::Installed);
        uninstall(&p, &mut c).unwrap();
        assert!(!c.first_run_done);
        let a: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let b: serde_json::Value = serde_json::from_str(original).unwrap();
        assert_eq!(a, b, "uninstall leaves the user's settings as they were");
    }

    #[test] fn repair_only_after_approval_and_only_when_stale() {
        let p = tmp("repair");
        std::fs::write(&p, "{}").unwrap();
        std::env::set_var("CLAUDE_TASKBAR_DIR", p.parent().unwrap());
        let mut c = cfg(T1);
        install(&p, &mut c).unwrap();
        assert!(repair_if_approved(&p, &c).is_none(), "up to date: nothing to do");
        let mut moved = cfg(T2);
        moved.first_run_done = true;
        assert_eq!(state(&p, &plan(&moved)), HooksState::Outdated);
        assert!(repair_if_approved(&p, &moved).unwrap().unwrap().changed);
        assert_eq!(state(&p, &plan(&moved)), HooksState::Installed);
        moved.first_run_done = false; // user uninstalled: stale entries are left alone
        let mut other = cfg(T1);
        other.first_run_done = false;
        assert!(repair_if_approved(&p, &other).is_none());
    }

    #[test] fn broken_settings_reports_failure_and_stays_untouched() {
        let p = tmp("broken");
        std::fs::write(&p, "{ not json").unwrap();
        let c = cfg(T1);
        assert!(matches!(state(&p, &plan(&c)), HooksState::Failed(_)));
        std::env::set_var("CLAUDE_TASKBAR_DIR", p.parent().unwrap());
        let mut c = c;
        assert!(install(&p, &mut c).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{ not json");
        assert!(!c.first_run_done);
    }
}
