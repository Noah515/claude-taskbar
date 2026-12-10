#![cfg_attr(windows, windows_subsystem = "windows")]
// `--hook` must return before any Tauri/WebView init so hook runs stay fast.
fn main() {
    if std::env::args().any(|a| a == "--hook") {
        claude_taskbar::hook_cli::run();
        return;
    }
    claude_taskbar::app::run();
}
