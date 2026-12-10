import { describe, expect, it } from 'vitest';
import fixture from '../../src-tauri/tests/fixtures/snapshot.example.json';
import type { Snapshot, UsageView } from './contract';
import { fmtDuration, meter } from './usage';
import { cardHtml } from './cardView';

const snap = fixture as unknown as Snapshot;
const now = snap.usage.fetchedAtMs!;

describe('usage meter', () => {
  it('formats the countdown and ticks down with the clock', () => {
    expect(fmtDuration(72 * 60_000)).toBe('1h 12m');
    expect(fmtDuration(26 * 3600_000)).toBe('1d 2h');
    expect(meter(snap.usage, now).reset).toBe(fmtDuration(snap.usage.fiveHour!.resetsAtMs! - now));
    expect(meter(snap.usage, now + 60_000).reset).not.toBe(meter(snap.usage, now).reset);
  });
  it('levels at 70 and 90 and puts both limits in the tooltip', () => {
    const at = (pct: number) => ({ ...snap.usage, fiveHour: { ...snap.usage.fiveHour!, pct } });
    expect([at(69), at(70), at(90)].map(u => meter(u, now).level)).toEqual(['', 'warn', 'crit']);
    expect(meter(snap.usage, now).tip).toMatch(/5-hour limit: 42% used, resets .*\nWeekly limit: 18% used, resets /);
  });
  it('unavailable shows the retry countdown, or last-updated when unknown', () => {
    const u: UsageView = { status: 'unavailable', reason: 'network', fiveHour: null, sevenDay: null, fetchedAtMs: now - 12 * 60_000, nextPollAtMs: now + 4 * 60_000 };
    expect(meter(u, now)).toMatchObject({ na: true, line2: 'retrying in 4 min', tip: "Couldn't reach Anthropic. Last updated 12 min ago." });
    expect(meter({ ...u, nextPollAtMs: null }, now).line2).toBe('last updated 12 min ago');
  });
});

describe('hover card', () => {
  it('shows project, pending tool, elapsed, subagents; no context row when unknown', () => {
    const h = cardHtml(snap.sessions[0], snap.sessions[0].lastEventAtMs, 2);
    expect(h).toContain('api-server');
    expect(h).toContain('needs you');
    expect(h).toContain('Bash npm test');
    expect(h).toContain('Explore');
    expect(h).not.toContain('context');
    expect(h).toContain('Click to answer in the terminal');
  });
  it('numbers subagents that share a type', () => {
    const a = snap.sessions[0].subagents[0];
    const h = cardHtml({ ...snap.sessions[0], subagents: [a, { ...a, id: 'b' }] }, 0, 1);
    expect(h).toContain('Explore 1');
    expect(h).toContain('Explore 2');
    expect(cardHtml(snap.sessions[0], 0, 1)).not.toContain('Explore 1');
  });
  it('adopted sessions say elapsed is unknown', () => {
    expect(cardHtml({ ...snap.sessions[0], adopted: true, canFocus: false, state: 'thinking' }, 0, 1)).toContain('elapsed unknown');
  });
});
