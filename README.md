# claude-taskbar

A small Windows 11 widget that sits on the empty left side of your taskbar and tells you what your Claude Code sessions are doing, so you can stop alt-tabbing between terminals.

![claude-taskbar on the taskbar](design/readme/hero.gif)

Each session gets its own **Pip**, a little pixel character with its own accessory (cap, headphones, glasses...). Pip types when Claude edits, searches when it reads or greps, runs when it uses the shell, and falls asleep when the work is done.

## What you get

- **Usage meter.** Your 5-hour plan usage and the reset countdown, straight on the taskbar, with a tick marking where an even burn would be. The weekly figure is in the tooltip. If usage can't be read, it says "usage unavailable" and everything else keeps working.
- **Pips that overheat.** As your plan nears its limit every Pip turns redder, starts sweating, and pants at 97%.

  ![heat steps](design/readme/heat.png)
- **Permission alerts.** When a session needs you, its Pip turns amber and waves, with an optional chime and a Windows toast. Click a Pip and that session's terminal comes to the front; click again to minimize it. The widget never approves anything for you.
- **A sprite per session, a mini per subagent.** Up to 5 sessions are shown, then a "+N" chip. Minis appear when a subagent starts and vanish when it finishes.
- **Context backpack.** Pip carries a pack that fills up with the session's context window, so you can see a compaction coming.
- **Burn flame.** The session eating most of your last hour gets a small blue flame.
- **Hover card.** Project, current tool and file or command, elapsed time, subagents, context %, cache hit rate, share of your last hour, tokens and estimated cost.

  ![hover card](design/readme/card.png)
- **Stats popover.** Click the meter for Today (sessions, tokens, estimated cost, streak) and This week (your 7-day limit, tokens per day, week total).

  ![stats popover](design/readme/stats.png)
- **Done toast and chime** when a session finishes.
- **Settings.** Right-click the widget (or use the tray menu): sounds and toasts per event, the usage warning level, start with Windows, and hook install/repair.

  ![settings](design/readme/settings.png)

## Requirements

- Windows 11 with the taskbar centered (the widget uses the free space on the left)
- Claude Code 2.1 or newer
- To build: Rust (stable, MSVC toolchain with the Visual Studio Build Tools) and Node 24

## Build

```powershell
powershell -File scripts\build.ps1
```

This installs the UI dependencies, builds the UI and then the release exe at `src-tauri\target\release\claude-taskbar.exe`. It is a single file with everything embedded. To install it, copy it somewhere permanent (for example `%LOCALAPPDATA%\Programs\claude-taskbar\`), run it, turn on **Start with Windows** in Settings, and install the hooks from that copy so they point at it.

## Install and uninstall the hooks

The widget learns about your sessions through Claude Code hooks. Either use Settings (**Install** / **Uninstall**) or run:

```powershell
claude-taskbar.exe --install-hooks
claude-taskbar.exe --uninstall-hooks
```

Before touching `~/.claude/settings.json` the installer checks that it parses, writes a timestamped backup next to it (`settings.json.claude-taskbar.bak.<timestamp>`), merges in its own entries without changing any other setting or hook, re-reads the result to verify it, and then swaps it in. If the file isn't valid JSON it stops and changes nothing. Uninstall removes only the entries it added, so edits you made since are kept.

With the widget closed, the hooks do nothing: connection refused, Claude Code carries on without delay.

## How it works

Claude Code hooks post small JSON events to `127.0.0.1` (default port 47800, with a per-install token). The widget keeps one state per session and subagent and draws it. Needs-permission beats everything else; a session that goes quiet is shown as stale, and a closed terminal removes its sprite.

Usage comes from the same endpoint Claude Code's `/usage` reads, using the local credentials in `~/.claude/.credentials.json`. It is polled slowly and backs off when rate limited.

Stats are computed from your local transcripts in `~/.claude/projects`, de-duplicated per API response. Cost is an **estimate** (API-equivalent prices from a bundled table), not what you were billed.

## Privacy

- The only network traffic is to `api.anthropic.com` for the usage numbers.
- Only the access token and its expiry are read from the credentials file. The token is sent only to Anthropic, never logged or stored.
- Transcripts are read locally for counts and timestamps; their content is not kept.
- The hook server listens on localhost only.

## Known limits

- Windows Terminal tabs share one window, so clicking a sprite focuses or minimizes the whole window, not the exact tab.
- Memory is WebView2-bound: about 65-90 MB private working set in normal use, with rare spikes to about 108 MB.
- Toasts need Windows notifications to be on. The widget works without them.
- The light taskbar theme is only partly verified.
- Sessions in the Claude desktop app's Code tab show up too; clicking focuses the app window, not the specific chat. Regular (non-Code) chats only count toward the usage meter.
- Full-screen apps hide the widget; it comes back afterwards.
- Single monitor only: the primary taskbar.
- Sessions that were already running when the widget started appear on their next event. Clicking them still works: the widget finds the Claude process by the folder the session was launched in, unless two such sessions share that folder.

### Shortcuts taken in the code

Deliberate simplifications, each marked `shortcut:` in the source:

- `src-tauri/src/config.rs` - non-Windows builds only run unit tests, so a time-derived token is enough there.
- `src-tauri/src/hook_cli.rs` - two pre-existing sessions launched in the same folder can't be told apart for click-to-focus.
- `src-tauri/src/installer.rs` - a hooks array or `hooks` object that was already empty before our install is dropped too on uninstall.
- `src-tauri/src/reducer.rs` - events from an unknown subagent only create it when they are activity, so amber is never missed.
- `src-tauri/src/stats.rs` - transcripts don't say whether a model has the 1M context window, so a session seen above 200k is assumed to.
- `src-tauri/src/usage.rs` - no extra usage poll right after a done notification; the regular cadence covers it.
- `ui/src/layout.ts` - below one slot the layout stops and overflows; Rust clamps the strip width anyway.
