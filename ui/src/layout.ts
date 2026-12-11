// Pure layout: urgency order, stable slots, 5-slot cut, "+N", collapse order (c1..c4).
import { ctxStage } from './heat';
import type { AgentState, SessionView, Snapshot, SubagentView } from './contract';

export const MAX_SLOTS = 5;
export type MiniKind = 'asleep' | 'working' | 'thinking' | 'needs-permission' | 'done';
export interface Slot { id: string; project: string; acc: number; ctx: number; hot: boolean; state: AgentState; chip: boolean; amber: boolean; minis: MiniKind[]; miniCount: number; childDot: boolean; sweat: boolean; width: number }
export interface Layout {
  slots: Slot[]; more: { count: number; needsYou: boolean } | null;
  foldMinis: boolean; hideReset: boolean; width: number; accs: Map<string, number>;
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

// order from design/sprites/accessories.json (overlay files in sprites/acc/<name>-<state>.png)
export const ACCESSORIES = ['cap', 'headphones', 'glasses', 'bow', 'beanie', 'crown'] as const;
const preferredAccessory = (folder: string) => {
  let h = 5381;
  for (const ch of folder.toLowerCase()) h = (Math.imul(h, 33) + ch.codePointAt(0)!) >>> 0;
  return h % ACCESSORIES.length;
};

/**
 * Accessory per project: the folder-name hash's preferred one, or the next free one if another project already holds it.
 * A project keeps its accessory while it has a session, and its sessions share it. Sessions are taken in start order.
 */
export function assignAccessories(sessions: SessionView[], prev: Map<string, number> = new Map()): Map<string, number> {
  const live = new Set(sessions.map(s => s.project));
  const out = new Map([...prev].filter(([p]) => live.has(p)));
  for (const s of [...sessions].sort((x, y) => x.startedAtMs - y.startedAtMs)) {
    if (out.has(s.project)) continue;
    const taken = new Set(out.values());
    let h = preferredAccessory(s.project);
    for (let i = 0; i < ACCESSORIES.length && taken.has(h); i++) h = (h + 1) % ACCESSORIES.length; // more than 6 projects: share the preferred one
    out.set(s.project, h);
  }
  return out;
}

function baseWidth(s: { id: string; miniCount: number }, foldMinis: boolean) {
  if (!s.id) return 24 + SLOT_PAD; // empty state: sprite only
  const minis = s.miniCount === 0 ? 0 : MINI_GAP + (folds(s.miniCount, foldMinis) ? BADGE : s.miniCount === 1 ? 14 : 28);
  return SLOT_PAD + 24 + minis;
}

/** Estimated hover card height in px (the window is sized from this; the card page is fixed-width). */
export function cardHeight(s: SessionView): number {
  const subs = Math.min(s.subagents.length, 6);
  return 24 + 18 + 24 + 38 + (s.burnShare == null ? 0 : 20) + (subs ? 19 + 22 * subs : 0) + 24 + 2;
}

/** The strip owns accessory assignment and publishes it so the card window shows the same icon. */
const ACC_KEY = 'projectAccessories';
export const publishAccessories = (m: Map<string, number>) => { try { localStorage.setItem(ACC_KEY, JSON.stringify([...m])); } catch { /* storage unavailable: card falls back to its own assignment */ } };
export function sharedAccessory(sessions: SessionView[], project: string): number {
  try { const m = new Map<string, number>(JSON.parse(localStorage.getItem(ACC_KEY) ?? '[]')); if (m.has(project)) return m.get(project)!; } catch { /* fall through */ }
  return assignAccessories(sessions).get(project) ?? 0;
}

export function buildLayout(snap: Snapshot, prev: string[] = [], prevAcc?: Map<string, number>): Layout {
  const sorted = order(snap.sessions, prev);
  const accs = assignAccessories(snap.sessions, prevAcc);
  const toSlot = (s: SessionView): Slot => ({
    id: s.id, project: s.project, acc: accs.get(s.project) ?? 0, ctx: ctxStage(s.contextPct), hot: s.burnHot, state: s.state, chip: s.state === 'needs-permission',
    amber: s.state === 'needs-permission' || s.childNeedsYou,
    minis: s.subagents.slice(0, 4).map((a: SubagentView) => miniKind(a.state)), miniCount: s.subagents.length,
    childDot: s.childNeedsYou && s.state !== 'needs-permission',
    sweat: snap.sweat && ['typing', 'searching', 'running', 'thinking'].includes(s.state), width: 32,
  });
  const empty: Slot = { id: '', project: '', acc: 0, ctx: 0, hot: false, state: 'asleep', chip: false, amber: false, minis: [], miniCount: 0, childDot: false, sweat: false, width: 32 };
  const all = sorted.length ? sorted.map(toSlot) : [empty];
  // steps: 0 full, 1 fold minis, 2 also compact meter, 3+ fewer slots
  const lv = [[false, false], [true, false], [true, true]];
  let shown = Math.min(MAX_SLOTS, all.length);
  for (let step = 0; ; step++) {
    const [foldMinis, hideReset] = lv[Math.min(step, 2)];
    if (step > 2) shown--; // c4: fold lowest urgency into +N
    const vis = all.slice(0, Math.max(shown, 1));
    const slots = vis.map(s => ({ ...s, width: baseWidth(s, foldMinis) }));
    const hidden = all.slice(vis.length);
    const more = hidden.length ? { count: hidden.length, needsYou: hidden.some(s => s.amber) } : null;
    const width = PAD + (hideReset ? METER_COMPACT : METER) + GAP + slots.reduce((w, s) => w + s.width, 0)
      + SLOT_GAP * (slots.length - 1) + (more ? SLOT_GAP + MORE : 0);
    // shortcut: below one slot we stop and overflow, strip is clamped by Rust anyway
    if (width <= snap.budgetPx || (step >= 2 && slots.length <= 1)) return { slots, more, foldMinis, hideReset, width, accs };
  }
}
export const STATS_CARD = { width: 300, height: 250 };
