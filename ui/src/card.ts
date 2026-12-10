// Card page: the hover card for a session, or the stats popover, depending on the last `card` request.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { CardRequest, Snapshot, Stats } from './contract';
import { cardHtml } from './cardView';
import { statsHtml } from './statsView';

const root = document.getElementById('card')!;
let snap: Snapshot | null = null, req: CardRequest | null = null, stats: Stats | null = null;
let statsAt = 0;
/** Stats are cached by the backend; refetch at most every 30 s while hovering. */
function refreshStats() {
  if (Date.now() - statsAt < 30_000) return;
  statsAt = Date.now();
  void invoke<Stats>('get_stats').then(s => { stats = s; draw(); });
}

function draw() {
  if (snap) {
    document.documentElement.dataset.theme = snap.theme;
    document.documentElement.classList.toggle('paused', !snap.visible);
  }
  root.className = req?.kind === 'stats' ? 'stats' : '';
  if (req?.kind === 'stats') {
    if (!stats) { void invoke<Stats>('get_stats').then(s => { stats = s; draw(); }); root.hidden = true; return; }
    root.innerHTML = statsHtml(stats);
    root.hidden = false;
    return;
  }
  const s = req?.kind === 'agent' && snap?.sessions.find(x => x.id === req!.sessionId);
  if (!s) { root.hidden = true; return; }
  refreshStats();
  root.innerHTML = cardHtml(s, Date.now(), window.devicePixelRatio || 1, stats?.computing ? undefined : stats?.bySession[s.id]);
  root.hidden = false;
}

async function start() {
  if (import.meta.env.DEV && location.search.includes('mock')) await (await import('./mock')).installMock();
  await listen<Snapshot>('snapshot', e => { snap = e.payload; draw(); });
  await listen<CardRequest>('card', e => { req = e.payload; stats = null; statsAt = 0; draw(); });
  addEventListener('keydown', e => { if (e.key === 'Escape') void invoke('hide_card'); });
  snap = await invoke<Snapshot | null>('get_snapshot');
  req = await invoke<CardRequest | null>('get_card');
  draw();
  setInterval(() => { if (req?.kind === 'agent') draw(); }, 1000); // elapsed times
}
void start();
