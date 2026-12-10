// Snapshot -> DOM. Keyed patching so unchanged slots keep their CSS animation phase.
import type { Snapshot, UsageView } from './contract';
import { buildLayout, type MiniKind, type Slot } from './layout';

const FRAMES: Record<string, [number, number]> = { // [frames, fps] from design/sprites/states.json
  asleep: [4, 2], thinking: [4, 3], typing: [4, 8], searching: [4, 4], running: [4, 8], 'needs-permission': [4, 5],
  done: [4, 6], error: [2, 2], stale: [1, 1], 'overlay-sweat': [4, 3],
  'mini-asleep': [2, 2], 'mini-working': [2, 4], 'mini-thinking': [3, 3], 'mini-needs-permission': [2, 5], 'mini-done': [2, 6],
};
const esc = (s: string) => s.replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);

/** Integer scale s = max(1, round(dpr)); CSS box = base*s/dpr so device pixels stay whole. */
export const spritePx = (base: number, dpr: number) => (base * Math.max(1, Math.round(dpr))) / dpr;

export function sprite(name: string, base: number, dpr: number, cls = '') {
  const [n, fps] = FRAMES[name];
  return `<i class="sp ${cls}" style="--px:${spritePx(base, dpr)}px;background-image:url(sprites/${name}.png);--n:${n};--fps:${fps}"></i>`;
}
const mini = (k: MiniKind, dpr: number) => sprite(`mini-${k}`, 14, dpr);

export function fmtReset(ms: number | null, now: number) {
  if (ms == null) return '';
  const m = Math.max(0, Math.round((ms - now) / 60000));
  return m >= 1440 ? `${Math.floor(m / 1440)}d ${Math.floor((m % 1440) / 60)}h` : m >= 60 ? `${Math.floor(m / 60)}h ${m % 60}m` : `${m}m`;
}

function meter(u: UsageView, hideReset: boolean, now: number) {
  const w = u.fiveHour;
  if (u.status === 'unavailable' || !w) return `<div class="use na">usage unavailable<small>${u.nextPollAtMs ? `retrying in ${Math.max(1, Math.round((u.nextPollAtMs - now) / 60000))} min` : ''}</small></div>`;
  const lv = w.pct >= 90 ? 'crit' : w.pct >= 70 ? 'warn' : '';
  return `<div class="use"><span class="v ${lv}">${w.pct}%</span><span class="k">5h</span><div class="bar ${lv}"><b style="width:${w.pct}%"></b></div>${hideReset ? '' : `<span class="r">resets ${fmtReset(w.resetsAtMs, now)}</span>`}</div>`;
}

function slotHtml(s: Slot, o: { hideNames: boolean; foldMinis: boolean; dpr: number }) {
  const sweat = s.sweat ? sprite('overlay-sweat', 24, o.dpr, 'ov') : '';
  const dot = s.childDot ? '<i class="dot"></i>' : '';
  const minis = !s.miniCount ? '' : o.foldMinis ? `<span class="badge on">+${s.miniCount}</span>` : `<div class="minis">${s.minis.map(k => mini(k, o.dpr)).join('')}</div>`;
  const name = o.hideNames && !s.chip ? '' : `<div class="nm">${esc(s.project)}</div>`;
  return `<div class="ag${s.chip ? ' need' : ''}" style="width:${s.width}px" data-id="${esc(s.id)}"><div class="row1"><div class="pw">${sprite(s.state, 24, o.dpr)}${sweat}${dot}</div>${minis}</div>${name}</div>`;
}

const cache = new Map<string, { el: HTMLElement; html: string }>();
function patch(parent: HTMLElement, items: { key: string; html: string }[]) {
  const keep = new Set(items.map(i => i.key));
  for (const [k, v] of cache) if (k.startsWith(parent.id + ':') && !keep.has(k.slice(parent.id.length + 1))) { v.el.remove(); cache.delete(k); }
  items.forEach((it, idx) => {
    const ck = `${parent.id}:${it.key}`; let c = cache.get(ck);
    if (!c || c.html !== it.html) {
      const t = document.createElement('template'); t.innerHTML = it.html;
      const el = t.content.firstElementChild as HTMLElement;
      c?.el.replaceWith(el); c = { el, html: it.html }; cache.set(ck, c);
    }
    if (parent.children[idx] !== c.el) parent.insertBefore(c.el, parent.children[idx] ?? null);
  });
}

let prevOrder: string[] = [];
export function render(snap: Snapshot, root: HTMLElement, now = Date.now()) {
  const dpr = window.devicePixelRatio || 1;
  const lay = buildLayout(snap, prevOrder);
  prevOrder = lay.slots.map(s => s.id);
  document.documentElement.dataset.theme = snap.theme;
  root.classList.toggle('paused', !snap.visible);
  const meterEl = root.querySelector<HTMLElement>('#meter')!, agents = root.querySelector<HTMLElement>('#agents')!;
  patch(meterEl, [{ key: 'm', html: meter(snap.usage, lay.hideReset, now) }]);
  const o = { hideNames: lay.hideNames, foldMinis: lay.foldMinis, dpr };
  patch(agents, [
    ...lay.slots.map(s => ({ key: s.id || 'empty', html: slotHtml(s, o) })),
    ...(lay.more ? [{ key: 'more', html: `<div class="more${lay.more.needsYou ? ' need' : ''}">+${lay.more.count}</div>` }] : []),
  ]);
  return lay.width;
}
