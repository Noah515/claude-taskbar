// Shared types between the Rust core and the UI. model.rs serializes to exactly these shapes (camelCase).
export type AgentState = 'typing'|'searching'|'running'|'thinking'|'needs-permission'|'done'|'asleep'|'stale'|'error';
export interface ToolView { name: string; target: string | null }
export interface SubagentView { id: string; type: string; state: AgentState; tool: ToolView | null; startedAtMs: number; label: string | null }
export interface SessionView {
  id: string; project: string; cwd: string;
  state: AgentState;
  ownState: AgentState; childNeedsYou: boolean; needsInput: boolean;
  tool: ToolView | null;
  pending: { toolName: string | null; target: string | null } | null;
  startedAtMs: number; turnStartedAtMs: number | null; lastEventAtMs: number;
  adopted: boolean; canFocus: boolean;
  contextPct: number | null; // latest message tokens / model window, 0-100
  burnShare: number | null; burnHot: boolean; // share of all sessions' tokens over 60 min (0..1); burnHot = the single top session at >= 0.5 with 2+ active
  cacheHitPct: number | null; // cache_read / (input + cache_read + cache_creation) over the last 20 assistant messages
  subagents: SubagentView[];
}
export interface UsageWindow { pct: number; precise: number; resetsAtMs: number | null }
export interface UsageView {
  status: 'ok' | 'stale' | 'unavailable';
  reason: null | 'no-token' | 'expired' | 'rate-limited' | 'network' | 'bad-response';
  fiveHour: UsageWindow | null; sevenDay: UsageWindow | null;
  fetchedAtMs: number | null; nextPollAtMs: number | null;
  fiveHourFullAtMs: number | null; // forecast: when the 5h limit is reached at the current pace, null = no forecast
}
export interface Snapshot {
  v: 1; seq: number;
  sessions: SessionView[];
  usage: UsageView; sweat: boolean; sounds: boolean;
  theme: 'dark' | 'light';
  visible: boolean;
  budgetPx: number;
  dpr: number;
}
export type CardKind = 'agent' | 'list' | 'stats';
export interface CardRequest { kind: CardKind; sessionId?: string; anchorX: number; width: number; height: number }
export interface FocusResult { ok: boolean; reason: null | 'minimized' | 'no-window' | 'denied' | 'dead' | 'unavailable' }
export interface Stats {
  dayStartMs: number; sessions: number; messages: number;
  tokens: { input: number; output: number; cacheRead: number; cacheWrite: number; total: number };
  estCostUsd: number; streakDays: number;
  daily: number[]; // total tokens per local day, exactly 7, oldest first, last = today
  weekTokens: number; weekEstCostUsd: number; // sums over those 7 days
  unpricedModels: string[]; priceTableVersion: string;
  bySession: Record<string, { tokens: number; estCostUsd: number; messages: number }>; // running totals per session id
  computing: boolean; // true until the first scan finishes (numbers are empty)
}
// Commands (invoke): get_snapshot() -> Snapshot | null; get_card() -> CardRequest | null; set_strip_width({width}); focus_session({sessionId}) -> FocusResult;
// show_card({req}) ; hide_card(); get_stats() -> Stats.  Events: 'snapshot' (Snapshot), 'card' (CardRequest), 'settings' (Settings).

// Settings window (ARCHITECTURE 15). Commands: get_settings() -> Settings; set_settings({settings}) -> Settings (stored values, usageWarnPct clamped);
// hooks_status() / install_hooks() / uninstall_hooks() -> HooksStatus.
export interface Settings {
  soundsPermission: boolean; soundsDone: boolean;
  toastPermission: boolean; toastDone: boolean; toastUsage: boolean;
  usageWarnPct: number; // 50..95
  startWithWindows: boolean;
}
export interface HooksStatus { state: 'installed' | 'not-installed' | 'outdated' | 'failed'; text: string }
