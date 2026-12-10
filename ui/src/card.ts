// Hover card page: shows the session named by the last `card` request, from the latest snapshot.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { CardRequest, Snapshot } from './contract';
import { cardHtml } from './cardView';

const root = document.getElementById('card')!;
let snap: Snapshot | null = null, req: CardRequest | null = null;

function draw() {
  const s = req?.kind === 'agent' && snap?.sessions.find(x => x.id === req!.sessionId);
  if (!s || !snap) { root.hidden = true; return; }
  document.documentElement.dataset.theme = snap.theme;
  document.documentElement.classList.toggle('paused', !snap.visible);
  root.innerHTML = cardHtml(s, Date.now(), window.devicePixelRatio || 1);
  root.hidden = false;
}

async function start() {
  if (import.meta.env.DEV && location.search.includes('mock')) await (await import('./mock')).installMock();
  await listen<Snapshot>('snapshot', e => { snap = e.payload; draw(); });
  await listen<CardRequest>('card', e => { req = e.payload; draw(); });
  snap = await invoke<Snapshot | null>('get_snapshot');
  req = await invoke<CardRequest | null>('get_card');
  draw();
  setInterval(draw, 1000); // elapsed times; the card is hidden (and idle) when not shown
}
void start();
