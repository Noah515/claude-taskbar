import { describe, expect, it } from 'vitest';
import fixture from '../../src-tauri/tests/fixtures/snapshot.example.json';
import type { Settings, Snapshot } from './contract';
import { burnRow } from './cardView';
import { ctxStage, heatStep } from './heat';
import { buildLayout } from './layout';
import { applyChange, hooksHtml, settingsHtml } from './settingsView';

const snap = fixture as unknown as Snapshot;
const defaults: Settings = { soundsPermission: true, soundsDone: true, toastPermission: true, toastDone: false, toastUsage: true, usageWarnPct: 80, startWithWindows: false };

describe('settings form', () => {
  it('renders one labelled control per setting with the stored values', () => {
    const h = settingsHtml(defaults);
    for (const id of ['soundsPermission', 'soundsDone', 'toastPermission', 'toastDone', 'toastUsage', 'startWithWindows', 'usageWarnPct']) expect(h).toContain(`id="${id}"`);
    expect(h).not.toMatch(/id="toastDone"[^>]*checked/); // toastDone is off
    expect(h).toMatch(/id="toastPermission"[^>]*checked/);
    expect(h).toContain('value="80"');
    expect(h).toContain('80%');
    expect(h.toLowerCase()).not.toContain('hotkey');
  });
  it('a change replaces exactly one field; the threshold is clamped to 50..95', () => {
    expect(applyChange(defaults, 'toastDone', true)).toEqual({ ...defaults, toastDone: true });
    expect(applyChange(defaults, 'usageWarnPct', 99).usageWarnPct).toBe(95);
    expect(applyChange(defaults, 'usageWarnPct', 10).usageWarnPct).toBe(50);
    expect(applyChange(defaults, 'usageWarnPct', 87.4).usageWarnPct).toBe(87);
  });
  it('hook buttons follow the status', () => {
    expect(hooksHtml({ state: 'installed', text: '' })).toMatch(/id="uninstall"/);
    expect(hooksHtml({ state: 'installed', text: '' })).not.toMatch(/id="install"/);
    expect(hooksHtml({ state: 'outdated', text: '' })).toContain('Repair');
    expect(hooksHtml({ state: 'not-installed', text: '' })).toContain('Install');
    const bad = hooksHtml({ state: 'failed', text: '<oops>' });
    expect(bad).toContain('&lt;oops&gt;');
    expect(bad).toContain('role="alert"');
    expect(hooksHtml({ state: 'installed', text: '' }, true)).toContain('disabled');
  });
});

describe('usage heat and context backpack', () => {
  const usage = (five: number, seven: number | null) => ({
    ...snap.usage, fiveHour: { pct: five, precise: five, resetsAtMs: null }, sevenDay: seven == null ? null : { pct: seven, precise: seven, resetsAtMs: null },
  });
  it('heat steps at the warn setting, 90 and 97, from the higher of the two windows', () => {
    expect([79, 80, 89, 90, 96, 97].map(p => heatStep(usage(p, null), 80))).toEqual([0, 1, 1, 2, 2, 3]);
    expect(heatStep(usage(10, 91), 80)).toBe(2);
    expect(heatStep(usage(85, null), 70)).toBe(1);
    expect(heatStep(usage(92, null), 95)).toBe(0);
  });
  it('backpack stages: none below 40, then 40-69, 70-89, 90+', () => {
    expect([null, 0, 39, 40, 69, 70, 89, 90, 100].map(ctxStage)).toEqual([0, 0, 0, 1, 1, 2, 2, 3, 3]);
  });
  it('slots carry the stage and the flame; the card shows the share row only when known', () => {
    const s = { ...snap.sessions[0], contextPct: 75, burnHot: true, burnShare: 0.62 };
    const l = buildLayout({ ...snap, sessions: [s] });
    expect(l.slots[0]).toMatchObject({ ctx: 2, hot: true });
    expect(burnRow(s, 2)).toContain('Using 62% of the last hour');
    expect(burnRow(s, 2)).toContain('class="fi"');
    expect(burnRow({ ...s, burnHot: false }, 2)).not.toContain('class="fi"');
    expect(burnRow({ ...s, burnShare: null }, 2)).toBe('');
  });
});
