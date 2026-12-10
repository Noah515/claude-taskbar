import { describe, expect, it } from 'vitest';
import fixture from '../../src-tauri/tests/fixtures/snapshot.example.json';
import type { AgentState, SessionView, Snapshot } from './contract';
import { assignHues, buildLayout, folds, HUES, order, shortName } from './layout';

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

describe('project names and hues', () => {
  it('shortName keeps the last path segment minus common prefixes/suffixes', () => {
    expect(shortName('api-server')).toBe('api-server');
    expect(shortName('C:\\Users\\dev\\projects\\claude-taskbar')).toBe('taskbar');
    expect(shortName('/home/dev/web-app')).toBe('web');
    expect(shortName('notes-main/')).toBe('notes');
    expect(shortName('claude-')).toBe('claude-'); // never empty
    expect(shortName('app')).toBe('app');
  });
  it('hue collision rule: preferred hue, else next free; same project shares; kept while live', () => {
    const at = (project: string, startedAtMs: number) => ({ ...sess(project, 'typing'), project, startedAtMs });
    const names = Array.from({ length: 6 }, (_, i) => 'proj' + i);
    const ss = names.map((n, i) => at(n, i));
    const h = assignHues(ss);
    expect(new Set(h.values()).size).toBe(6); // 6 projects, 6 distinct hues, no collisions
    expect(h.size).toBe(6);
    expect(assignHues([...ss, at('proj0', 99)]).get('proj0')).toBe(h.get('proj0')); // same project shares
    // a later project that hashes onto a held hue takes the next free one
    const held = h.get('proj0')!;
    const next = assignHues([at('proj0', 0), at('proj0-twin', 1)], new Map([['proj0', held]]));
    expect(next.get('proj0')).toBe(held);
    // stable while live, freed once the session ends
    const prev = assignHues(ss.slice(0, 3));
    expect(assignHues(ss, prev).get('proj0')).toBe(prev.get('proj0'));
    expect(assignHues(ss.slice(1), prev).has('proj0')).toBe(false);
    expect(HUES).toHaveLength(6);
  });
  it('names show only when every name fits whole; otherwise none, never truncated', () => {
    const ok = buildLayout(withSessions([sess('api', 'typing'), sess('web', 'thinking')]));
    expect(ok.showNames).toBe(true);
    expect(ok.slots.every(s => s.width >= s.short.length * 6 + 8)).toBe(true);
    expect(buildLayout(withSessions([sess('api', 'typing'), sess('a-very-long-project-name', 'thinking')])).showNames).toBe(false);
    expect(buildLayout(withSessions([sess('api', 'typing')], 150)).showNames).toBe(false); // names never push past the budget
    expect(buildLayout(withSessions([])).showNames).toBe(false);
  });
  it('group widths: 8 px padding + sprite + 2 px + minis, 10 px between groups', () => {
    const one = { id: 'x', type: 't', state: 'running' as AgentState, tool: null, startedAtMs: 0, label: null };
    const l = buildLayout(withSessions([sess('a-very-long-project-name', 'typing', 0, [one, { ...one, id: 'y' }]), sess('b-very-long-project-name', 'thinking')]));
    expect(l.showNames).toBe(false);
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
    expect(L(1000)).toMatchObject({ showNames: true, foldMinis: false, hideReset: false });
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
