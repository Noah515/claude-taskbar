import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { CardRequest, FocusResult, Settings, Snapshot } from './contract';
import { cardHeight, STATS_CARD } from './layout';
import { render } from './render';

const root = document.getElementById('strip')!;
// Shown until the first snapshot arrives (get_snapshot returns null before then).
const EMPTY: Snapshot = {
  v: 1, seq: 0, sessions: [], sweat: false, sounds: true, theme: 'dark', visible: true, budgetPx: 440, dpr: 1,
  usage: { status: 'unavailable', reason: null, fiveHour: null, sevenDay: null, fetchedAtMs: null, nextPollAtMs: null, fiveHourFullAtMs: null },
};
let snap = EMPTY;
let lastWidth = 0;
let warnPct = 80; // usageWarnPct setting; drives the red/sweat steps
function apply(s: Snapshot | null) {
  snap = s ?? EMPTY;
  const w = Math.ceil(render(snap, root, Date.now(), warnPct));
  if (w !== lastWidth) { lastWidth = w; void invoke('set_strip_width', { width: w }); }
}

const slotOf = (e: Event) => (e.target as HTMLElement).closest<HTMLElement>('.ag');

// meter click toggles the stats popover (also closes on click-outside / Esc, reported by `card_hidden`)
let statsOpen = false;
root.addEventListener('click', e => {
  const use = (e.target as HTMLElement).closest<HTMLElement>('.use');
  if (!use) return;
  statsOpen = !statsOpen;
  if (!statsOpen) { void invoke('hide_card'); return; }
  const req: CardRequest = { kind: 'stats', anchorX: Math.round(use.getBoundingClientRect().left), ...STATS_CARD };
  void invoke('show_card', { req });
});

// click -> focus; pointerdown only
root.addEventListener('pointerdown', async e => {
  const id = e.button === 0 ? slotOf(e)?.dataset.id : undefined;
  if (!id) return;
  const r = await invoke<FocusResult>('focus_session', { sessionId: id });
  if (!r.ok) console.warn('focus_session failed:', r.reason);
});

// right-click anywhere on the strip opens Settings (the tray icon is often hidden in the overflow)
document.addEventListener('contextmenu', e => { e.preventDefault(); void invoke('open_settings'); });

// hover card: open after 200 ms on a slot, close 100 ms after the pointer leaves
let showT: number | undefined, hideT: number | undefined;
root.addEventListener('pointerover', e => {
  const el = slotOf(e), id = el?.dataset.id;
  if (!el || !id || el.contains(e.relatedTarget as Node)) return;
  clearTimeout(hideT); clearTimeout(showT);
  showT = window.setTimeout(() => {
    const s = snap.sessions.find(x => x.id === id);
    if (!s) return;
    const req: CardRequest = { kind: 'agent', sessionId: id, anchorX: Math.round(el.getBoundingClientRect().left), width: 268, height: cardHeight(s) };
    statsOpen = false;
    void invoke('show_card', { req });
  }, 200);
});
root.addEventListener('pointerout', e => {
  const el = slotOf(e);
  if (!el || el.contains(e.relatedTarget as Node)) return;
  clearTimeout(showT); clearTimeout(hideT);
  hideT = window.setTimeout(() => { if (!statsOpen) void invoke('hide_card'); }, 100); // an open popover stays
});

async function start() {
  if (import.meta.env.DEV && location.search.includes('mock')) await (await import('./mock')).installMock();
  await listen<Snapshot>('snapshot', e => apply(e.payload));
  await listen('card_hidden', () => { statsOpen = false; });
  const setWarn = (s: Settings) => { warnPct = s.usageWarnPct; apply(snap); };
  await listen<Settings>('settings', e => setWarn(e.payload));
  try { warnPct = (await invoke<Settings>('get_settings')).usageWarnPct; } catch { /* older backend: keep the default */ }
  apply(await invoke<Snapshot | null>('get_snapshot'));
  setInterval(() => apply(snap), 60_000); // reset countdown; keyed patching only touches the meter
}
void start();
