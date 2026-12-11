//! Types shared by reducer/core/server/hook_cli. Views serialize camelCase to match ui/src/contract.ts.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AgentState { Typing, Searching, Running, Thinking, NeedsPermission, Done, Asleep, Stale, Error }

impl AgentState {
    pub fn is_working(self) -> bool {
        matches!(self, Self::Typing | Self::Searching | Self::Running | Self::Thinking)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HookName {
    SessionStart, UserPromptSubmit, PreToolUse, PostToolUse, PostToolUseFailure, PermissionRequest,
    PermissionDenied, Notification, SubagentStart, SubagentStop, Stop, StopFailure, SessionEnd,
}

impl HookName {
    fn from_str(s: &str) -> Option<Self> {
        use HookName::*;
        Some(match s {
            "SessionStart" => SessionStart, "UserPromptSubmit" => UserPromptSubmit,
            "PreToolUse" => PreToolUse, "PostToolUse" => PostToolUse,
            "PostToolUseFailure" => PostToolUseFailure, "PermissionRequest" => PermissionRequest,
            "PermissionDenied" => PermissionDenied, "Notification" => Notification,
            "SubagentStart" => SubagentStart, "SubagentStop" => SubagentStop, "Stop" => Stop,
            "StopFailure" => StopFailure, "SessionEnd" => SessionEnd,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct WidgetInfo {
    pub claude_pid: Option<u32>,
    pub claude_created_ms: Option<u64>,
    pub window_pid: Option<u32>,
    pub hwnd: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Hook {
    pub event: HookName,
    pub session_id: String,
    pub agent_id: Option<String>,
    pub agent_type: Option<String>,
    pub cwd: Option<String>,
    pub transcript_path: Option<String>,
    pub tool_name: Option<String>,
    pub tool_use_id: Option<String>,
    pub tool_input: Option<Value>,
    pub notification_type: Option<String>,
    pub background_busy: bool,
    pub widget: Option<WidgetInfo>,
}

#[derive(Debug, PartialEq)]
pub struct ParseError(pub &'static str);
impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str(self.0) }
}

impl Hook {
    /// Err = malformed (HTTP 400); Ok(None) = valid but unknown event (ignored).
    pub fn parse(v: &Value) -> Result<Option<Hook>, ParseError> {
        let o = v.as_object().ok_or(ParseError("not an object"))?;
        let s = |k: &str| o.get(k).and_then(Value::as_str).map(str::to_owned);
        let name = s("hook_event_name").ok_or(ParseError("no hook_event_name"))?;
        let session_id = s("session_id").filter(|x| !x.is_empty()).ok_or(ParseError("no session_id"))?;
        let Some(event) = HookName::from_str(&name) else { return Ok(None) };
        let busy = |k: &str| o.get(k).and_then(Value::as_array).is_some_and(|a| !a.is_empty());
        Ok(Some(Hook {
            event, session_id,
            agent_id: s("agent_id"), agent_type: s("agent_type"), cwd: s("cwd"),
            transcript_path: s("transcript_path"), tool_name: s("tool_name"),
            tool_use_id: s("tool_use_id"), tool_input: o.get("tool_input").cloned(),
            notification_type: s("notification_type"),
            background_busy: busy("background_tasks") || busy("session_crons"),
            widget: o.get("widget").and_then(|w| serde_json::from_value(w.clone()).ok()),
        }))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolView { pub name: String, pub target: Option<String> }

#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub tool_name: Option<String>,
    pub tool_use_id: Option<String>,
    pub input: Option<Value>,
    pub notified: bool,
    pub needs_input: bool,
    /// when the prompt appeared (ms), to tell a later interrupt marker from an old one
    pub since_ms: u64,
    /// grace period: until this time a PermissionRequest stays invisible (auto-mode classifiers approve within seconds)
    pub due_ms: Option<u64>,
}

/// Focus info remembered across widget restarts (winstore.rs).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedWindow { pub session_id: String, pub claude_pid: u32, pub claude_created_ms: u64, pub window_pid: u32, pub hwnd: i64 }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowRef { pub pid: u32, pub hwnd: i64 }

#[derive(Clone, Debug)]
pub struct OpenTool { pub id: String, pub bash: bool }

#[derive(Clone, Debug)]
pub struct Subagent {
    pub id: String, pub agent_type: String, pub state: AgentState, pub tool: Option<ToolView>,
    pub started_ms: u64, pub last_event_ms: u64, pub pending: Option<Pending>,
    pub label: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub id: String, pub project: String, pub cwd: String, pub own: AgentState,
    pub pid: Option<u32>, pub created_ms: Option<u64>, pub window: Option<WindowRef>,
    pub adopted: bool, pub started_ms: u64, pub turn_started_ms: Option<u64>, pub last_event_ms: u64,
    pub transcript_path: Option<String>, pub tool: Option<ToolView>,
    pub open_tools: Vec<OpenTool>, pub pending: Option<Pending>,
    pub subagents: Vec<Subagent>, pub done_at_ms: Option<u64>, pub error_at_ms: Option<u64>,
    pub metrics: Option<SessionMetrics>,
    /// (subagent_type, description) from the parent's spawn calls, waiting for their SubagentStart (FIFO)
    pub spawn_queue: Vec<(String, String)>,
}

impl Session {
    pub fn open_bash(&self) -> bool { self.open_tools.iter().any(|t| t.bash) }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UsageStatus { Ok, Stale, Unavailable }

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UsageReason { NoToken, Expired, RateLimited, Network, BadResponse }

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow { pub pct: u8, pub precise: f64, pub resets_at_ms: Option<u64> }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageView {
    pub status: UsageStatus, pub reason: Option<UsageReason>,
    pub five_hour: Option<UsageWindow>, pub seven_day: Option<UsageWindow>,
    pub fetched_at_ms: Option<u64>, pub next_poll_at_ms: Option<u64>,
    /// when the 5-hour window is expected to hit 100% at the recent pace; None when flat or it resets first
    #[serde(default)]
    pub five_hour_full_at_ms: Option<u64>,
}

impl Default for UsageView {
    fn default() -> Self {
        UsageView { status: UsageStatus::Unavailable, reason: None, five_hour: None, seven_day: None,
            fetched_at_ms: None, next_poll_at_ms: None, five_hour_full_at_ms: None }
    }
}

pub struct State {
    pub sessions: Vec<Session>, pub usage: UsageView, pub sweat: bool, pub prefs: Prefs,
    /// loaded from windows.json, waiting for their session to send an event
    pub saved: Vec<SavedWindow>,
    /// (session_id, ended_at_ms): late events for these are ignored for a minute
    pub ended: Vec<(String, u64)>,
    /// the 5-hour window being watched: (resets_at_ms, already warned at 80%)
    pub usage_alert: Option<(Option<u64>, bool)>,
}
impl Default for State {
    fn default() -> Self { State { sessions: vec![], usage: UsageView::default(), sweat: false, prefs: Prefs::default(), saved: vec![], ended: vec![], usage_alert: None } }
}

#[derive(Default, Clone, Debug)]
pub struct SessionFacts {
    pub pid_alive: Option<bool>, pub transcript_mtime_ms: Option<u64>,
    /// timestamp of the newest "[Request interrupted by user...]" row in the transcript tail (only probed while amber)
    pub interrupted_at_ms: Option<u64>,
    /// transcript-derived numbers (refreshed at most every 30 s)
    pub metrics: Option<SessionMetrics>,
}

/// Per-session numbers read from the transcripts (stats.rs).
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct SessionMetrics { pub context_pct: Option<u8>, pub cache_hit_pct: Option<u8>, pub burn_tokens: u64 }
#[derive(Default, Clone, Debug)]
pub struct Facts { pub sessions: HashMap<String, SessionFacts> }

pub enum Input { Hook(Hook), Tick(Facts), UsageChanged(UsageView), Prefs(Prefs), Sounds(bool) /* legacy: both sound flags; the tray/app callers move to Prefs */, Refresh /* env changed: re-emit */ }

/// Settings the core needs (the rest of Settings lives in config.json and the shell).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Prefs {
    pub sounds_permission: bool, pub sounds_done: bool,
    pub toast_permission: bool, pub toast_done: bool, pub toast_usage: bool,
    /// five-hour warning threshold, 50..=95
    pub usage_warn_pct: u8,
}
impl Default for Prefs {
    fn default() -> Self { Prefs { sounds_permission: true, sounds_done: true, toast_permission: true, toast_done: true, toast_usage: true, usage_warn_pct: 80 } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotifyKind { Permission, NeedsInput, Done, UsageWarn, UsageReset }

#[derive(Clone, PartialEq, Debug)]
pub struct Notify {
    pub kind: NotifyKind, pub session_id: String, pub title: String, pub body: String, pub turn_ms: u64,
    /// true when raised by a subagent (Done is never raised for those).
    pub subagent: bool,
    /// final decisions from the Prefs at the time of the event (the reducer drops the effect when both are false)
    pub toast: bool,
    pub sounds: bool,
    /// the session's window, for the foreground check
    pub hwnd: Option<i64>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Effect { Changed, Notify(Notify) }

// ---- views (serialize == ui/src/contract.ts) ----

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme { Dark, Light }

#[derive(Clone, Debug)]
pub struct SnapshotEnv { pub theme: Theme, pub visible: bool, pub budget_px: u32, pub dpr: f32 }
impl Default for SnapshotEnv {
    fn default() -> Self { SnapshotEnv { theme: Theme::Dark, visible: true, budget_px: 440, dpr: 1.0 } }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentView {
    pub id: String, #[serde(rename = "type")] pub kind: String, pub state: AgentState,
    pub tool: Option<ToolView>, pub started_at_ms: u64,
    /// the task description the parent gave this subagent
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingView { pub tool_name: Option<String>, pub target: Option<String> }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub id: String, pub project: String, pub cwd: String, pub state: AgentState,
    pub own_state: AgentState, pub child_needs_you: bool, pub needs_input: bool,
    pub tool: Option<ToolView>, pub pending: Option<PendingView>,
    pub started_at_ms: u64, pub turn_started_at_ms: Option<u64>, pub last_event_at_ms: u64,
    pub adopted: bool, pub can_focus: bool, pub context_pct: Option<u8>,
    /// share (0..1) of all live sessions' tokens over the last 60 min; None when there are none
    pub burn_share: Option<f64>, pub burn_hot: bool,
    pub cache_hit_pct: Option<u8>,
    pub subagents: Vec<SubagentView>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub v: u8, pub seq: u64, pub sessions: Vec<SessionView>, pub usage: UsageView,
    pub sweat: bool, pub sounds: bool, pub theme: Theme, pub visible: bool,
    pub budget_px: u32, pub dpr: f32,
}
