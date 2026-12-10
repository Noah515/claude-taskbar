import { describe, expect, it } from 'vitest';
import fixture from '../../src-tauri/tests/fixtures/snapshot.example.json';
import type { AgentState, SessionView, Snapshot } from './contract';
import { buildLayout, order } from './layout';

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

describe('layout', () => {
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
    const sub = [{ id: 'x', type: 't', state: 'running' as AgentState, tool: null, startedAtMs: 0 }];
    const ss = ['a', 'b', 'c', 'd', 'e'].map(i => sess(i, 'typing', 0, sub));
    const L = (b: number) => buildLayout(withSessions(ss, b));
    expect(L(1000)).toMatchObject({ hideNames: false, foldMinis: false, hideReset: false });
    expect(L(400)).toMatchObject({ hideNames: true, foldMinis: true, hideReset: false });
    expect(L(360)).toMatchObject({ foldMinis: true, hideReset: true });
    expect(L(360).slots).toHaveLength(5);
    const tiny = L(250);
    expect(tiny.slots.length).toBeLessThan(5);
    expect(tiny.more).not.toBeNull();
  });
  it('shows one sleeping placeholder with zero sessions', () => {
    expect(buildLayout(withSessions([])).slots[0]).toMatchObject({ project: 'no sessions', state: 'asleep' });
  });
});
