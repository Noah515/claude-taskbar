//! Tray icon and menu: hook status, install/uninstall, Sounds, Start with Windows, Quit.
use crate::app::{log, Ctx};
use crate::hooks_ctl::{self, HooksState};
use crate::{autostart, model::Input};
use std::sync::Arc;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Wry};

#[derive(Clone)]
pub struct Tray { status: MenuItem<Wry>, install: MenuItem<Wry>, uninstall: MenuItem<Wry>, icon: tauri::tray::TrayIcon }

impl Tray {
    /// `note` (e.g. "Port 47800 busy: hooks inactive") replaces the hook status text when set.
    pub fn show(&self, hooks: &HooksState, note: Option<&str>) {
        let text = note.map(str::to_owned).unwrap_or_else(|| hooks.text());
        let _ = self.status.set_text(&text);
        let _ = self.icon.set_tooltip(Some(match hooks {
            HooksState::NotInstalled => format!("claude-taskbar: {text}. Right-click to install."),
            _ => format!("claude-taskbar: {text}"),
        }));
        let _ = self.install.set_text(if *hooks == HooksState::Outdated { "Repair Claude Code hooks" } else { "Install Claude Code hooks" });
        let _ = self.install.set_enabled(*hooks != HooksState::Installed);
        let _ = self.uninstall.set_enabled(*hooks != HooksState::NotInstalled);
    }
}

pub fn init(app: &AppHandle, ctx: Arc<Ctx>, hooks: HooksState, note: Option<String>) -> tauri::Result<Tray> {
    let status = MenuItem::with_id(app, "status", "", false, None::<&str>)?;
    let install = MenuItem::with_id(app, "install", "Install Claude Code hooks", true, None::<&str>)?;
    let uninstall = MenuItem::with_id(app, "uninstall", "Uninstall hooks", true, None::<&str>)?;
    let sounds = CheckMenuItem::with_id(app, "sounds", "Sounds", true, ctx.cfg.lock().unwrap().sounds, None::<&str>)?;
    let auto = CheckMenuItem::with_id(app, "autostart", "Start with Windows", true, autostart::is_enabled(), None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&status, &sep, &install, &uninstall, &sep, &sounds, &auto, &sep, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main").menu(&menu).show_menu_on_left_click(true);
    if let Some(i) = app.default_window_icon() { builder = builder.icon(i.clone()); }
    let icon = builder.build(app)?;
    let tray = Tray { status, install, uninstall, icon };
    tray.show(&hooks, note.as_deref());

    let t = tray.clone();
    let (sounds2, auto2) = (sounds.clone(), auto.clone());
    app.on_menu_event(move |app, ev| match ev.id().as_ref() {
        "install" | "uninstall" => {
            let mut cfg = ctx.cfg.lock().unwrap();
            let path = hooks_ctl::settings_path();
            let installing = ev.id().as_ref() == "install";
            let res = if installing { hooks_ctl::install(&path, &mut cfg) } else { hooks_ctl::uninstall(&path, &mut cfg) };
            let st = match res {
                Ok(r) => { log(&format!("{} hooks: changed={} backup={:?}", if installing { "installed" } else { "removed" }, r.changed, r.backup)); if installing { HooksState::Installed } else { HooksState::NotInstalled } }
                Err(e) => { log(&format!("hook setup failed: {e}")); HooksState::Failed(e.to_string()) }
            };
            t.show(&st, ctx.note.lock().unwrap().as_deref());
        }
        "sounds" => {
            let on = sounds2.is_checked().unwrap_or(true);
            let mut cfg = ctx.cfg.lock().unwrap();
            cfg.sounds = on;
            let _ = crate::config::save(&cfg);
            let _ = ctx.tx.send(Input::Sounds(on));
        }
        "autostart" => {
            let want = auto2.is_checked().unwrap_or(false);
            if let Err(e) = autostart::set(want) { log(&format!("autostart: {e}")); let _ = auto2.set_checked(!want); }
        }
        "quit" => app.exit(0),
        _ => {}
    });
    Ok(tray)
}
