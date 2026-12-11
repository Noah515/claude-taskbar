// Pure HTML for the hover card.
import type { AgentState, SessionView, Stats, SubagentView } from './contract';
import { compact } from './statsView';

export type SessionSpend = Stats['bySession'][string];
import { ACCESSORIES, miniKind, sharedAccessory } from './layout';
import { spritePx, sprite } from './render';
import { fmtDuration } from './usage';

const esc = (s: string) => s.replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);
const LABEL: Record<AgentState, string> = {
  typing: 'typing', searching: 'searching', running: 'running', thinking: 'thinking', 'needs-permission': 'needs you',
  done: 'done', asleep: 'asleep', stale: 'no signal', error: 'error',
};
const clock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
const mmss = (ms: number) => { const s = Math.max(0, Math.floor(ms / 1000)); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; };
const toolLine = (t: { name: string; target: string | null } | null) => (t ? `${t.name}${t.target ? ' ' + t.target : ''}` : '');

const TYPE_NAMES: Record<string, string> = { 'general-purpose': 'Agent', explore: 'Explore', plan: 'Plan' };

/** Row text: the spawn description when present, else a readable type name. */
export function subagentName(a: Pick<SubagentView, 'type' | 'label'>): string {
  if (a.label?.trim()) return a.label.trim();
  const known = TYPE_NAMES[a.type.toLowerCase()];
  return known ?? a.type.replace(/[-_]+/g, ' ').split(' ').map(w => w.charAt(0).toUpperCase() + w.slice(1)).join(' ');
}

/** Names for a list of rows; rows whose text would be identical get " 1", " 2", ... */
export function subagentNames(list: Pick<SubagentView, 'type' | 'label'>[]): string[] {
  const base = list.map(subagentName), seen: Record<string, number> = {};
  return base.map(n => (base.filter(x => x === n).length > 1 ? `${n} ${(seen[n] = (seen[n] ?? 0) + 1)}` : n));
}

/** Share of the last hour's tokens; the flame marks the single hottest session. */
export function burnRow(s: SessionView, dpr: number): string {
  if (s.burnShare == null) return '';
  const flame = s.burnHot ? `<i class="fi" style="--px:${spritePx(8, dpr)}px;--h:${spritePx(9, dpr)}px;background-image:url(sprites/flame-icon.png)"></i>` : '';
  return `<div class="meta burn">${flame}Using ${Math.round(s.burnShare * 100)}% of the last hour</div>`;
}

export function cardHtml(s: SessionView, now: number, dpr: number, spend?: SessionSpend, all: SessionView[] = [s]): string {
  const need = s.state === 'needs-permission';
  const live = !['asleep', 'done', 'stale'].includes(s.state);
  const turn = live && !s.adopted ? ` · ${fmtDuration(now - (s.turnStartedAtMs ?? s.startedAtMs))}` : '';
  const tool = need && s.pending ? toolLine({ name: s.pending.toolName ?? '', target: s.pending.target }) : toolLine(s.tool);
  const meta = s.adopted ? 'started before widget · elapsed unknown'
    : [s.contextPct != null ? `context ${s.contextPct}%` : '', s.cacheHitPct != null ? `cache ${s.cacheHitPct}%` : '', `started ${clock(s.startedAtMs)}`].filter(Boolean).join(' · ');
  const names = subagentNames(s.subagents.slice(0, 6));
  const subs = s.subagents.slice(0, 6).map((a, i) => `${sprite(`mini-${miniKind(a.state)}`, 14, dpr)}<span class="t" title="${esc(names[i])}">${esc(names[i])}</span><span class="s">${LABEL[a.state]}</span><span class="e">${mmss(now - a.startedAtMs)}</span>`).join('');
  const hint = need ? 'Click to answer in the terminal' : s.canFocus ? 'Click to open this terminal' : 'Click to look for this terminal (best effort)';
  return `<div class="hd"><b><i class="ai" style="--px:${spritePx(12, dpr)}px;background-image:url(sprites/acc/icon-${ACCESSORIES[sharedAccessory(all, s.project)]}.png)"></i>${esc(s.project)}</b><span class="st${need ? ' need' : ''}">${LABEL[s.state]}${turn}</span></div>`
    + (tool ? `<div class="tool" title="${esc(tool)}">${esc(tool)}</div>` : '')
    + `<div class="meta">${meta}</div>`
    + burnRow(s, dpr)
    + (spend ? `<div class="meta" title="API-equivalent estimate, not your bill">${compact(spend.tokens)} tokens · $${spend.estCostUsd.toFixed(2)} est.</div>` : '')
    + (subs ? `<div class="sub">${subs}</div>` : '')
    + `<div class="hint">${hint}</div>`;
}
