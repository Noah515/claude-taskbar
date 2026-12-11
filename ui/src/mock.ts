// Browser-only dev mode: ?mock[&states=needs-permission,typing,...][&theme=light][&budget=360][&usage=unavailable|stale][&subs=N][&long=1][&card=0]
import { mockIPC } from '@tauri-apps/api/mocks';
import fixture from '../../src-tauri/tests/fixtures/snapshot.example.json';
import type { AgentState, Snapshot, Stats } from './contract';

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
  if (q.get('usage') === 'unavailable') { snap.usage.status = 'unavailable'; snap.usage.reason = 'network'; snap.usage.fiveHour = null; snap.usage.sevenDay = null; snap.usage.nextPollAtMs = Date.now() + 4 * 60_000; }
  if (q.get('usage') === 'stale') { snap.usage.status = 'stale'; snap.usage.fetchedAtMs = Date.now() - 12 * 60_000; }
  const card = q.get('card');
  mockIPC(cmd => {
    if (cmd === 'get_snapshot') return snap;
    if (cmd === 'get_stats') return STATS;
    if (cmd === 'get_card') return card === 'stats' ? { kind: 'stats', anchorX: 0, width: 300, height: 250 } : card == null ? null : { kind: 'agent', sessionId: snap.sessions[+card]?.id, anchorX: 0, width: 268, height: 200 };
    if (cmd === 'focus_session') return { ok: true, reason: null };
  }, { shouldMockEvents: true });
}
