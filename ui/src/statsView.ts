// Pure HTML for the stats popover.
import type { Stats } from './contract';

export const compact = (n: number) => n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${(n / 1e3).toFixed(1)}k` : String(n);
const hour12 = (h: number) => `${h % 12 || 12} ${h < 12 ? 'am' : 'pm'}`;
const BAR_MAX = 36;

export function statsHtml(s: Stats): string {
  const max = Math.max(1, ...s.hourly);
  const bars = s.hourly.map((v, h) => `<i class="${h === s.busiestHour ? 'pk' : ''}" style="height:${v ? Math.max(2, Math.round((v / max) * BAR_MAX)) : 2}px" title="${hour12(h)}: ${v}"></i>`).join('');
  const date = new Date(s.dayStartMs).toLocaleDateString([], { weekday: 'short', month: 'short', day: 'numeric' });
  return `<div class="hd"><b>Today</b><span class="st">${date}</span></div>`
    + `<div class="big"><div><b>${s.sessions}</b><span>sessions</span></div><div><b>${compact(s.tokens.total)}</b><span>tokens</span></div>`
    + `<div title="API-equivalent estimate, not your bill"><b>$${s.estCostUsd.toFixed(2)}</b><span>est. cost</span></div></div>`
    + `<div class="st">Messages by hour</div><div class="hrs">${bars}</div>`
    + `<div class="axis"><span>12a</span><span>6a</span><span>12p</span><span>6p</span></div>`
    + `<div class="ft"><span>${s.busiestHour == null ? '' : `Busiest hour ${hour12(s.busiestHour)}`}</span><span>${s.streakDays > 0 ? `${s.streakDays}-day streak` : ''}</span></div>`
    + (s.unpricedModels.length ? `<div class="hint">Cost excludes unpriced models: ${s.unpricedModels.join(', ')}</div>` : '');
}
