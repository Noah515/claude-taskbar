//! Pure state machine: reduce(State, Input) -> Effects. No I/O.
use crate::model::*;
use serde_json::Value;
use AgentState::*;
use HookName as H;

const STALE_MS: u64 = 120_000;
const STALE_BASH_MS: u64 = 600_000;
const DONE_HOLD_MS: u64 = 10_000;
const SUB_QUIET_MS: u64 = 5 * 60_000;
const ADOPTED_STALE_MS: u64 = 30 * 60_000;
const SWEAT_FRESH_MS: u64 = 15 * 60_000;
const ENDED_MEMORY_MS: u64 = 60_000;
pub const PERMISSION_GRACE_MS: u64 = 2_500;

pub fn category(tool: &str) -> AgentState {
    match tool {
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => Typing,
        "Grep" | "Glob" | "Read" | "LS" | "WebSearch" | "WebFetch" => Searching,
        "Bash" | "PowerShell" => Running,
        _ => Thinking,
    }
}

pub fn target(input: &Option<Value>) -> Option<String> {
    let o = input.as_ref()?.as_object()?;
    for k in ["file_path", "command", "pattern", "url", "query", "description"] {
        if let Some(s) = o.get(k).and_then(Value::as_str) {
            return Some(if k == "command" { s.chars().take(80).collect() } else { s.to_owned() });
        }
    }
    None
}

fn project_of(cwd: &str) -> String {
    cwd.split(['\\', '/']).filter(|p| !p.is_empty()).next_back().unwrap_or("session").to_owned()
}

fn fmt_dur(ms: u64) -> String {
    let s = ms / 1000;
    match (s / 3600, s / 60 % 60, s % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m {s}s"),
        (h, m, _) => format!("{h}h {m}m"),
    }
}

struct Slot<'a> {
    state: &'a mut AgentState,
    tool: &'a mut Option<ToolView>,
    pending: &'a mut Option<Pending>,
}

fn pending_matches(p: &Pending, h: &Hook) -> bool {
    if p.needs_input { return true; }
    let Some(pn) = &p.tool_name else { return true };
    if let (Some(a), Some(b)) = (&p.tool_use_id, &h.tool_use_id) { return a == b; }
    h.tool_name.as_ref() == Some(pn)
        && (p.input.is_none() || h.tool_input.is_none() || p.input == h.tool_input)
}

/// Tool/permission/notification rules shared by a session's own agent and its subagents.
fn agent_event(h: &Hook, slot: Slot, open: &mut Vec<OpenTool>, now: u64) -> Option<NotifyKind> {
    match h.event {
        H::PreToolUse => {
            let name = h.tool_name.clone().unwrap_or_default();
            let cat = category(&name);
            if let Some(id) = &h.tool_use_id {
                if !open.iter().any(|t| &t.id == id) {
                    open.push(OpenTool { id: id.clone(), bash: cat == Running });
                }
            }
            *slot.tool = Some(ToolView { name, target: target(&h.tool_input) });
            if slot.pending.as_ref().is_none_or(|p| p.due_ms.is_some()) { *slot.state = cat; }
            None
        }
        H::PermissionRequest => {
            let new = Pending { tool_name: h.tool_name.clone(), tool_use_id: h.tool_use_id.clone(),
                input: h.tool_input.clone(), notified: true, needs_input: false, since_ms: now, due_ms: None };
            match slot.pending {
                Some(p) if p.tool_name.is_none() && !p.needs_input => { *p = new; None } // fills a Notification-made stub
                Some(p) if p.tool_name == new.tool_name && p.input == new.input => None,
                Some(_) => { *slot.pending = Some(new); *slot.state = NeedsPermission; Some(NotifyKind::Permission) }
                // first request: stays invisible until promote() finds it still unresolved after the grace period
                None => { *slot.pending = Some(Pending { due_ms: Some(now + PERMISSION_GRACE_MS), ..new }); None }
            }
        }
        H::PostToolUse | H::PostToolUseFailure | H::PermissionDenied => {
            if let Some(id) = &h.tool_use_id { open.retain(|t| &t.id != id); }
            let clear = match slot.pending { Some(p) => pending_matches(p, h), None => true };
            if clear {
                *slot.pending = None;
                *slot.state = Thinking;
                *slot.tool = None;
            }
            None
        }
        H::Notification => {
            let blank = || Pending { tool_name: None, tool_use_id: None, input: None, notified: true, needs_input: false, since_ms: now, due_ms: None };
            match h.notification_type.as_deref() {
                Some("permission_prompt") if slot.pending.is_none() => {
                    *slot.pending = Some(blank());
                    *slot.state = NeedsPermission;
                    Some(NotifyKind::Permission)
                }
                Some("elicitation_dialog" | "agent_needs_input") => {
                    let p = slot.pending.get_or_insert_with(blank);
                    let first = !p.needs_input;
                    p.needs_input = true;
                    *slot.state = NeedsPermission;
                    first.then_some(NotifyKind::NeedsInput)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// An adopted session (the widget restarted under it) gets its saved window back, but only while the saved
/// process is still the same one: a reused pid must not hand out someone else's window.
fn restore_window(saved: &mut Vec<SavedWindow>, s: &mut Session) {
    let Some(i) = saved.iter().position(|w| w.session_id == s.id) else { return };
    let w = saved.remove(i);
    if !crate::winstore::still_valid(&w) { return; }
    s.pid = Some(w.claude_pid); s.created_ms = Some(w.claude_created_ms);
    s.window = Some(WindowRef { pid: w.window_pid, hwnd: w.hwnd });
}

fn new_session(h: &Hook, now: u64, adopted: bool) -> Session {
    let cwd = h.cwd.clone().unwrap_or_default();
    Session { id: h.session_id.clone(), project: project_of(&cwd), cwd, own: Asleep, pid: None,
        created_ms: None, window: None, adopted, started_ms: now, turn_started_ms: None,
        last_event_ms: now, transcript_path: None, tool: None, open_tools: vec![], pending: None,
        subagents: vec![], done_at_ms: None, error_at_ms: None, metrics: None, spawn_queue: vec![] }
}

fn notify_for(s: &Session, kind: NotifyKind, sub_idx: Option<usize>, sounds: bool) -> Notify {
    let pending = match sub_idx { Some(i) => s.subagents[i].pending.as_ref(), None => s.pending.as_ref() };
    let body = match kind {
        NotifyKind::Permission => match pending.and_then(|p| p.tool_name.as_ref().map(|n| (n, target(&p.input)))) {
            Some((n, Some(t))) => format!("Claude wants to run: {n} {t}"),
            Some((n, None)) => format!("Claude wants to run: {n}"),
            None => "Claude needs your permission".into(),
        },
        NotifyKind::NeedsInput => "Claude has a question".into(),
        _ => String::new(),
    };
    Notify { kind, session_id: s.id.clone(), title: format!("{} needs you", s.project), body,
        turn_ms: 0, subagent: sub_idx.is_some(), toast: true, sounds, hwnd: s.window.map(|w| w.hwnd) }
}

/// A session we never saw start is only adopted by events that show it is alive and mid-work.
fn adopts(h: &Hook) -> bool {
    match h.event {
        H::UserPromptSubmit | H::PreToolUse | H::PostToolUse | H::PostToolUseFailure | H::PermissionRequest
        | H::PermissionDenied | H::SubagentStart => true,
        H::Notification => matches!(h.notification_type.as_deref(), Some("permission_prompt" | "elicitation_dialog" | "agent_needs_input")),
        _ => false,
    }
}

fn hook(st: &mut State, h: Hook, now: u64) -> Vec<Effect> {
    st.ended.retain(|(_, t)| now.saturating_sub(*t) < ENDED_MEMORY_MS);
    if h.event == H::SessionEnd {
        let n = st.sessions.len();
        st.sessions.retain(|s| s.id != h.session_id);
        st.ended.push((h.session_id.clone(), now));
        st.saved.retain(|w| w.session_id != h.session_id);
        return if st.sessions.len() != n { vec![Effect::Changed] } else { vec![] };
    }
    if h.event == H::SessionStart {
        st.ended.retain(|(id, _)| *id != h.session_id);
    } else if st.ended.iter().any(|(id, _)| *id == h.session_id) {
        return vec![]; // late event from a session that already ended
    }
    let sounds = true; // final value is applied by gate() in reduce()
    let idx = match st.sessions.iter().position(|s| s.id == h.session_id) {
        Some(i) => i,
        None if h.event != H::SessionStart && !adopts(&h) => return vec![],
        None => { st.sessions.push(new_session(&h, now, h.event != H::SessionStart)); st.sessions.len() - 1 }
    };
    let s = &mut st.sessions[idx];
    if s.adopted && s.window.is_none() && h.event != H::SessionStart { restore_window(&mut st.saved, s); }
    s.last_event_ms = now;
    if let Some(c) = h.cwd.as_ref().filter(|c| !c.is_empty()) { s.cwd = c.clone(); s.project = project_of(c); }
    if h.transcript_path.is_some() { s.transcript_path = h.transcript_path.clone(); }
    let mut fx = vec![Effect::Changed];

    if h.event == H::PreToolUse && h.agent_id.is_none() && matches!(h.tool_name.as_deref(), Some("Agent" | "Task")) {
        let i = h.tool_input.as_ref();
        let get = |k| i.and_then(|v| v[k].as_str()).unwrap_or_default().trim().to_owned();
        let desc = get("description");
        if !desc.is_empty() {
            if s.spawn_queue.len() >= 16 { s.spawn_queue.remove(0); }
            s.spawn_queue.push((get("subagent_type"), desc));
        }
    }

    match h.event {
        H::SessionStart => {
            s.own = Asleep; s.adopted = false; s.turn_started_ms = None; s.tool = None;
            s.subagents.clear(); s.spawn_queue.clear(); s.pending = None; s.open_tools.clear();
            s.done_at_ms = None; s.error_at_ms = None;
            let w = h.widget.clone().unwrap_or_default();
            s.pid = w.claude_pid; s.created_ms = w.claude_created_ms;
            s.window = w.window_pid.zip(w.hwnd).map(|(pid, hwnd)| WindowRef { pid, hwnd });
        }
        H::UserPromptSubmit => {
            s.own = Thinking; s.turn_started_ms = Some(now); s.pending = None; s.tool = None;
            s.open_tools.clear(); s.done_at_ms = None; s.error_at_ms = None;
        }
        H::SubagentStart => if let Some(id) = &h.agent_id {
            if !s.subagents.iter().any(|a| &a.id == id) {
                let ty = h.agent_type.clone().unwrap_or_default();
                let q = &mut s.spawn_queue;
                let label = q.iter().position(|(t, _)| *t == ty).or(if q.is_empty() { None } else { Some(0) }).map(|i| q.remove(i).1);
                s.subagents.push(Subagent { id: id.clone(), agent_type: ty,
                    state: Thinking, tool: None, started_ms: now, last_event_ms: now, pending: None, label });
            }
        },
        H::SubagentStop => if let Some(id) = &h.agent_id { s.subagents.retain(|a| &a.id != id); },
        H::Stop => {
            s.pending = None; s.open_tools.clear(); s.tool = None;
            if h.background_busy { s.own = Thinking; } else {
                s.own = Done; s.done_at_ms = Some(now);
                let turn_ms = now.saturating_sub(s.turn_started_ms.unwrap_or(now));
                fx.push(Effect::Notify(Notify { kind: NotifyKind::Done, session_id: s.id.clone(),
                    title: format!("{} finished", s.project), body: format!("Took {}", fmt_dur(turn_ms)),
                    turn_ms, subagent: false, toast: true, sounds, hwnd: s.window.map(|w| w.hwnd) }));
            }
        }
        H::StopFailure => { s.own = Error; s.error_at_ms = Some(now); }
        H::Notification if h.notification_type.as_deref() == Some("idle_prompt") => {
            if s.own != NeedsPermission { s.own = Asleep; }
        }
        H::SessionEnd => unreachable!(),
        // tool / permission / notification events: own agent or a subagent
        _ => {
            let kind = match &h.agent_id {
                None => agent_event(&h, Slot { state: &mut s.own, tool: &mut s.tool, pending: &mut s.pending }, &mut s.open_tools, now)
                    .map(|k| (k, None)),
                Some(id) => {
                    let mut i = s.subagents.iter().position(|a| &a.id == id);
                    // shortcut: events of an unknown subagent only create it when they are activity, so amber is never missed
                    if i.is_none() && matches!(h.event, H::PreToolUse | H::PermissionRequest) {
                        s.subagents.push(Subagent { id: id.clone(), agent_type: h.agent_type.clone().unwrap_or_default(),
                            state: Thinking, tool: None, started_ms: now, last_event_ms: now, pending: None, label: None });
                        i = Some(s.subagents.len() - 1);
                    }
                    i.and_then(|i| {
                        let a = &mut s.subagents[i];
                        a.last_event_ms = now;
                        agent_event(&h, Slot { state: &mut a.state, tool: &mut a.tool, pending: &mut a.pending }, &mut s.open_tools, now)
                            .map(|k| (k, Some(i)))
                    })
                }
            };
            if let Some((k, sub)) = kind { fx.push(Effect::Notify(notify_for(s, k, sub, sounds))); }
        }
    }
    fx
}

fn tick(st: &mut State, f: Facts, now: u64) -> Vec<Effect> {
    let n0 = st.sessions.len();
    st.sessions.retain(|s| f.sessions.get(&s.id).and_then(|x| x.pid_alive) != Some(false));
    let mut changed = st.sessions.len() != n0;
    for s in &mut st.sessions {
        let mtime = f.sessions.get(&s.id).and_then(|x| x.transcript_mtime_ms).unwrap_or(0);
        if let Some(m) = f.sessions.get(&s.id).and_then(|x| x.metrics) {
            if s.metrics != Some(m) { s.metrics = Some(m); changed = true; }
        }
        if matches!(s.own, Done | Error)
            && now.saturating_sub(s.done_at_ms.or(s.error_at_ms).unwrap_or(now)) > DONE_HOLD_MS {
            s.own = Asleep; s.done_at_ms = None; s.error_at_ms = None; changed = true;
        }
        // Esc / "No" on a prompt: no hook fires, but the transcript gets an interrupt marker after the prompt appeared
        let interrupted = f.sessions.get(&s.id).and_then(|x| x.interrupted_at_ms);
        if let (Some(p), Some(t)) = (&s.pending, interrupted) {
            if s.own == NeedsPermission && t > p.since_ms {
                s.pending = None; s.own = Asleep; s.tool = None; changed = true;
            }
        }
        let limit = if s.open_bash() { STALE_BASH_MS } else { STALE_MS };
        if s.own.is_working() && now.saturating_sub(s.last_event_ms.max(mtime)) > limit { s.own = Stale; changed = true; }
        for a in &mut s.subagents {
            if a.state.is_working() && now.saturating_sub(a.last_event_ms) > limit { a.state = Stale; changed = true; }
        }
        if !s.own.is_working() {
            let n = s.subagents.len();
            s.subagents.retain(|a| now.saturating_sub(a.last_event_ms) <= SUB_QUIET_MS);
            changed |= s.subagents.len() != n;
        }
    }
    let n1 = st.sessions.len();
    st.sessions.retain(|s| !(s.adopted && s.pid.is_none() && s.own == Stale
        && now.saturating_sub(s.last_event_ms) > ADOPTED_STALE_MS));
    changed |= st.sessions.len() != n1;
    if changed { vec![Effect::Changed] } else { vec![] }
}

fn fmt_mins(ms: u64) -> String {
    let m = ms.div_ceil(60_000);
    if m >= 60 { format!("{}h {}m", m / 60, m % 60) } else { format!("{m} min") }
}

/// 80% warning and reset notice, once per 5-hour window. The reset notice only follows a window that warned.
fn usage_alerts(st: &mut State, u: &UsageView, now: u64, fx: &mut Vec<Effect>) {
    let Some(w) = u.five_hour else { return };
    let mk = |kind, title: &str, body: String| Effect::Notify(Notify { kind, session_id: String::new(), title: title.into(), body,
        turn_ms: 0, subagent: false, toast: true, sounds: true, hwnd: None });
    let (mut window, mut warned) = st.usage_alert.unwrap_or((w.resets_at_ms, false));
    let new_window = match (window, w.resets_at_ms) { (Some(a), Some(b)) => a.abs_diff(b) > 10 * 60_000, (a, b) => a != b };
    if new_window {
        if warned { fx.push(mk(NotifyKind::UsageReset, "5-hour limit reset", "Your usage window is fresh again".into())); }
        (window, warned) = (w.resets_at_ms, false);
    }
    if !warned && w.precise >= st.prefs.usage_warn_pct.clamp(50, 95) as f64 {
        warned = true;
        let tail = match (u.five_hour_full_at_ms, w.resets_at_ms) {
            (Some(t), _) => format!("At this pace it fills in {}", fmt_mins(t.saturating_sub(now))),
            (None, Some(r)) => format!("Resets in {}", fmt_mins(r.saturating_sub(now))),
            _ => String::new(),
        };
        fx.push(mk(NotifyKind::UsageWarn, &format!("5-hour limit at {}%", w.pct), tail));
    }
    st.usage_alert = Some((window, warned));
}

/// Earliest moment a hidden permission request becomes visible; the core loop wakes then.
pub fn next_deadline(st: &State) -> Option<u64> {
    st.sessions.iter().flat_map(|s| s.pending.iter().chain(s.subagents.iter().filter_map(|a| a.pending.as_ref())))
        .filter_map(|p| p.due_ms).min()
}

/// Hidden permission requests still unresolved after the grace period turn amber and notify, once.
fn promote(st: &mut State, now: u64, fx: &mut Vec<Effect>) {
    let sounds = true;
    for s in &mut st.sessions {
        let due = |p: &Option<Pending>| p.as_ref().is_some_and(|p| p.due_ms.is_some_and(|d| d <= now));
        if due(&s.pending) {
            s.pending.as_mut().unwrap().due_ms = None;
            s.own = NeedsPermission;
            fx.push(Effect::Changed);
            fx.push(Effect::Notify(notify_for(s, NotifyKind::Permission, None, sounds)));
        }
        for i in 0..s.subagents.len() {
            if due(&s.subagents[i].pending) {
                s.subagents[i].pending.as_mut().unwrap().due_ms = None;
                s.subagents[i].state = NeedsPermission;
                fx.push(Effect::Changed);
                fx.push(Effect::Notify(notify_for(s, NotifyKind::Permission, Some(i), sounds)));
            }
        }
    }
}

pub fn reduce(state: &mut State, input: Input, now_ms: u64) -> Vec<Effect> {
    let mut fx = reduce_input(state, input, now_ms);
    promote(state, now_ms, &mut fx);
    gate(&state.prefs, fx)
}

/// Applies the Prefs to every notification: final `toast` and `sounds`, dropped when neither is wanted.
fn gate(p: &Prefs, fx: Vec<Effect>) -> Vec<Effect> {
    fx.into_iter().filter_map(|e| match e {
        Effect::Notify(mut n) => {
            let (toast, sounds) = match n.kind {
                NotifyKind::Permission | NotifyKind::NeedsInput => (p.toast_permission, p.sounds_permission),
                NotifyKind::Done => (p.toast_done, p.sounds_done),
                NotifyKind::UsageWarn => (p.toast_usage, p.sounds_permission),
                NotifyKind::UsageReset => (p.toast_usage, p.sounds_done),
            };
            (toast || sounds).then(|| { n.toast = toast; n.sounds = sounds; Effect::Notify(n) })
        }
        e => Some(e),
    }).collect()
}

fn reduce_input(state: &mut State, input: Input, now_ms: u64) -> Vec<Effect> {
    match input {
        Input::Hook(h) => hook(state, h, now_ms),
        Input::Tick(f) => tick(state, f, now_ms),
        Input::UsageChanged(u) => {
            let mut fx = vec![Effect::Changed];
            usage_alerts(state, &u, now_ms, &mut fx);
            let fresh = u.fetched_at_ms.is_some_and(|t| now_ms.saturating_sub(t) < SWEAT_FRESH_MS);
            let top = [u.five_hour, u.seven_day].into_iter().flatten().map(|w| w.precise).fold(0.0, f64::max);
            if !fresh || top < 80.0 { state.sweat = false; } else if top >= 85.0 { state.sweat = true; }
            state.usage = u;
            fx
        }
        Input::Prefs(p) => { state.prefs = Prefs { usage_warn_pct: p.usage_warn_pct.clamp(50, 95), ..p }; vec![Effect::Changed] }
        Input::Sounds(b) => { state.prefs.sounds_permission = b; state.prefs.sounds_done = b; vec![Effect::Changed] }
        Input::Refresh => vec![Effect::Changed],
    }
}

fn rank(s: AgentState) -> u8 {
    match s { NeedsPermission => 6, Error => 5, Typing | Searching | Running => 4, Thinking => 3, Done => 2, Asleep => 1, Stale => 0 }
}

fn session_view(s: &Session) -> SessionView {
    // (rank, is_own, last_event): own tool wins ties, else the most recent event
    let best = std::iter::once((s.own, true, s.last_event_ms))
        .chain(s.subagents.iter().map(|a| (a.state, false, a.last_event_ms)))
        .max_by_key(|&(st, own, last)| (rank(st), own, last))
        .map(|x| x.0).unwrap_or(s.own);
    let shown = |p: &&Pending| p.due_ms.is_none();
    let pend = s.pending.as_ref().filter(shown).or_else(|| s.subagents.iter().find_map(|a| a.pending.as_ref().filter(shown)));
    SessionView {
        id: s.id.clone(), project: s.project.clone(), cwd: s.cwd.clone(), state: best, own_state: s.own,
        child_needs_you: s.subagents.iter().any(|a| a.state == NeedsPermission),
        needs_input: pend.is_some_and(|p| p.needs_input),
        tool: s.tool.clone(),
        pending: pend.map(|p| PendingView { tool_name: p.tool_name.clone(), target: target(&p.input) }),
        started_at_ms: s.started_ms, turn_started_at_ms: s.turn_started_ms, last_event_at_ms: s.last_event_ms,
        adopted: s.adopted, can_focus: s.window.is_some(), context_pct: s.metrics.and_then(|m| m.context_pct),
        burn_share: None, burn_hot: false, cache_hit_pct: s.metrics.and_then(|m| m.cache_hit_pct),
        subagents: s.subagents.iter().map(|a| SubagentView { id: a.id.clone(), kind: a.agent_type.clone(),
            state: a.state, tool: a.tool.clone(), started_at_ms: a.started_ms, label: a.label.clone() }).collect(),
    }
}

/// burnShare for every session, burnHot for the single top one (share >= 0.5 with at least two sessions burning).
fn apply_burn(views: &mut [SessionView], sessions: &[Session]) {
    let tokens: Vec<u64> = sessions.iter().map(|s| s.metrics.map_or(0, |m| m.burn_tokens)).collect();
    let total: u64 = tokens.iter().sum();
    if total == 0 { return; }
    for (v, t) in views.iter_mut().zip(&tokens) { v.burn_share = Some(*t as f64 / total as f64); }
    let top = tokens.iter().copied().max().unwrap_or(0);
    let active = tokens.iter().filter(|t| **t > 0).count();
    if active >= 2 && top as f64 / total as f64 >= 0.5 && tokens.iter().filter(|t| **t == top).count() == 1 {
        if let Some(i) = tokens.iter().position(|t| *t == top) { views[i].burn_hot = true; }
    }
}

/// `seq` is stamped by the core loop.
pub fn snapshot(state: &State, _now_ms: u64, env: &SnapshotEnv) -> Snapshot {
    let mut sessions: Vec<SessionView> = state.sessions.iter().map(session_view).collect();
    apply_burn(&mut sessions, &state.sessions);
    Snapshot { v: 1, seq: 0, sessions,
        usage: state.usage.clone(), sweat: state.sweat, sounds: state.prefs.sounds_permission || state.prefs.sounds_done, theme: env.theme,
        visible: env.visible, budget_px: env.budget_px, dpr: env.dpr }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(st: &mut State, v: Value, now: u64) -> Vec<Effect> {
        let h = Hook::parse(&v).unwrap().expect("known event");
        reduce(st, Input::Hook(h), now)
    }
    /// a PermissionRequest followed by the end of the grace period
    fn evp(st: &mut State, v: Value, now: u64) -> Vec<Effect> {
        let mut fx = ev(st, v, now);
        fx.extend(reduce(st, Input::Refresh, now + PERMISSION_GRACE_MS));
        fx
    }
    fn sess<'a>(st: &'a State, id: &str) -> &'a Session { st.sessions.iter().find(|s| s.id == id).unwrap() }
    fn notifies(fx: &[Effect]) -> Vec<&Notify> {
        fx.iter().filter_map(|e| if let Effect::Notify(n) = e { Some(n) } else { None }).collect()
    }
    fn started() -> State {
        let mut st = State::default();
        ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":"s1","cwd":"C:\\p\\api-server",
            "widget":{"claude_pid":null,"window_pid":null,"hwnd":null}}), 0);
        st
    }
    fn pre(st: &mut State, tool: &str, id: &str, input: Value, now: u64) {
        ev(st, json!({"hook_event_name":"PreToolUse","session_id":"s1","tool_name":tool,"tool_use_id":id,"tool_input":input}), now);
    }
    fn perm(st: &mut State, tool: &str, input: Value, now: u64) -> Vec<Effect> {
        evp(st, json!({"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":tool,"tool_input":input}), now)
    }
    fn plain(st: &mut State, name: &str, now: u64) -> Vec<Effect> {
        ev(st, json!({"hook_event_name":name,"session_id":"s1"}), now)
    }
    fn tick_at(st: &mut State, now: u64, facts: &[(&str, Option<bool>, Option<u64>)]) -> Vec<Effect> {
        let mut f = Facts::default();
        for (id, alive, m) in facts { f.sessions.insert(id.to_string(), SessionFacts { pid_alive: *alive, transcript_mtime_ms: *m, ..Default::default() }); }
        reduce(st, Input::Tick(f), now)
    }

    #[test] fn row_late_events_after_session_end_are_ignored_for_a_minute() {
        let mut st = started();
        plain(&mut st, "SessionEnd", 1_000);
        for late in ["Stop", "PostToolUse", "SubagentStop", "UserPromptSubmit"] {
            assert!(plain(&mut st, late, 2_000).is_empty(), "{late}");
        }
        assert!(st.sessions.is_empty(), "no ghost");
        plain(&mut st, "UserPromptSubmit", 62_000);
        assert_eq!(st.sessions.len(), 1, "adopted again after 60 s");
        let mut st = started();
        plain(&mut st, "SessionEnd", 1_000);
        ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":"s1"}), 2_000);
        plain(&mut st, "UserPromptSubmit", 3_000);
        assert_eq!(sess(&st, "s1").own, Thinking, "resumed id after a new SessionStart");
    }
    #[test] fn row_closing_events_never_create_a_session() {
        let mut st = State::default();
        for name in ["Stop", "StopFailure", "SubagentStop", "SessionEnd"] {
            assert!(ev(&mut st, json!({"hook_event_name":name,"session_id":"zz"}), 1).is_empty(), "{name}");
        }
        ev(&mut st, json!({"hook_event_name":"Notification","session_id":"zz","notification_type":"idle_prompt"}), 2);
        assert!(st.sessions.is_empty());
    }
    #[test] fn row_unknown_session_is_adopted() {
        let mut st = State::default();
        ev(&mut st, json!({"hook_event_name":"UserPromptSubmit","session_id":"x","cwd":"C:\\a\\proj\\"}), 5);
        let s = sess(&st, "x");
        assert!(s.adopted && s.window.is_none() && s.pid.is_none());
        assert_eq!(s.project, "proj");
        assert_eq!(s.own, Thinking);
    }
    #[test] fn row_session_start_upserts_and_resets() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 10);
        pre(&mut st, "Bash", "t1", json!({}), 11);
        ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":"s1","cwd":"C:\\p\\api-server",
            "widget":{"claude_pid":8120,"claude_created_ms":99,"window_pid":24340,"hwnd":1052130}}), 20);
        let s = sess(&st, "s1");
        assert_eq!(st.sessions.len(), 1);
        assert_eq!((s.own, s.pid, s.created_ms), (Asleep, Some(8120), Some(99)));
        assert_eq!(s.window, Some(WindowRef { pid: 24340, hwnd: 1052130 }));
        assert!(s.open_tools.is_empty() && s.turn_started_ms.is_none() && !s.adopted && s.subagents.is_empty());
    }
    #[test] fn row_user_prompt_submit() {
        let mut st = started();
        perm(&mut st, "Bash", json!({"command":"x"}), 1);
        plain(&mut st, "Stop", 2);
        plain(&mut st, "UserPromptSubmit", 100);
        let s = sess(&st, "s1");
        assert_eq!((s.own, s.turn_started_ms), (Thinking, Some(100)));
        assert!(s.pending.is_none() && s.done_at_ms.is_none());
    }
    #[test] fn row_pre_tool_use_categories_and_target() {
        let mut st = started();
        for (t, want) in [("Edit", Typing), ("Write", Typing), ("MultiEdit", Typing), ("NotebookEdit", Typing),
            ("Grep", Searching), ("Glob", Searching), ("Read", Searching), ("LS", Searching), ("WebSearch", Searching),
            ("WebFetch", Searching), ("Bash", Running), ("PowerShell", Running), ("Task", Thinking), ("mcp__x", Thinking)] {
            pre(&mut st, t, "id", json!({}), 1);
            assert_eq!(sess(&st, "s1").own, want, "{t}");
        }
        pre(&mut st, "Edit", "e", json!({"file_path":"src/a.ts"}), 2);
        assert_eq!(sess(&st, "s1").tool, Some(ToolView { name: "Edit".into(), target: Some("src/a.ts".into()) }));
        let long = "x".repeat(200);
        assert_eq!(target(&Some(json!({"command": long}))).unwrap().len(), 80);
        assert_eq!(target(&Some(json!({"pattern":"p","description":"d"}))), Some("p".into()));
        assert_eq!(target(&Some(json!({"description":"d"}))), Some("d".into()));
        assert_eq!(target(&Some(json!({"other":1}))), None);
    }
    #[test] fn row_pre_tool_use_tracks_open_and_never_overwrites_amber() {
        let mut st = started();
        pre(&mut st, "Bash", "b1", json!({}), 1);
        assert!(sess(&st, "s1").open_bash());
        perm(&mut st, "Edit", json!({"file_path":"a"}), 2);
        pre(&mut st, "Grep", "g1", json!({}), 3);
        let s = sess(&st, "s1");
        assert_eq!(s.own, NeedsPermission);
        assert_eq!(s.tool.as_ref().unwrap().name, "Grep");
        assert_eq!(s.open_tools.len(), 2);
    }
    #[test] fn row_permission_request_notifies_once_per_distinct_pending() {
        let mut st = started();
        let fx = perm(&mut st, "Bash", json!({"command":"npm test"}), 1);
        let n = notifies(&fx);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].kind, NotifyKind::Permission);
        assert_eq!(n[0].title, "api-server needs you");
        assert_eq!(n[0].body, "Claude wants to run: Bash npm test");
        assert_eq!(sess(&st, "s1").own, NeedsPermission);
        assert!(notifies(&perm(&mut st, "Bash", json!({"command":"npm test"}), 2)).is_empty());
        assert_eq!(notifies(&perm(&mut st, "Bash", json!({"command":"ls"}), 3)).len(), 1);
    }
    #[test] fn row_post_tool_use_clears_matching_amber_by_id() {
        let mut st = started();
        evp(&mut st, json!({"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash","tool_use_id":"A","tool_input":{"command":"x"}}), 1);
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Bash","tool_use_id":"B","tool_input":{"command":"x"}}), 2);
        assert_eq!(sess(&st, "s1").own, NeedsPermission, "different id = parallel tool");
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Bash","tool_use_id":"A"}), 3);
        let s = sess(&st, "s1");
        assert_eq!(s.own, Thinking);
        assert!(s.pending.is_none());
    }
    #[test] fn row_post_tool_use_matches_by_name_and_input_without_ids() {
        let mut st = started();
        perm(&mut st, "Bash", json!({"command":"x"}), 1);
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Edit","tool_input":{"file_path":"f"}}), 2);
        assert_eq!(sess(&st, "s1").own, NeedsPermission, "other tool leaves amber");
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Bash","tool_input":{"command":"y"}}), 3);
        assert_eq!(sess(&st, "s1").own, NeedsPermission, "same tool, different input");
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Bash"}), 4);
        assert_eq!(sess(&st, "s1").own, Thinking, "input None matches");
    }
    #[test] fn row_failure_and_denied_clear_same_tool_amber() {
        for name in ["PostToolUseFailure", "PermissionDenied"] {
            let mut st = started();
            perm(&mut st, "Bash", json!({"command":"x"}), 1);
            ev(&mut st, json!({"hook_event_name":name,"session_id":"s1","tool_name":"Bash","tool_input":{"command":"x"}}), 2);
            assert_eq!(sess(&st, "s1").own, Thinking, "{name}");
        }
    }
    #[test] fn row_post_tool_use_without_pending_is_thinking_and_closes_tool() {
        let mut st = started();
        pre(&mut st, "Bash", "b", json!({}), 1);
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Bash","tool_use_id":"b"}), 2);
        let s = sess(&st, "s1");
        assert_eq!(s.own, Thinking);
        assert!(!s.open_bash());
    }
    #[test] fn row_notification_permission_prompt() {
        let mut st = started();
        let fx = ev(&mut st, json!({"hook_event_name":"Notification","session_id":"s1","notification_type":"permission_prompt"}), 1);
        assert_eq!(notifies(&fx).len(), 1);
        assert_eq!(notifies(&fx)[0].body, "Claude needs your permission");
        assert_eq!(sess(&st, "s1").own, NeedsPermission);
        // with a pending already: no second chime
        let mut st = started();
        perm(&mut st, "Bash", json!({}), 1);
        let fx = ev(&mut st, json!({"hook_event_name":"Notification","session_id":"s1","notification_type":"permission_prompt"}), 7);
        assert!(notifies(&fx).is_empty());
        // and a late PermissionRequest fills a Notification-made stub without a second notify
        let mut st = started();
        ev(&mut st, json!({"hook_event_name":"Notification","session_id":"s1","notification_type":"permission_prompt"}), 1);
        assert!(notifies(&perm(&mut st, "Bash", json!({"command":"x"}), 2)).is_empty());
        assert_eq!(sess(&st, "s1").pending.as_ref().unwrap().tool_name.as_deref(), Some("Bash"));
    }
    #[test] fn row_notification_needs_input() {
        for t in ["elicitation_dialog", "agent_needs_input"] {
            let mut st = started();
            let n = json!({"hook_event_name":"Notification","session_id":"s1","notification_type":t});
            let fx = ev(&mut st, n.clone(), 1);
            assert_eq!(notifies(&fx)[0].kind, NotifyKind::NeedsInput);
            assert!(notifies(&ev(&mut st, n, 2)).is_empty(), "once");
            assert!(snapshot(&st, 3, &SnapshotEnv::default()).sessions[0].needs_input);
            ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Anything"}), 4);
            assert_eq!(sess(&st, "s1").own, Thinking, "any PostToolUse clears");
        }
    }
    #[test] fn row_notification_idle_prompt() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 1);
        ev(&mut st, json!({"hook_event_name":"Notification","session_id":"s1","notification_type":"idle_prompt"}), 2);
        assert_eq!(sess(&st, "s1").own, Asleep);
        perm(&mut st, "Bash", json!({}), 3);
        ev(&mut st, json!({"hook_event_name":"Notification","session_id":"s1","notification_type":"idle_prompt"}), 4);
        assert_eq!(sess(&st, "s1").own, NeedsPermission);
    }
    #[test] fn row_notification_other_ignored() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 1);
        let fx = ev(&mut st, json!({"hook_event_name":"Notification","session_id":"s1","notification_type":"auth_success"}), 2);
        assert!(notifies(&fx).is_empty());
        assert_eq!(sess(&st, "s1").own, Thinking);
    }
    #[test] fn row_subagent_start_stop() {
        let mut st = started();
        let start = json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":"a1","agent_type":"Explore"});
        ev(&mut st, start.clone(), 1);
        ev(&mut st, start, 2);
        assert_eq!(sess(&st, "s1").subagents.len(), 1, "deduped");
        assert_eq!(sess(&st, "s1").subagents[0].state, Thinking);
        ev(&mut st, json!({"hook_event_name":"SubagentStop","session_id":"s1","agent_id":"nope"}), 3);
        assert_eq!(sess(&st, "s1").subagents.len(), 1);
        ev(&mut st, json!({"hook_event_name":"SubagentStop","session_id":"s1","agent_id":"a1"}), 4);
        assert!(sess(&st, "s1").subagents.is_empty());
    }
    #[test] fn row_subagent_tool_events_leave_own_untouched() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 1);
        ev(&mut st, json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":"a1","agent_type":"Explore"}), 2);
        ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","agent_id":"a1","tool_name":"Grep","tool_use_id":"g","tool_input":{"pattern":"usage"}}), 3);
        let s = sess(&st, "s1");
        assert_eq!(s.own, Thinking);
        assert_eq!(s.subagents[0].state, Searching);
        assert_eq!(s.subagents[0].tool.as_ref().unwrap().target.as_deref(), Some("usage"));
        let fx = evp(&mut st, json!({"hook_event_name":"PermissionRequest","session_id":"s1","agent_id":"a1","tool_name":"Bash","tool_input":{"command":"x"}}), 4);
        assert!(notifies(&fx)[0].subagent);
        let v = &snapshot(&st, 5, &SnapshotEnv::default()).sessions[0];
        assert_eq!((v.state, v.own_state, v.child_needs_you), (NeedsPermission, Thinking, true));
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","agent_id":"a1","tool_name":"Bash","tool_input":{"command":"x"}}), 6);
        let s = sess(&st, "s1");
        assert_eq!((s.own, s.subagents[0].state), (Thinking, Thinking));
    }
    #[test] fn row_stop_done_and_notify() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 1_000);
        pre(&mut st, "Bash", "b", json!({}), 2_000);
        let fx = plain(&mut st, "Stop", 373_000);
        let s = sess(&st, "s1");
        assert_eq!((s.own, s.done_at_ms), (Done, Some(373_000)));
        assert!(s.pending.is_none() && s.open_tools.is_empty());
        let n = notifies(&fx);
        assert_eq!((n[0].kind, n[0].turn_ms, n[0].title.as_str(), n[0].body.as_str()),
            (NotifyKind::Done, 372_000, "api-server finished", "Took 6m 12s"));
    }
    #[test] fn row_stop_with_background_work_is_not_done() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 1);
        let fx = ev(&mut st, json!({"hook_event_name":"Stop","session_id":"s1","background_tasks":[{"id":"1"}]}), 2);
        assert_eq!(sess(&st, "s1").own, Thinking);
        assert!(notifies(&fx).is_empty());
    }
    #[test] fn row_stop_failure() {
        let mut st = started();
        plain(&mut st, "StopFailure", 5);
        let s = sess(&st, "s1");
        assert_eq!((s.own, s.error_at_ms), (Error, Some(5)));
    }
    #[test] fn row_session_end_removes() {
        let mut st = started();
        ev(&mut st, json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":"a"}), 1);
        plain(&mut st, "SessionEnd", 2);
        assert!(st.sessions.is_empty());
        assert!(plain(&mut st, "SessionEnd", 3).is_empty(), "unknown session: no-op, not adopted");
        assert!(st.sessions.is_empty());
    }
    #[test] fn row_tick_removes_dead_pid() {
        let mut st = started();
        ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":"s2"}), 1);
        tick_at(&mut st, 10, &[("s1", Some(false), None), ("s2", Some(true), None)]);
        assert_eq!(st.sessions.len(), 1);
        assert_eq!(st.sessions[0].id, "s2");
    }
    #[test] fn row_tick_done_and_error_fall_asleep_after_10s() {
        let mut st = started();
        plain(&mut st, "Stop", 1_000);
        assert!(tick_at(&mut st, 11_000, &[]).is_empty(), "exactly 10 s: still done");
        assert_eq!(sess(&st, "s1").own, Done);
        tick_at(&mut st, 11_001, &[]);
        assert_eq!(sess(&st, "s1").own, Asleep);
        plain(&mut st, "StopFailure", 20_000);
        tick_at(&mut st, 31_000, &[]);
        assert_eq!(sess(&st, "s1").own, Asleep);
    }
    #[test] fn row_tick_stale_120s_and_600s_with_bash_and_mtime() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 0);
        tick_at(&mut st, 120_000, &[]);
        assert_eq!(sess(&st, "s1").own, Thinking);
        tick_at(&mut st, 121_000, &[("s1", None, Some(100_000))]);
        assert_eq!(sess(&st, "s1").own, Thinking, "transcript mtime keeps it alive");
        tick_at(&mut st, 221_001, &[("s1", None, Some(100_000))]);
        assert_eq!(sess(&st, "s1").own, Stale);
        let mut st = started();
        pre(&mut st, "Bash", "b", json!({}), 0);
        tick_at(&mut st, 599_000, &[]);
        assert_eq!(sess(&st, "s1").own, Running);
        tick_at(&mut st, 601_000, &[]);
        assert_eq!(sess(&st, "s1").own, Stale);
    }
    #[test] fn row_tick_interrupt_marker_after_the_prompt_clears_amber() {
        let mut st = started();
        perm(&mut st, "Bash", json!({"command":"x"}), 1_000);
        let at = |st: &mut State, t: u64| {
            let mut f = Facts::default();
            f.sessions.insert("s1".into(), SessionFacts { interrupted_at_ms: Some(t), ..Default::default() });
            reduce(st, Input::Tick(f), 2_000)
        };
        assert!(at(&mut st, 500).is_empty(), "marker from before the prompt is old news");
        assert_eq!(sess(&st, "s1").own, NeedsPermission);
        assert!(!at(&mut st, 1_500).is_empty());
        let s = sess(&st, "s1");
        assert_eq!(s.own, Asleep);
        assert!(s.pending.is_none());
        // not amber: a marker changes nothing
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 100);
        at(&mut st, 1_500);
        assert_eq!(sess(&st, "s1").own, Thinking);
    }
    #[test] fn subagents_get_the_description_their_parent_spawned_them_with() {
        let mut st = started();
        for (id, d) in [("t1", "Audit the installer"), ("t2", "Write stats tests")] {
            ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Agent","tool_use_id":id,
                "tool_input":{"description":d,"subagent_type":"general-purpose","prompt":"long"}}), 1);
        }
        ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Task","tool_use_id":"t3",
            "tool_input":{"description":"Find usages","subagent_type":"Explore"}}), 1);
        let start = |st: &mut State, id: &str, ty: &str| ev(st, json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":id,"agent_type":ty}), 2);
        start(&mut st, "a1", "general-purpose");
        start(&mut st, "a2", "general-purpose");
        start(&mut st, "a3", "Explore");
        let l: Vec<_> = sess(&st, "s1").subagents.iter().map(|a| a.label.clone()).collect();
        assert_eq!(l, [Some("Audit the installer".to_string()), Some("Write stats tests".to_string()), Some("Find usages".to_string())]);
        // type mismatch falls back to the oldest pending entry; nothing pending gives None
        ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Agent","tool_use_id":"t4","tool_input":{"description":"Odd one","subagent_type":"x"}}), 3);
        start(&mut st, "a4", "other");
        start(&mut st, "a5", "other");
        let s = sess(&st, "s1");
        assert_eq!(s.subagents[3].label.as_deref(), Some("Odd one"));
        assert_eq!(s.subagents[4].label, None);
        assert_eq!(snapshot(&st, 3, &SnapshotEnv::default()).sessions[0].subagents[0].label.as_deref(), Some("Audit the installer"));
    }
    #[test] fn permission_request_is_invisible_during_the_grace_period_and_cancelled_silently_when_approved() {
        let mut st = started();
        pre(&mut st, "Bash", "b1", json!({"command":"ls"}), 1_000);
        let fx = ev(&mut st, json!({"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash","tool_use_id":"b1","tool_input":{"command":"ls"}}), 1_100);
        assert!(notifies(&fx).is_empty());
        assert_eq!(sess(&st, "s1").own, Running, "still showing the working state");
        assert!(snapshot(&st, 1_200, &SnapshotEnv::default()).sessions[0].pending.is_none());
        assert_eq!(next_deadline(&st), Some(1_100 + PERMISSION_GRACE_MS));
        assert!(notifies(&reduce(&mut st, Input::Refresh, 3_000)).is_empty(), "inside the grace");
        assert_eq!(sess(&st, "s1").own, Running);
        ev(&mut st, json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Bash","tool_use_id":"b1"}), 3_300);
        assert_eq!(next_deadline(&st), None);
        assert!(notifies(&reduce(&mut st, Input::Refresh, 9_000)).is_empty(), "approved: never amber, no notify");
        assert_eq!(sess(&st, "s1").own, Thinking);
    }
    #[test] fn unresolved_permission_request_turns_amber_after_the_grace_with_one_notify() {
        let mut st = started();
        ev(&mut st, json!({"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash","tool_input":{"command":"rm x"}}), 1_000);
        assert!(notifies(&reduce(&mut st, Input::Refresh, 3_499)).is_empty());
        let fx = reduce(&mut st, Input::Refresh, 3_500);
        assert_eq!(notifies(&fx).len(), 1);
        assert_eq!(sess(&st, "s1").own, NeedsPermission);
        assert_eq!(snapshot(&st, 3_500, &SnapshotEnv::default()).sessions[0].pending.as_ref().unwrap().tool_name.as_deref(), Some("Bash"));
        assert!(notifies(&reduce(&mut st, Input::Refresh, 9_000)).is_empty(), "exactly one");
        // Stop inside the grace cancels too
        let mut st = started();
        ev(&mut st, json!({"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash","tool_input":{}}), 1_000);
        plain(&mut st, "Stop", 1_500);
        assert!(notifies(&reduce(&mut st, Input::Refresh, 9_000)).is_empty());
        assert_eq!(next_deadline(&st), None);
    }
    #[test] fn row_tick_amber_never_times_out() {
        let mut st = started();
        perm(&mut st, "Bash", json!({}), 0);
        tick_at(&mut st, 10_000_000, &[]);
        assert_eq!(sess(&st, "s1").own, NeedsPermission);
    }
    #[test] fn row_tick_stale_subagent_and_quiet_removal() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 0);
        ev(&mut st, json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":"a"}), 0);
        ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Read","tool_use_id":"r"}), 119_000);
        tick_at(&mut st, 121_000, &[]);
        assert_eq!(sess(&st, "s1").subagents[0].state, Stale);
        assert_eq!(sess(&st, "s1").own, Searching, "own saw an event 2 s ago");
        // own not working + subagent quiet over 5 min -> removed
        plain(&mut st, "Stop", 130_000);
        tick_at(&mut st, 299_000, &[]);
        assert_eq!(sess(&st, "s1").subagents.len(), 1);
        tick_at(&mut st, 301_000, &[]);
        assert!(sess(&st, "s1").subagents.is_empty());
    }
    #[test] fn row_tick_adopted_stale_30min_removed_unless_started() {
        let mut st = State::default();
        ev(&mut st, json!({"hook_event_name":"UserPromptSubmit","session_id":"a"}), 0);
        ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":"b"}), 0);
        ev(&mut st, json!({"hook_event_name":"UserPromptSubmit","session_id":"b"}), 0);
        tick_at(&mut st, 200_000, &[]); // both Stale
        assert_eq!(st.sessions.len(), 2);
        tick_at(&mut st, 30 * 60_000 + 1, &[]);
        assert_eq!(st.sessions.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["b"], "adopted gone, started stays");
    }
    #[test] fn row_any_event_after_stale_revives() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 0);
        tick_at(&mut st, 200_000, &[]);
        assert_eq!(sess(&st, "s1").own, Stale);
        pre(&mut st, "Edit", "e", json!({}), 201_000);
        assert_eq!(sess(&st, "s1").own, Typing);
    }
    fn usage(p5: f64, fetched: Option<u64>) -> UsageView {
        UsageView { status: UsageStatus::Ok, reason: None, fetched_at_ms: fetched,
            five_hour: Some(UsageWindow { pct: p5 as u8, precise: p5, resets_at_ms: None }), seven_day: None, next_poll_at_ms: None, five_hour_full_at_ms: None }
    }
    #[test] fn row_usage_sweat_hysteresis_and_freshness() {
        let mut st = State::default();
        let now = 1_000_000;
        reduce(&mut st, Input::UsageChanged(usage(84.9, Some(now))), now);
        assert!(!st.sweat);
        reduce(&mut st, Input::UsageChanged(usage(85.0, Some(now))), now);
        assert!(st.sweat);
        reduce(&mut st, Input::UsageChanged(usage(82.0, Some(now))), now);
        assert!(st.sweat, "between 80 and 85 holds");
        reduce(&mut st, Input::UsageChanged(usage(79.9, Some(now))), now);
        assert!(!st.sweat);
        reduce(&mut st, Input::UsageChanged(usage(90.0, Some(now))), now);
        reduce(&mut st, Input::UsageChanged(usage(90.0, Some(now - 15 * 60_000))), now);
        assert!(!st.sweat, "not fresh");
    }
    #[test] fn usage_warns_once_at_80_and_announces_the_reset_once() {
        let mut st = State::default();
        let mk = |p: f64, reset: u64| UsageView { five_hour: Some(UsageWindow { pct: p as u8, precise: p, resets_at_ms: Some(reset) }), ..usage(p, Some(1)) };
        let n = |fx: &[Effect]| notifies(fx).iter().map(|n| n.kind).collect::<Vec<_>>();
        let (r1, r2) = (5 * 3_600_000, 10 * 3_600_000);
        assert!(n(&reduce(&mut st, Input::UsageChanged(mk(60.0, r1)), 1)).is_empty());
        let fx = reduce(&mut st, Input::UsageChanged(mk(81.4, r1)), 1_800_000);
        assert_eq!(n(&fx), [NotifyKind::UsageWarn]);
        let w = notifies(&fx)[0];
        assert_eq!((w.title.as_str(), w.body.as_str(), w.hwnd, w.sounds), ("5-hour limit at 81%", "Resets in 4h 30m", None, true));
        assert!(n(&reduce(&mut st, Input::UsageChanged(mk(95.0, r1 + 1000)), 2_000_000)).is_empty(), "same window (resets_at jitter): no second warning");
        assert_eq!(n(&reduce(&mut st, Input::UsageChanged(mk(3.0, r2)), 3_000_000)), [NotifyKind::UsageReset]);
        assert!(n(&reduce(&mut st, Input::UsageChanged(mk(4.0, r2)), 3_100_000)).is_empty());
        // a window that never warned resets silently
        assert!(n(&reduce(&mut st, Input::UsageChanged(mk(5.0, r2 + 5 * 3_600_000)), 4_000_000)).is_empty());
        // forecast wording
        let mut st = State::default();
        let mut v = mk(85.0, r1);
        v.five_hour_full_at_ms = Some(25 * 60_000);
        assert_eq!(notifies(&reduce(&mut st, Input::UsageChanged(v), 0))[0].body, "At this pace it fills in 25 min");
    }
    #[test] fn prefs_gate_toast_and_sound_per_kind_and_drop_silent_effects() {
        let kinds = |st: &mut State| {
            let mut out = vec![];
            out.push(notifies(&perm(st, "Bash", json!({"command":"a"}), 1_000).into_iter().chain(reduce(st, Input::Refresh, 9_000)).collect::<Vec<_>>()).into_iter().map(|n| (n.toast, n.sounds)).collect::<Vec<_>>());
            out
        };
        let mut st = started();
        assert_eq!(kinds(&mut st), [[(true, true)]]);
        let mut st = started();
        reduce(&mut st, Input::Prefs(Prefs { toast_permission: false, ..Prefs::default() }), 0);
        assert_eq!(kinds(&mut st), [[(false, true)]], "chime only");
        let mut st = started();
        reduce(&mut st, Input::Prefs(Prefs { toast_permission: false, sounds_permission: false, ..Prefs::default() }), 0);
        assert_eq!(kinds(&mut st), [Vec::<(bool, bool)>::new()], "both off: dropped");
        // Done follows its own pair
        let mut st = started();
        reduce(&mut st, Input::Prefs(Prefs { sounds_done: false, toast_permission: false, ..Prefs::default() }), 0);
        plain(&mut st, "UserPromptSubmit", 100);
        let n = notifies(&plain(&mut st, "Stop", 20_000)).into_iter().map(|n| (n.toast, n.sounds)).collect::<Vec<_>>();
        assert_eq!(n, [(true, false)]);
        // usage: toast flag, with the chime following the permission/done sound flags
        let mut st = State { prefs: Prefs { toast_usage: false, ..Prefs::default() }, ..State::default() };
        let v = UsageView { five_hour: Some(UsageWindow { pct: 85, precise: 85.0, resets_at_ms: Some(3_600_000) }), ..usage(85.0, Some(1)) };
        let fx = reduce(&mut st, Input::UsageChanged(v), 1);
        assert_eq!(notifies(&fx).iter().map(|n| (n.kind, n.toast, n.sounds)).collect::<Vec<_>>(), [(NotifyKind::UsageWarn, false, true)]);
        assert_eq!(snapshot(&st, 1, &SnapshotEnv::default()).sounds, true);
        reduce(&mut st, Input::Prefs(Prefs { sounds_permission: false, sounds_done: false, ..Prefs::default() }), 2);
        assert!(!snapshot(&st, 2, &SnapshotEnv::default()).sounds);
    }
    #[test] fn usage_warning_threshold_is_configurable_and_clamped() {
        let mut st = State::default();
        reduce(&mut st, Input::Prefs(Prefs { usage_warn_pct: 60, ..Prefs::default() }), 0);
        let mk = |p: f64| UsageView { five_hour: Some(UsageWindow { pct: p as u8, precise: p, resets_at_ms: Some(3_600_000) }), ..usage(p, Some(1)) };
        assert!(notifies(&reduce(&mut st, Input::UsageChanged(mk(59.0)), 1)).is_empty());
        let fx = reduce(&mut st, Input::UsageChanged(mk(61.0)), 2);
        assert_eq!(notifies(&fx)[0].title, "5-hour limit at 61%");
        reduce(&mut st, Input::Prefs(Prefs { usage_warn_pct: 10, ..Prefs::default() }), 3);
        assert_eq!(st.prefs.usage_warn_pct, 50, "clamped");
    }
    #[test] fn burn_share_and_the_single_hot_session() {
        let mut st = State::default();
        for id in ["a", "b", "c"] {
            ev(&mut st, json!({"hook_event_name":"SessionStart","session_id":id,"cwd":"C:/p/x"}), 0);
        }
        let set = |st: &mut State, t: [u64; 3]| for (s, n) in st.sessions.iter_mut().zip(t) { s.metrics = Some(SessionMetrics { burn_tokens: n, ..Default::default() }); };
        let view = |st: &State| snapshot(st, 0, &SnapshotEnv::default()).sessions.iter().map(|s| (s.burn_share.map(|x| (x * 100.0).round() as u32), s.burn_hot)).collect::<Vec<_>>();
        assert_eq!(view(&st), [(None, false); 3], "no metrics: null, no flame");
        set(&mut st, [0, 0, 0]);
        assert_eq!(view(&st), [(None, false); 3], "total 0: null");
        set(&mut st, [600, 300, 100]);
        assert_eq!(view(&st), [(Some(60), true), (Some(30), false), (Some(10), false)]);
        set(&mut st, [500, 300, 200]);
        assert_eq!(view(&st)[0], (Some(50), true), "exactly 0.5 counts");
        set(&mut st, [400, 350, 250]);
        assert!(view(&st).iter().all(|v| !v.1), "top below half: no flame");
        set(&mut st, [900, 0, 0]);
        assert_eq!(view(&st), [(Some(100), false), (Some(0), false), (Some(0), false)], "one active session alone is not hot");
        set(&mut st, [500, 500, 0]);
        assert!(view(&st).iter().all(|v| !v.1), "a tie has no single top");
    }
    #[test] fn tick_stores_transcript_metrics_and_reports_the_change_once() {
        let mut st = started();
        let m = SessionMetrics { context_pct: Some(42), cache_hit_pct: Some(90), burn_tokens: 5 };
        let mut f = Facts::default();
        f.sessions.insert("s1".into(), SessionFacts { metrics: Some(m), ..Default::default() });
        assert!(!reduce(&mut st, Input::Tick(f.clone()), 1_000).is_empty());
        assert!(reduce(&mut st, Input::Tick(f), 2_000).is_empty());
        let v = &snapshot(&st, 0, &SnapshotEnv::default()).sessions[0];
        assert_eq!((v.context_pct, v.cache_hit_pct), (Some(42), Some(90)));
    }
    #[test] fn adopted_session_gets_its_saved_window_back_only_for_the_same_process() {
        let me = std::process::id();
        let created = crate::facts::process_created_ms(me).expect("own creation time");
        let saved = |c: u64| SavedWindow { session_id: "s1".into(), claude_pid: me, claude_created_ms: c, window_pid: 77, hwnd: 555 };
        let post = json!({"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Read","cwd":"C:/p/x"});
        // same process: restored
        let mut st = State { saved: vec![saved(created)], ..State::default() };
        ev(&mut st, post.clone(), 1);
        let s = sess(&st, "s1");
        assert_eq!((s.pid, s.created_ms, s.window), (Some(me), Some(created), Some(WindowRef { pid: 77, hwnd: 555 })));
        assert!(st.saved.is_empty());
        assert!(snapshot(&st, 1, &SnapshotEnv::default()).sessions[0].can_focus);
        // pid reused by another process (creation time differs): rejected, and the entry is discarded
        let mut st = State { saved: vec![saved(created + 60_000)], ..State::default() };
        ev(&mut st, post.clone(), 1);
        assert_eq!(sess(&st, "s1").window, None);
        assert!(st.saved.is_empty());
        // another session's entry is untouched, and a SessionStart keeps its own widget info
        let mut st = State { saved: vec![SavedWindow { session_id: "other".into(), ..saved(created) }], ..State::default() };
        ev(&mut st, post, 1);
        assert_eq!((sess(&st, "s1").window, st.saved.len()), (None, 1));
    }
    #[test] fn sounds_input() {
        let mut st = State::default();
        reduce(&mut st, Input::Sounds(false), 0);
        assert!(!st.prefs.sounds_permission && !st.prefs.sounds_done);
    }
    #[test] fn aggregate_priority_and_tie_breaks() {
        let mut st = started();
        plain(&mut st, "UserPromptSubmit", 1);
        ev(&mut st, json!({"hook_event_name":"SubagentStart","session_id":"s1","agent_id":"a"}), 2);
        let agg = |st: &State| snapshot(st, 9, &SnapshotEnv::default()).sessions[0].state;
        assert_eq!(agg(&st), Thinking);
        ev(&mut st, json!({"hook_event_name":"PreToolUse","session_id":"s1","agent_id":"a","tool_name":"Grep"}), 3);
        assert_eq!(agg(&st), Searching, "active beats thinking");
        pre(&mut st, "Edit", "e", json!({}), 4);
        assert_eq!(agg(&st), Typing, "own tool wins ties");
        evp(&mut st, json!({"hook_event_name":"PermissionRequest","session_id":"s1","agent_id":"a","tool_name":"Bash"}), 5);
        assert_eq!(agg(&st), NeedsPermission);
        let mut st2 = started();
        plain(&mut st2, "StopFailure", 1);
        assert_eq!(agg(&st2), Error);
        plain(&mut st2, "Stop", 2);
        assert_eq!(agg(&st2), Done);
    }
    #[test] fn parse_rules() {
        assert!(Hook::parse(&json!([1])).is_err());
        assert!(Hook::parse(&json!({"session_id":"a"})).is_err());
        assert!(Hook::parse(&json!({"hook_event_name":"Stop"})).is_err());
        assert!(Hook::parse(&json!({"hook_event_name":"Weird","session_id":"a"})).unwrap().is_none());
        let h = Hook::parse(&json!({"hook_event_name":"Stop","session_id":"a","background_tasks":[],"session_crons":[1],"extra":1})).unwrap().unwrap();
        assert!(h.background_busy);
        let h = Hook::parse(&json!({"hook_event_name":"Stop","session_id":"a","background_tasks":[]})).unwrap().unwrap();
        assert!(!h.background_busy);
    }
}
