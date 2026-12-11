// Browser-only dev mode: ?mock[&states=needs-permission,typing,...][&theme=light][&budget=360][&usage=unavailable|stale][&subs=N][&long=1][&usage=93][&hooks=installed|outdated|not-installed|failed][&ctx=45,75,95][&hot=0][&card=0]
import { mockIPC } from '@tauri-apps/api/mocks';
import fixture from '../../src-tauri/tests/fixtures/snapshot.example.json';
import type { AgentState, Settings, Snapshot, Stats } from './contract';

const STATS: Stats = {
  dayStartMs: Date.now(), sessions: 7, messages: 63, tokens: { input: 210_000, output: 380_000, cacheRead: 2_900_000, cacheWrite: 310_000, total: 3_800_000 },
  estCostUsd: 11.46, daily: [2_100_000, 3_400_000, 0, 1_200_000, 5_600_000, 4_300_000, 3_800_000], weekTokens: 20_400_000, weekEstCostUsd: 61.8, streakDays: 12, unpricedModels: [], priceTableVersion: 'mock', computing: false,
  bySession: { 's-1': { tokens: 1_240_000, estCostUsd: 3.82, messages: 21 } },
};
const NAMES = ['api-server', 'dotfiles', 'claude-taskbar', 'pcb-notes', 'web-app', 'scratch'];
const LONG = ['api-server-backend', 'dotfiles-and-config', 'claude-taskbar-ui', 'pcb-notes-archive', 'web-app-frontend', 'scratch-experiments'];

export async function installMock() {
  document.body.style.background = 'var(--bar)'; // stands in for the taskbar
  const q = new URLSearchParams(location.search);
  const snap = structuredClone(fixture) as unknown as Snapshot;
  // fixture times are fixed; shift them so elapsed / countdown values look live
  const d = Date.now() - snap.sessions[0].lastEventAtMs;
  for (const s of snap.sessions) {
    s.startedAtMs += d; s.lastEventAtMs += d; if (s.turnStartedAtMs) s.turnStartedAtMs += d;
    for (const a of s.subagents) a.startedAtMs += d;
  }
  for (const w of [snap.usage.fiveHour, snap.usage.sevenDay]) if (w?.resetsAtMs) w.resetsAtMs += d;
  if (snap.usage.fetchedAtMs) snap.usage.fetchedAtMs += d;
  if (snap.usage.nextPollAtMs) snap.usage.nextPollAtMs += d;

  const states = q.get('states') === 'none' ? [] : (q.get('states')?.split(',') as AgentState[] | undefined);
  if (states) snap.sessions = states.map((state, i) => ({ ...snap.sessions[0], id: `m${i}`, project: (q.get('long') ? LONG : NAMES)[i % 6], state, startedAtMs: snap.sessions[0].startedAtMs + i }));
  if (q.get('subs')) for (const s of snap.sessions) s.subagents = Array.from({ length: +q.get('subs')! }, (_, i) => ({ ...fixture.sessions[0].subagents[0], id: `a${i}`, label: ['Search auth middleware', null, 'Review the migration plan and list risky changes'][i % 3], type: ['general-purpose', 'explore', 'plan'][i % 3], state: (['searching', 'running', 'thinking'] as const)[i % 3], tool: null, startedAtMs: Date.now() - 42_000 * (i + 1) }));
  if (q.get('theme')) snap.theme = q.get('theme') as Snapshot['theme'];
  if (q.get('budget')) snap.budgetPx = +q.get('budget')!;
  if (q.get('pct')) snap.usage.fiveHour!.pct = +q.get('pct')!;
  if (q.get('soon')) snap.usage.fiveHourFullAtMs = Date.now() + +q.get('soon')! * 60_000;
  const hot = q.get('usage');
  if (hot && Number.isFinite(+hot)) { const p = +hot; snap.usage.fiveHour = { ...snap.usage.fiveHour!, pct: p, precise: p }; snap.usage.sevenDay = { ...snap.usage.sevenDay!, pct: Math.min(p, 60), precise: Math.min(p, 60) }; }
  if (q.get('ctx')) q.get('ctx')!.split(',').forEach((v, i) => { if (snap.sessions[i]) snap.sessions[i].contextPct = +v; });
  if (q.get('hot')) { const i = +q.get('hot')!; snap.sessions.forEach((s, j) => { s.burnHot = j === i; s.burnShare = j === i ? 0.62 : 0.2; }); }
  if (q.get('usage') === 'unavailable') { snap.usage.status = 'unavailable'; snap.usage.reason = 'network'; snap.usage.fiveHour = null; snap.usage.sevenDay = null; snap.usage.nextPollAtMs = Date.now() + 4 * 60_000; }
  if (q.get('usage') === 'stale') { snap.usage.status = 'stale'; snap.usage.fetchedAtMs = Date.now() - 12 * 60_000; }
  const card = q.get('card');
  let settings: Settings = { soundsPermission: true, soundsDone: true, toastPermission: true, toastDone: false, toastUsage: true, usageWarnPct: 80, startWithWindows: true };
  mockIPC((cmd, args) => {
    if (cmd === 'get_snapshot') return snap;
    if (cmd === 'get_stats') return STATS;
    if (cmd === 'get_settings') return settings;
    if (cmd === 'set_settings') { settings = { ...(args as { settings: Settings }).settings, usageWarnPct: Math.min(95, Math.max(50, (args as { settings: Settings }).settings.usageWarnPct)) }; return settings; }
    if (cmd === 'hooks_status') return { state: q.get('hooks') ?? 'installed', text: q.get('hooks') === 'failed' ? 'Could not write settings.json' : '' };
    if (cmd === 'install_hooks') return { state: 'installed', text: '' };
    if (cmd === 'uninstall_hooks') return { state: 'not-installed', text: '' };
    if (cmd === 'get_card') return card === 'stats' ? { kind: 'stats', anchorX: 0, width: 300, height: 250 } : card == null ? null : { kind: 'agent', sessionId: snap.sessions[+card]?.id, anchorX: 0, width: 268, height: 200 };
    if (cmd === 'focus_session') return { ok: true, reason: null };
  }, { shouldMockEvents: true });
}
