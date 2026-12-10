// Pure layout: urgency order, stable slots, 5-slot cut, "+N", collapse order (c1..c4).
import type { AgentState, SessionView, Snapshot, SubagentView } from './contract';

export const MAX_SLOTS = 5;
export type MiniKind = 'asleep' | 'working' | 'thinking' | 'needs-permission' | 'done';
export interface Slot { id: string; project: string; short: string; color: number; state: AgentState; chip: boolean; amber: boolean; minis: MiniKind[]; miniCount: number; childDot: boolean; sweat: boolean; width: number }
export interface Layout {
  slots: Slot[]; more: { count: number; needsYou: boolean } | null;
  showNames: boolean; foldMinis: boolean; hideReset: boolean; width: number; hues: Map<string, number>;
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

const METER = 95, METER_COMPACT = 52, PAD = 12, GAP = 16, SLOT_GAP = 10, MORE = 28, BADGE = 24, SLOT_PAD = 8, MINI_GAP = 2;
/** A single subagent always shows its own mini; the count badge is for two or more. */
export const folds = (miniCount: number, foldMinis: boolean) => foldMinis && miniCount >= 2;

export const HUES = ['teal', 'blue', 'violet', 'green', 'pink', 'slate'] as const; // tokens --proj-<name>
const preferredHue = (folder: string) => {
  let h = 5381;
  for (const ch of folder.toLowerCase()) h = (Math.imul(h, 33) + ch.codePointAt(0)!) >>> 0;
  return h % HUES.length;
};

/**
 * Hue per project: the folder-name hash's preferred hue, or the next free one if another project already holds it.
 * A project keeps its hue while it has a session, and its sessions share it. Sessions are taken in start order.
 */
export function assignHues(sessions: SessionView[], prev: Map<string, number> = new Map()): Map<string, number> {
  const live = new Set(sessions.map(s => s.project));
  const out = new Map([...prev].filter(([p]) => live.has(p)));
  for (const s of [...sessions].sort((x, y) => x.startedAtMs - y.startedAtMs)) {
    if (out.has(s.project)) continue;
    const taken = new Set(out.values());
    let h = preferredHue(s.project);
    for (let i = 0; i < HUES.length && taken.has(h); i++) h = (h + 1) % HUES.length; // more than 6 projects: share the preferred hue
    out.set(s.project, h);
  }
  return out;
}

/** Last path segment minus common noise ("claude-", "-app", "-main"); never empty. */
export function shortName(folder: string): string {
  const seg = folder.split(/[\\/]+/).filter(Boolean).pop() ?? folder;
  const s = seg.replace(/^claude-/i, '').replace(/-(app|main)$/i, '');
  return s || seg;
}

// shortcut: no text measuring in the pure layout; a conservative per-character estimate decides whether a name fits whole.
const NAME_CHAR_PX = 6, NAME_MAX_PX = 60;
const nameWidth = (name: string) => name.length * NAME_CHAR_PX;

function baseWidth(s: { id: string; miniCount: number }, foldMinis: boolean) {
  if (!s.id) return 24 + SLOT_PAD; // empty state: sprite only
  const minis = s.miniCount === 0 ? 0 : MINI_GAP + (folds(s.miniCount, foldMinis) ? BADGE : s.miniCount === 1 ? 14 : 28);
  return SLOT_PAD + 24 + minis;
}

/** Estimated hover card height in px (the window is sized from this; the card page is fixed-width). */
export function cardHeight(s: SessionView): number {
  const subs = Math.min(s.subagents.length, 6);
  return 24 + 18 + 24 + 38 + (subs ? 19 + 22 * subs : 0) + 24 + 2;
}

/** The strip owns hue assignment and publishes it so the card window shows the same colour. */
const HUE_KEY = 'projectHues';
export const publishHues = (m: Map<string, number>) => { try { localStorage.setItem(HUE_KEY, JSON.stringify([...m])); } catch { /* storage unavailable: card falls back to its own assignment */ } };
export function sharedHue(sessions: SessionView[], project: string): number {
  try { const m = new Map<string, number>(JSON.parse(localStorage.getItem(HUE_KEY) ?? '[]')); if (m.has(project)) return m.get(project)!; } catch { /* fall through */ }
  return assignHues(sessions).get(project) ?? 0;
}

export function buildLayout(snap: Snapshot, prev: string[] = [], prevHues?: Map<string, number>): Layout {
  const sorted = order(snap.sessions, prev);
  const hues = assignHues(snap.sessions, prevHues);
  const toSlot = (s: SessionView): Slot => ({
    id: s.id, project: s.project, short: shortName(s.project), color: hues.get(s.project) ?? 0, state: s.state, chip: s.state === 'needs-permission',
    amber: s.state === 'needs-permission' || s.childNeedsYou,
    minis: s.subagents.slice(0, 4).map((a: SubagentView) => miniKind(a.state)), miniCount: s.subagents.length,
    childDot: s.childNeedsYou && s.state !== 'needs-permission',
    sweat: snap.sweat && ['typing', 'searching', 'running', 'thinking'].includes(s.state), width: 32,
  });
  const empty: Slot = { id: '', project: '', short: '', color: 0, state: 'asleep', chip: false, amber: false, minis: [], miniCount: 0, childDot: false, sweat: false, width: 32 };
  const all = sorted.length ? sorted.map(toSlot) : [empty];
  // steps: 0 names (only if every name fits whole), 1 plain, 2 fold minis, 3 also compact meter, 4+ fewer slots
  const lv = [[true, false, false], [false, false, false], [false, true, false], [false, true, true]];
  let shown = Math.min(MAX_SLOTS, all.length);
  for (let step = 0; ; step++) {
    const [names, foldMinis, hideReset] = lv[Math.min(step, 3)];
    if (step > 3) shown--; // c4: fold lowest urgency into +N
    const vis = all.slice(0, Math.max(shown, 1));
    const showNames = names && sorted.length > 0 && vis.every(s => s.short && nameWidth(s.short) <= NAME_MAX_PX);
    if (names && !showNames) continue; // names do not fit: go straight to the plain step
    const slots = vis.map(s => ({ ...s, width: Math.max(baseWidth(s, foldMinis), showNames ? nameWidth(s.short) + SLOT_PAD : 0) }));
    const hidden = all.slice(vis.length);
    const more = hidden.length ? { count: hidden.length, needsYou: hidden.some(s => s.amber) } : null;
    const width = PAD + (hideReset ? METER_COMPACT : METER) + GAP + slots.reduce((w, s) => w + s.width, 0)
      + SLOT_GAP * (slots.length - 1) + (more ? SLOT_GAP + MORE : 0);
    // shortcut: below one slot we stop and overflow, strip is clamped by Rust anyway
    if (width <= snap.budgetPx || (step >= 3 && slots.length <= 1)) return { slots, more, showNames, foldMinis, hideReset, width, hues };
  }
}
export const STATS_CARD = { width: 300, height: 232 };
