// Pure HTML for the hover card.
import type { AgentState, SessionView, Stats } from './contract';
import { compact } from './statsView';

export type SessionSpend = Stats['bySession'][string];
import { miniKind } from './layout';
import { sprite } from './render';
import { fmtDuration } from './usage';

const esc = (s: string) => s.replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);
const LABEL: Record<AgentState, string> = {
  typing: 'typing', searching: 'searching', running: 'running', thinking: 'thinking', 'needs-permission': 'needs you',
  done: 'done', asleep: 'asleep', stale: 'no signal', error: 'error',
};
const clock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
const mmss = (ms: number) => { const s = Math.max(0, Math.floor(ms / 1000)); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; };
const toolLine = (t: { name: string; target: string | null } | null) => (t ? `${t.name}${t.target ? ' ' + t.target : ''}` : '');

export function cardHtml(s: SessionView, now: number, dpr: number, spend?: SessionSpend): string {
  const need = s.state === 'needs-permission';
  const live = !['asleep', 'done', 'stale'].includes(s.state);
  const turn = live && !s.adopted ? ` · ${fmtDuration(now - (s.turnStartedAtMs ?? s.startedAtMs))}` : '';
  const tool = need && s.pending ? toolLine({ name: s.pending.toolName ?? '', target: s.pending.target }) : toolLine(s.tool);
  const meta = s.adopted ? 'started before widget · elapsed unknown'
    : [s.contextPct != null ? `context ${s.contextPct}%` : '', `started ${clock(s.startedAtMs)}`].filter(Boolean).join(' · ');
  // same-type subagents get an index so rows are distinguishable (the payload has no description)
  const dup = (type: string) => s.subagents.filter(a => a.type === type).length > 1;
  const seen: Record<string, number> = {};
  const subs = s.subagents.slice(0, 6).map(a => `${sprite(`mini-${miniKind(a.state)}`, 14, dpr)}<span class="t">${esc(a.type)}${dup(a.type) ? ` ${(seen[a.type] = (seen[a.type] ?? 0) + 1)}` : ''}</span><span class="s">${LABEL[a.state]}</span><span class="e">${mmss(now - a.startedAtMs)}</span>`).join('');
  const hint = need ? 'Click to answer in the terminal' : s.canFocus ? 'Click to open this terminal' : 'Click to look for this terminal (best effort)';
  return `<div class="hd"><b>${esc(s.project)}</b><span class="st${need ? ' need' : ''}">${LABEL[s.state]}${turn}</span></div>`
    + (tool ? `<div class="tool" title="${esc(tool)}">${esc(tool)}</div>` : '')
    + `<div class="meta">${meta}</div>`
    + (spend ? `<div class="meta" title="API-equivalent estimate, not your bill">${compact(spend.tokens)} tokens · $${spend.estCostUsd.toFixed(2)} est.</div>` : '')
    + (subs ? `<div class="sub">${subs}</div>` : '')
    + `<div class="hint">${hint}</div>`;
}
