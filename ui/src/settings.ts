// Settings page: every control applies immediately (no Save button).
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { HooksStatus, Settings, Snapshot } from './contract';
import { applyChange, hooksHtml, settingsHtml } from './settingsView';

const app = document.getElementById('app')!;
app.innerHTML = '<div id="form"></div><div id="hooks"></div><div id="msg" role="alert"></div>';
const form = document.getElementById('form')!, hooksEl = document.getElementById('hooks')!, msg = document.getElementById('msg')!;
let current: Settings | null = null;
let hooks: HooksStatus = { state: 'not-installed', text: '' };

function drawForm(s: Settings) {
  const focused = document.activeElement?.id;
  current = s;
  form.innerHTML = settingsHtml(s);
  if (focused) document.getElementById(focused)?.focus();
}
const drawHooks = (busy = false) => { hooksEl.innerHTML = hooksHtml(hooks, busy); };
const same = (a: Settings, b: Settings) => JSON.stringify(a) === JSON.stringify(b);

async function save(next: Settings) {
  msg.textContent = '';
  current = next;
  try {
    const stored = await invoke<Settings>('set_settings', { settings: next });
    if (!same(stored, next)) drawForm(stored); // e.g. the threshold was clamped
    else current = stored;
  } catch (e) {
    msg.textContent = `Couldn't save: ${String(e)}`;
    drawForm(await invoke<Settings>('get_settings')); // show what is really stored
  }
}

form.addEventListener('input', e => {
  const t = e.target as HTMLInputElement;
  if (t.id === 'usageWarnPct') { // label follows the thumb; commit on release (change)
    document.getElementById('warnVal')!.textContent = `${t.value}%`;
    t.style.setProperty('--fill', `${((+t.value - 50) / 45) * 100}%`);
  }
});
form.addEventListener('change', e => {
  const t = e.target as HTMLInputElement;
  if (!current || !t.id) return;
  void save(applyChange(current, t.id as keyof Settings, t.type === 'checkbox' ? t.checked : +t.value));
});

hooksEl.addEventListener('click', async e => {
  const id = (e.target as HTMLElement).closest('button')?.id;
  if (id !== 'install' && id !== 'uninstall') return;
  drawHooks(true);
  try { hooks = await invoke<HooksStatus>(id === 'install' ? 'install_hooks' : 'uninstall_hooks'); }
  catch (err) { hooks = { state: 'failed', text: String(err) }; }
  drawHooks();
});

async function start() {
  if (import.meta.env.DEV && location.search.includes('mock')) await (await import('./mock')).installMock();
  await listen<Settings>('settings', e => { if (!current || !same(current, e.payload)) drawForm(e.payload); });
  const theme = (s: Snapshot | null) => { if (s) document.documentElement.dataset.theme = s.theme; };
  await listen<Snapshot>('snapshot', e => theme(e.payload));
  theme(await invoke<Snapshot | null>('get_snapshot'));
  drawForm(await invoke<Settings>('get_settings'));
  hooks = await invoke<HooksStatus>('hooks_status');
  drawHooks();
}
void start();
