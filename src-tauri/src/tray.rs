//! Tray icon and menu: hook status, install/uninstall, Settings, Quit.
use crate::app::Ctx;
use crate::hooks_ctl::HooksState;
use crate::window;
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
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
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&status, &sep, &install, &uninstall, &sep, &settings, &sep, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main").menu(&menu).show_menu_on_left_click(true);
    if let Some(i) = app.default_window_icon() { builder = builder.icon(i.clone()); }
    let icon = builder.build(app)?;
    let tray = Tray { status, install, uninstall, icon };
    tray.show(&hooks, note.as_deref());

    app.on_menu_event(move |app, ev| match ev.id().as_ref() {
        "install" | "uninstall" => { crate::app::change_hooks(&ctx, ev.id().as_ref() == "install"); }
        "settings" => window::open_settings(app),
        "quit" => app.exit(0),
        _ => {}
    });
    Ok(tray)
}
