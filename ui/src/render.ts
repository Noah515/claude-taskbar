// Snapshot -> DOM. Keyed patching so unchanged slots keep their CSS animation phase.
import type { Snapshot, UsageView } from './contract';
import { ACCESSORIES, buildLayout, folds, publishAccessories, type MiniKind, type Slot } from './layout';
import { meter } from './usage';

const FRAMES: Record<string, [number, number]> = { // [frames, fps] from design/sprites/states.json
  asleep: [4, 2], thinking: [4, 3], typing: [4, 8], searching: [4, 4], running: [4, 8], 'needs-permission': [4, 5],
  done: [4, 6], error: [2, 2], stale: [1, 1], 'overlay-sweat': [4, 3],
  'mini-asleep': [2, 2], 'mini-working': [2, 4], 'mini-thinking': [3, 3], 'mini-needs-permission': [2, 5], 'mini-done': [2, 6],
};
const esc = (s: string) => s.replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);

/** Integer scale s = max(1, round(dpr)); CSS box = base*s/dpr so device pixels stay whole. */
export const spritePx = (base: number, dpr: number) => (base * Math.max(1, Math.round(dpr))) / dpr;

/** `file` is the PNG under sprites/ (without extension); frames/fps come from `name` (overlays share the base strip's). */
export function sprite(name: string, base: number, dpr: number, cls = '', file = name) {
  const [n, fps] = FRAMES[name];
  return `<i class="sp ${cls}" style="--px:${spritePx(base, dpr)}px;background-image:url(sprites/${file}.png);--n:${n};--fps:${fps}"></i>`;
}
/** The session's accessory as a second layer over a base sprite (same box, same animation). */
export const accessory = (acc: number, name: string, base: number, dpr: number) =>
  sprite(name, base, dpr, 'ov', `acc/${ACCESSORIES[acc]}-${name}`);
const mini = (k: MiniKind, dpr: number, acc: number | null) =>
  `<span class="mw">${sprite(`mini-${k}`, 14, dpr)}${acc == null ? '' : accessory(acc, `mini-${k}`, 14, dpr)}</span>`;

function meterHtml(u: UsageView, hideReset: boolean, now: number) {
  const m = meter(u, now);
  if (m.na) return `<div class="use na" title="${esc(m.tip)}">usage unavailable<small>${esc(m.line2)}</small></div>`;
  return `<div class="use" title="${esc(m.tip)}"><span class="v ${m.level}">${m.pct}%</span><span class="k">5h</span><div class="bar ${m.level}"><b style="width:${m.pct}%"></b></div>${hideReset ? '' : m.soon ? `<span class="r soon">limit in ${m.soon}</span>` : m.reset ? `<span class="r">resets ${m.reset}</span>` : ''}</div>`;
}

function slotHtml(s: Slot, o: { foldMinis: boolean; dpr: number }) {
  const acc = s.id ? s.acc : null; // the empty placeholder wears nothing
  const sweat = s.sweat ? sprite('overlay-sweat', 24, o.dpr, 'ov') : '';
  const dot = s.childDot ? '<i class="dot"></i>' : '';
  const minis = !s.miniCount ? '' : folds(s.miniCount, o.foldMinis) ? `<span class="badge" title="${s.miniCount} subagents">${mini('working', o.dpr, acc)}${s.miniCount}</span>` : `<div class="minis">${s.minis.map(k => mini(k, o.dpr, acc)).join('')}</div>`;
  return `<div class="ag${s.chip ? ' need' : ''}" style="width:${s.width}px" data-id="${esc(s.id)}"${s.id ? '' : ' title="No Claude Code sessions running"'}><div class="row1"><div class="pw">${sprite(s.state, 24, o.dpr)}${acc == null ? '' : accessory(acc, s.state, 24, o.dpr)}${sweat}${dot}</div>${minis}</div></div>`;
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
let prevAcc: Map<string, number> | undefined;
/** Draws the strip and returns its content width in logical px. */
export function render(snap: Snapshot, root: HTMLElement, now = Date.now()) {
  const dpr = window.devicePixelRatio || 1;
  const lay = buildLayout(snap, prevOrder, prevAcc);
  prevAcc = lay.accs;
  publishAccessories(lay.accs);
  prevOrder = lay.slots.map(s => s.id);
  document.documentElement.dataset.theme = snap.theme;
  root.classList.toggle('paused', !snap.visible);
  const meterEl = root.querySelector<HTMLElement>('#meter')!, agents = root.querySelector<HTMLElement>('#agents')!;
  patch(meterEl, [{ key: 'm', html: meterHtml(snap.usage, lay.hideReset, now) }]);
  const o = { foldMinis: lay.foldMinis, dpr };
  patch(agents, [
    ...lay.slots.map(s => ({ key: s.id || 'empty', html: slotHtml(s, o) })),
    ...(lay.more ? [{ key: 'more', html: `<div class="more${lay.more.needsYou ? ' need' : ''}">+${lay.more.count}</div>` }] : []),
  ]);
  return lay.width;
}
