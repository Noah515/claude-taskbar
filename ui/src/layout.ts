// Pure layout: urgency order, stable slots, 5-slot cut, "+N", collapse order (c1..c4).
import type { AgentState, SessionView, Snapshot, SubagentView } from './contract';

export const MAX_SLOTS = 5;
export type MiniKind = 'asleep' | 'working' | 'thinking' | 'needs-permission' | 'done';
export interface Slot { id: string; project: string; state: AgentState; chip: boolean; minis: MiniKind[]; miniCount: number; childDot: boolean; sweat: boolean; width: number }
export interface Layout {
  slots: Slot[]; more: { count: number; needsYou: boolean } | null;
  hideNames: boolean; foldMinis: boolean; hideReset: boolean; width: number;
}

const RANK: Record<AgentState, number> = {
  'needs-permission': 0, error: 1, typing: 2, searching: 2, running: 2, thinking: 3, done: 4, asleep: 5, stale: 6,
};
export const miniKind = (s: AgentState): MiniKind =>
  s === 'typing' || s === 'searching' || s === 'running' ? 'working'
  : s === 'thinking' || s === 'needs-permission' || s === 'done' ? s : 'asleep';

/** Urgency order; ties keep the previous slot position (stable), new sessions by latest event. */
export function order(sessions: SessionView[], prev: string[] = []): SessionView[] {
  const pos = (id: string) => { const i = prev.indexOf(id); return i < 0 ? -1 : i; };
  return [...sessions].sort((a, b) =>
    RANK[a.state] - RANK[b.state]
    || (pos(a.id) < 0 ? 0 : 1) - (pos(b.id) < 0 ? 0 : 1)
    || (pos(a.id) >= 0 ? pos(a.id) - pos(b.id) : b.lastEventAtMs - a.lastEventAtMs));
}

const METER = 95, METER_COMPACT = 52, PAD = 12, GAP = 16, SLOT_GAP = 4, MORE = 32, BADGE = 28;
/** A single subagent always shows its own mini; the count badge is for two or more. */
export const folds = (miniCount: number, foldMinis: boolean) => foldMinis && miniCount >= 2;
function slotWidth(s: { id: string; chip: boolean; miniCount: number }, hideNames: boolean, foldMinis: boolean) {
  if (!s.id) return 34; // empty state: sprite only
  if (!hideNames) return 58;
  const minis = s.miniCount === 0 ? 0 : folds(s.miniCount, foldMinis) ? BADGE : s.miniCount === 1 ? 14 : 26;
  return Math.max(8 + 24 + minis, s.chip ? 58 : 0);
}

/** Estimated hover card height in px (the window is sized from this; the card page is fixed-width). */
export function cardHeight(s: SessionView): number {
  const subs = Math.min(s.subagents.length, 6);
  return 24 + 18 + 24 + 38 + (subs ? 19 + 22 * subs : 0) + 24 + 2;
}

export function buildLayout(snap: Snapshot, prev: string[] = []): Layout {
  const sorted = order(snap.sessions, prev);
  const toSlot = (s: SessionView): Slot => ({
    id: s.id, project: s.project, state: s.state, chip: s.state === 'needs-permission',
    minis: s.subagents.slice(0, 4).map((a: SubagentView) => miniKind(a.state)), miniCount: s.subagents.length,
    childDot: s.childNeedsYou && s.state !== 'needs-permission',
    sweat: snap.sweat && ['typing', 'searching', 'running', 'thinking'].includes(s.state), width: 58,
  });
  const empty: Slot = { id: '', project: '', state: 'asleep', chip: false, minis: [], miniCount: 0, childDot: false, sweat: false, width: 58 };
  const all = sorted.length ? sorted.map(toSlot) : [empty];
  const lv = [[false, false, false], [true, false, false], [true, true, false], [true, true, true]];
  let shown = Math.min(MAX_SLOTS, all.length);
  for (let step = 0; ; step++) {
    const [hideNames, foldMinis, hideReset] = lv[Math.min(step, 3)];
    if (step > 3) shown--; // c4: fold lowest urgency into +N
    const vis = all.slice(0, Math.max(shown, 1)).map(s => ({ ...s, width: slotWidth(s, hideNames, foldMinis) }));
    const hidden = all.slice(vis.length);
    const more = hidden.length ? { count: hidden.length, needsYou: hidden.some(s => s.chip) } : null;
    const width = PAD + (hideReset ? METER_COMPACT : METER) + GAP + vis.reduce((w, s) => w + s.width, 0)
      + SLOT_GAP * (vis.length - 1) + (more ? SLOT_GAP + MORE : 0);
    // shortcut: below one slot we stop and overflow, strip is clamped by Rust anyway
    if (width <= snap.budgetPx || (step >= 3 && vis.length <= 1)) return { slots: vis, more, hideNames, foldMinis, hideReset, width };
  }
}
export const STATS_CARD = { width: 300, height: 232 };
