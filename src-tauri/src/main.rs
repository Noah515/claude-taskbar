#![cfg_attr(windows, windows_subsystem = "windows")]
// `--hook` must return before any Tauri/WebView init so hook runs stay fast.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--hook") {
        claude_taskbar::hook_cli::run();
        return;
    }
    if args.iter().any(|a| a == "--install-hooks" || a == "--uninstall-hooks") {
        std::process::exit(claude_taskbar::hooks_ctl::cli(&args));
    }
    claude_taskbar::app::run();
}
