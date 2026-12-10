import { describe, expect, it } from 'vitest';
import fixture from '../../src-tauri/tests/fixtures/snapshot.example.json';
import type { Snapshot, UsageView } from './contract';
import { fmtDuration, meter } from './usage';
import { cardHtml, subagentName, subagentNames } from './cardView';
import { statsHtml } from './statsView';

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
  it('forecast: tooltip always, strip only within 60 min and before the reset', () => {
    const at = (ms: number | null) => ({ ...snap.usage, fiveHourFullAtMs: ms });
    expect(meter(at(null), now).tip).not.toContain('At this pace');
    const far = meter(at(now + 3 * 3600_000), now);
    expect(far.tip).toMatch(/\nAt this pace: limit at \d/);
    expect(far.soon).toBe('');
    expect(meter(at(now + 38 * 60_000), now).soon).toBe('38m');
    expect(meter(at(now - 1000), now).soon).toBe('');
  });
  it('unavailable shows the retry countdown, or last-updated when unknown', () => {
    const u: UsageView = { status: 'unavailable', reason: 'network', fiveHour: null, sevenDay: null, fetchedAtMs: now - 12 * 60_000, nextPollAtMs: now + 4 * 60_000, fiveHourFullAtMs: null };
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
    expect(h).toContain('Find usage of the poller');
    expect(h).not.toContain('context');
    expect(h).toContain('Click to answer in the terminal');
  });
  it('names subagent rows: label first, prettified type otherwise, numbers only identical text', () => {
    const s = (type: string, label: string | null = null) => ({ type, label });
    expect(subagentName(s('general-purpose'))).toBe('Agent');
    expect(subagentName(s('explore'))).toBe('Explore');
    expect(subagentName(s('Plan'))).toBe('Plan');
    expect(subagentName(s('code-reviewer'))).toBe('Code Reviewer');
    expect(subagentName(s('explore', 'Search auth middleware'))).toBe('Search auth middleware');
    expect(subagentNames([s('explore', 'A'), s('explore', 'B')])).toEqual(['A', 'B']);
    expect(subagentNames([s('explore'), s('explore'), s('plan')])).toEqual(['Explore 1', 'Explore 2', 'Plan']);
    const h = cardHtml({ ...snap.sessions[0], subagents: [{ ...snap.sessions[0].subagents[0], label: 'Search auth middleware' }] }, 0, 1);
    expect(h).toContain('title="Search auth middleware"');
  });
  it('shows per-session tokens and cost only when known', () => {
    const s = snap.sessions[0];
    expect(cardHtml(s, 0, 1, { tokens: 1_240_000, estCostUsd: 3.824, messages: 5 })).toContain('1.2M tokens · $3.82 est.');
    expect(cardHtml(s, 0, 1)).not.toContain('tokens');
  });
  it('adopted sessions say elapsed is unknown', () => {
    expect(cardHtml({ ...snap.sessions[0], adopted: true, canFocus: false, state: 'thinking' }, 0, 1)).toContain('elapsed unknown');
  });
});

describe('stats popover', () => {
  const stats = {
    dayStartMs: Date.UTC(2026, 11, 9, 12), sessions: 7, messages: 63, tokens: { input: 1, output: 2, cacheRead: 3, cacheWrite: 4, total: 3_800_000 },
    estCostUsd: 11.456, hourly: [...Array(15).fill(0), 12, ...Array(8).fill(1)], busiestHour: 15, streakDays: 12, unpricedModels: [], priceTableVersion: 'x', computing: false, bySession: {},
  };
  it('renders the numbers, 24 bars with the busiest hour marked, and the footer', () => {
    const h = statsHtml(stats);
    expect(h).toContain('<b>7</b><span>sessions</span>');
    expect(h).toContain('3.8M');
    expect(h).toContain('$11.46');
    expect(h.match(/<i class/g)).toHaveLength(24);
    expect(h.match(/class="pk"/g)).toHaveLength(1);
    expect(h).toContain('Busiest hour 3 pm');
    expect(h).toContain('12-day streak');
  });
  it('omits the footer parts when unknown', () => {
    const h = statsHtml({ ...stats, busiestHour: null, streakDays: 0 });
    expect(h).not.toContain('Busiest');
    expect(h).not.toContain('streak');
  });
});
