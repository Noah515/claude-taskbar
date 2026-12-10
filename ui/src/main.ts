import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { FocusResult, Snapshot } from './contract';
import { render } from './render';

const root = document.getElementById('strip')!;
let lastWidth = 0;
function apply(s: Snapshot) {
  const w = Math.ceil(render(s, root));
  if (w !== lastWidth) { lastWidth = w; void invoke('set_strip_width', { width: w }); }
}

// click -> focus; pointerdown only, nowhere else
root.addEventListener('pointerdown', async e => {
  const id = (e.target as HTMLElement).closest<HTMLElement>('.ag')?.dataset.id;
  if (!id) return;
  const r = await invoke<FocusResult>('focus_session', { sessionId: id });
  if (!r.ok) console.warn('focus_session failed:', r.reason);
});

async function start() {
  if (import.meta.env.DEV && location.search.includes('mock')) await (await import('./mock')).installMock();
  await listen<Snapshot>('snapshot', e => apply(e.payload));
  apply(await invoke<Snapshot>('get_snapshot'));
}
void start();
