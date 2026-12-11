// Pure HTML for the stats popover: today's numbers, then this week.
import type { Stats, UsageView } from './contract';
import { level } from './usage';

export const compact = (n: number) => n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${(n / 1e3).toFixed(1)}k` : String(n);
const BAR_MAX = 36;

/** Local date of bar `i` of 7 (oldest first, today last). */
const dayOf = (s: Stats, i: number) => { const d = new Date(s.dayStartMs); d.setDate(d.getDate() - (6 - i)); return d; };
const weekday = (d: Date, style: 'short' | 'narrow') => d.toLocaleDateString([], { weekday: style });
export const resetLabel = (ms: number) => {
  const d = new Date(ms), h = d.getHours(), m = d.getMinutes();
  return `${weekday(d, 'short')} ${h % 12 || 12}${m ? ':' + String(m).padStart(2, '0') : ''} ${h < 12 ? 'am' : 'pm'}`; // fixed format, locale-independent
};

function weekLimit(u?: UsageView): string {
  const w = u?.sevenDay;
  if (!w) return '';
  const lv = level(w.pct);
  return `<div class="wk"><div class="wkr"><span class="v ${lv}">${w.pct}%</span><span class="st">of weekly limit${w.resetsAtMs ? ` · resets ${resetLabel(w.resetsAtMs)}` : ''}</span></div>`
    + `<div class="bar ${lv}"><b style="width:${w.pct}%"></b></div></div>`;
}

export function statsHtml(s: Stats, usage?: UsageView): string {
  const max = Math.max(1, ...s.daily);
  const bars = s.daily.map((v, i) => {
    const d = dayOf(s, i);
    return `<div class="dy"><i class="${i === s.daily.length - 1 ? 'pk' : ''}" style="height:${v ? Math.max(2, Math.round((v / max) * BAR_MAX)) : 2}px" title="${weekday(d, 'short')}: ${compact(v)} tokens"></i><span>${weekday(d, 'narrow')}</span></div>`;
  }).join('');
  const date = new Date(s.dayStartMs).toLocaleDateString([], { weekday: 'short', month: 'short', day: 'numeric' });
  return `<div class="hd"><b>Today</b><span class="st">${date}${s.streakDays > 0 ? ` · ${s.streakDays}-day streak` : ''}</span></div>`
    + `<div class="big"><div><b>${s.sessions}</b><span>sessions</span></div><div><b>${compact(s.tokens.total)}</b><span>tokens</span></div>`
    + `<div title="API-equivalent estimate, not your bill"><b>$${s.estCostUsd.toFixed(2)}</b><span>est. cost</span></div></div>`
    + `<div class="sep"></div><div class="st">This week</div>`
    + weekLimit(usage)
    + `<div class="days">${bars}</div>`
    + `<div class="ft" title="API-equivalent estimate, not your bill"><span>${compact(s.weekTokens)} tokens</span><span>$${s.weekEstCostUsd.toFixed(2)} est.</span></div>`
    + (s.unpricedModels.length ? `<div class="hint">Cost excludes unpriced models: ${s.unpricedModels.join(', ')}</div>` : '');
}
