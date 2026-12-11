// Snapshot -> DOM. Keyed patching so unchanged slots keep their CSS animation phase.
import type { Snapshot, UsageView } from './contract';
import { ACCESSORIES, buildLayout, folds, publishAccessories, type MiniKind, type Slot } from './layout';
import { heatStep } from './heat';
import { meter } from './usage';

const FRAMES: Record<string, [number, number]> = { // [frames, fps] from design/sprites/states.json
  asleep: [4, 2], thinking: [4, 3], typing: [4, 8], searching: [4, 4], running: [4, 8], 'needs-permission': [4, 5],
  done: [4, 6], error: [2, 2], stale: [1, 1], 'overlay-sweat': [4, 3], 'overlay-sweat-mini': [4, 3],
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
const mini = (k: MiniKind, dpr: number, acc: number | null, ctx: number, heat: number) =>
  `<span class="mw">${sprite(`mini-${k}`, 14, dpr, '', heat ? `tint/tint${heat}-mini-${k}` : `mini-${k}`)}`
  + (ctx ? sprite(`mini-${k}`, 14, dpr, 'ov', `ctx/pack${ctx}-mini-${k}`) : '')
  + (acc == null ? '' : accessory(acc, `mini-${k}`, 14, dpr))
  + (heat >= 2 ? sprite('overlay-sweat-mini', 14, dpr, 'ov') : '') + '</span>';

function meterHtml(u: UsageView, hideReset: boolean, now: number) {
  const m = meter(u, now);
  if (m.na) return `<div class="use na" title="${esc(m.tip)}">usage unavailable<small>${esc(m.line2)}</small></div>`;
  return `<div class="use" title="${esc(m.tip)}"><span class="v ${m.level}">${m.pct}%</span><span class="k">5h</span><div class="bar ${m.level}"><b style="width:${m.pct}%"></b>${m.expected != null && m.expected > 0 ? `<i class="tick" style="left:${m.expected}%"></i>` : ''}</div>${hideReset ? '' : m.soon ? `<span class="r soon">limit in ${m.soon}</span>` : m.reset ? `<span class="r">resets ${m.reset}</span>` : ''}</div>`;
}

/** Layers of a main sprite: tinted base, context backpack, accessory, sweat, pant, flame. */
const PANT_STATES = new Set(['asleep', 'done', 'error', 'needs-permission', 'running', 'searching', 'thinking', 'typing']);
function mainSprite(s: Slot, acc: number | null, o: { dpr: number; heat: number }) {
  const { dpr, heat } = o, st = s.state;
  const base = sprite(st, 24, dpr, '', heat && st !== 'stale' ? `tint/tint${heat}-${st}` : st);
  const pack = s.ctx ? sprite(st, 24, dpr, 'ov', `ctx/pack${s.ctx}-${st}`) : '';
  const hat = acc == null ? '' : accessory(acc, st, 24, dpr);
  const sweat = heat >= 2 || s.sweat ? sprite('overlay-sweat', 24, dpr, 'ov') : '';
  const pant = heat === 3 && PANT_STATES.has(st) ? sprite(st, 24, dpr, 'ov', `pant/pant-${st}`) : '';
  const flame = s.hot ? `<i class="fl" style="--px:${spritePx(8, dpr)}px;--h:${spritePx(9, dpr)}px;background-image:url(sprites/flame.png);--n:3;--fps:4"></i>` : '';
  return base + pack + hat + sweat + pant + flame;
}

function slotHtml(s: Slot, o: { foldMinis: boolean; dpr: number; heat: number }) {
  const acc = s.id ? s.acc : null; // the empty placeholder wears nothing
  const m = (k: MiniKind) => mini(k, o.dpr, acc, s.ctx, o.heat);
  const dot = s.childDot ? '<i class="dot"></i>' : '';
  const minis = !s.miniCount ? '' : folds(s.miniCount, o.foldMinis) ? `<span class="badge" title="${s.miniCount} subagents">${m('working')}${s.miniCount}</span>` : `<div class="minis">${s.minis.map(m).join('')}</div>`;
  return `<div class="ag${s.chip ? ' need' : ''}" style="width:${s.width}px" data-id="${esc(s.id)}"${s.id ? '' : ' title="No Claude Code sessions running"'}><div class="row1"><div class="pw">${mainSprite(s, acc, o)}${dot}</div>${minis}</div></div>`;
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
export function render(snap: Snapshot, root: HTMLElement, now = Date.now(), warnPct = 80) {
  const dpr = window.devicePixelRatio || 1;
  const lay = buildLayout(snap, prevOrder, prevAcc);
  prevAcc = lay.accs;
  publishAccessories(lay.accs);
  prevOrder = lay.slots.map(s => s.id);
  document.documentElement.dataset.theme = snap.theme;
  root.classList.toggle('paused', !snap.visible);
  const meterEl = root.querySelector<HTMLElement>('#meter')!, agents = root.querySelector<HTMLElement>('#agents')!;
  patch(meterEl, [{ key: 'm', html: meterHtml(snap.usage, lay.hideReset, now) }]);
  const o = { foldMinis: lay.foldMinis, dpr, heat: heatStep(snap.usage, warnPct) };
  patch(agents, [
    ...lay.slots.map(s => ({ key: s.id || 'empty', html: slotHtml(s, o) })),
    ...(lay.more ? [{ key: 'more', html: `<div class="more${lay.more.needsYou ? ' need' : ''}">+${lay.more.count}</div>` }] : []),
  ]);
  return lay.width;
}
