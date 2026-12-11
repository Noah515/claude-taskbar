import { describe, expect, it } from 'vitest';
import fixture from '../../src-tauri/tests/fixtures/snapshot.example.json';
import type { AgentState, SessionView, Snapshot } from './contract';
import { ACCESSORIES, assignAccessories, buildLayout, folds, order } from './layout';

const snap = fixture as unknown as Snapshot; // typecheck also proves the shape against contract.ts
const sess = (id: string, state: AgentState, last = 0, sub: SessionView['subagents'] = []): SessionView =>
  ({ ...snap.sessions[0], id, project: id, state, lastEventAtMs: last, subagents: sub, childNeedsYou: false });
const withSessions = (sessions: SessionView[], budgetPx = 440): Snapshot => ({ ...snap, sessions, budgetPx });

describe('fixture decode', () => {
  it('parses and renders one slot per session with the amber chip', () => {
    const l = buildLayout(snap);
    expect(l.slots).toHaveLength(snap.sessions.length);
    expect(l.slots[0]).toMatchObject({ id: snap.sessions[0].id, project: 'api-server', state: 'needs-permission', chip: true });
    expect(l.slots[0].minis).toEqual(['working']);
    expect(l.more).toBeNull();
  });
});

describe('accessories', () => {
  const at = (project: string, startedAtMs: number) => ({ ...sess(project, 'typing'), project, startedAtMs });
  const names = Array.from({ length: 6 }, (_, i) => 'proj' + i);
  const ss = names.map((n, i) => at(n, i));
  it('collision rule: preferred accessory, else next free; same project shares; kept while live', () => {
    const a = assignAccessories(ss);
    expect(new Set(a.values()).size).toBe(6); // 6 projects, 6 distinct accessories
    expect(assignAccessories([...ss, at('proj0', 99)]).get('proj0')).toBe(a.get('proj0')); // same project shares
    const held = a.get('proj0')!;
    const next = assignAccessories([at('proj0', 0), at('proj0-twin', 1)], new Map([['proj0', held]]));
    expect(next.get('proj0')).toBe(held);
    expect(next.get('proj0-twin')).not.toBe(held);
    const prev = assignAccessories(ss.slice(0, 3));
    expect(assignAccessories(ss, prev).get('proj0')).toBe(prev.get('proj0')); // stable while live
    expect(assignAccessories(ss.slice(1), prev).has('proj0')).toBe(false); // freed once it ends
    expect(ACCESSORIES).toHaveLength(6);
  });
  it('every slot carries its project accessory; the empty placeholder has no session', () => {
    const l = buildLayout(withSessions(ss.slice(0, 3)));
    expect(new Set(l.slots.map(s => s.acc)).size).toBe(3);
    expect(buildLayout(withSessions([])).slots[0].id).toBe('');
  });
  it('group widths: 8 px padding + sprite + 2 px + minis, 10 px between groups', () => {
    const one = { id: 'x', type: 't', state: 'running' as AgentState, tool: null, startedAtMs: 0, label: null };
    const l = buildLayout(withSessions([sess('a', 'typing', 0, [one, { ...one, id: 'y' }]), sess('b', 'thinking')]));
    expect(l.slots.map(s => s.width)).toEqual([8 + 24 + 2 + 28, 8 + 24]);
    expect(l.width).toBe(12 + 95 + 16 + 62 + 10 + 32);
  });
});

describe('layout', () => {
  it('a single subagent keeps its mini when minis fold; two or more fold into a badge', () => {
    const one = { id: 'x', type: 't', state: 'running' as AgentState, tool: null, startedAtMs: 0, label: null };
    expect(folds(1, true)).toBe(false);
    expect(folds(2, true)).toBe(true);
    expect(folds(2, false)).toBe(false);
    expect(buildLayout(withSessions([sess('a', 'typing', 0, [one])], 300)).slots[0].miniCount).toBe(1);
  });
  it('orders by urgency, keeps slots stable within a class', () => {
    const ss = [sess('a', 'asleep'), sess('b', 'typing', 1), sess('c', 'needs-permission'), sess('d', 'typing', 2)];
    expect(order(ss).map(s => s.id)).toEqual(['c', 'd', 'b', 'a']);
    expect(order(ss, ['b', 'd']).map(s => s.id)).toEqual(['c', 'b', 'd', 'a']);
  });
  it('caps at 5 slots and folds the rest into +N (amber if hidden one needs you)', () => {
    const ss = ['a', 'b', 'c', 'd', 'e'].map(i => sess(i, 'typing')).concat(sess('f', 'stale'));
    expect(buildLayout(withSessions(ss, 1000)).more).toEqual({ count: 1, needsYou: false });
  });
  it('collapses c1..c4 in order as the budget shrinks', () => {
    const one = { id: 'x', type: 't', state: 'running' as AgentState, tool: null, startedAtMs: 0, label: null };
    const sub = [one, { ...one, id: 'y' }];
    const ss = ['a', 'b', 'c', 'd', 'e'].map(i => sess(i, 'typing', 0, sub));
    const L = (b: number) => buildLayout(withSessions(ss, b));
    expect(L(1000)).toMatchObject({ foldMinis: false, hideReset: false });
    expect(L(420)).toMatchObject({ foldMinis: true, hideReset: true });
    expect(L(420).slots).toHaveLength(5);
    const tiny = L(250);
    expect(tiny.slots.length).toBeLessThan(5);
    expect(tiny.more).not.toBeNull();
  });
  it('shows one sleeping placeholder with zero sessions', () => {
    expect(buildLayout(withSessions([])).slots[0]).toMatchObject({ id: '', project: '', state: 'asleep' });
  });
});
