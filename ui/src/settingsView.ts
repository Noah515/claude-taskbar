// Pure pieces of the Settings page: form HTML from state, and applying one control change.
import type { HooksStatus, Settings } from './contract';

export const WARN_MIN = 50, WARN_MAX = 95;
type BoolKey = Exclude<{ [K in keyof Settings]: Settings[K] extends boolean ? K : never }[keyof Settings], never>;

/** The new Settings after control `id` changed to `value`; the threshold is clamped like the backend does. */
export function applyChange(s: Settings, id: keyof Settings, value: boolean | number): Settings {
  if (id === 'usageWarnPct') return { ...s, usageWarnPct: Math.min(WARN_MAX, Math.max(WARN_MIN, Math.round(Number(value)))) };
  return { ...s, [id]: Boolean(value) };
}

const sw = (id: BoolKey, label: string, s: Settings) =>
  `<input type="checkbox" role="switch" class="sw" id="${id}" aria-label="${label}"${s[id] ? ' checked' : ''}>`;

export function settingsHtml(s: Settings): string {
  const pct = ((s.usageWarnPct - WARN_MIN) / (WARN_MAX - WARN_MIN)) * 100;
  return `<section><h2>Notifications</h2><div class="card">
    <div class="cols" aria-hidden="true"><span class="grow"></span><span>Sound</span><span>Toast</span></div>
    <div class="r"><label class="grow" for="soundsPermission">Needs permission</label><span class="c">${sw('soundsPermission', 'Sound for needs permission', s)}</span><span class="c">${sw('toastPermission', 'Toast for needs permission', s)}</span></div>
    <div class="r"><label class="grow" for="soundsDone">Task finished</label><span class="c">${sw('soundsDone', 'Sound for task finished', s)}</span><span class="c">${sw('toastDone', 'Toast for task finished', s)}</span></div>
    <div class="r"><label class="grow" for="toastUsage">Usage warning</label><span class="c"></span><span class="c">${sw('toastUsage', 'Toast for usage warning', s)}</span></div>
    <div class="r tall"><label class="grow" for="usageWarnPct">Warn at</label>
      <input type="range" id="usageWarnPct" min="${WARN_MIN}" max="${WARN_MAX}" step="1" value="${s.usageWarnPct}" style="--fill:${pct}%">
      <output id="warnVal" for="usageWarnPct">${s.usageWarnPct}%</output></div>
  </div></section>
  <section><h2>Startup</h2><div class="card"><div class="r"><label class="grow" for="startWithWindows">Start with Windows</label>${sw('startWithWindows', 'Start with Windows', s)}</div></div></section>`;
}

const STATUS_CLASS: Record<HooksStatus['state'], string> = { installed: 'ok', outdated: 'warn', 'not-installed': 'none', failed: 'warn' };
const STATUS_TEXT: Record<HooksStatus['state'], string> = { installed: 'Installed', outdated: 'Needs repair', 'not-installed': 'Not installed', failed: 'Setup failed' };

export function hooksHtml(h: HooksStatus, busy = false): string {
  const dis = busy ? ' disabled' : '';
  const buttons = h.state === 'installed' ? `<button id="uninstall"${dis}>Uninstall</button>`
    : h.state === 'outdated' ? `<button id="install" class="pri"${dis}>Repair</button><button id="uninstall"${dis}>Uninstall</button>`
    : `<button id="install" class="pri"${dis}>Install</button>`;
  const detail = h.state === 'failed' && h.text ? `<div class="err" role="alert">${h.text.replace(/[&<>]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c]!)}</div>` : '';
  return `<section><h2>Claude Code hooks</h2><div class="card"><div class="r tall"><span class="stat ${STATUS_CLASS[h.state]}"><i></i>${STATUS_TEXT[h.state]}</span><span class="grow"></span>${buttons}</div>${detail}</div>
    <p class="foot">Your settings file is backed up before any change.</p></section>`;
}
