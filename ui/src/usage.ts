// Pure formatting for the usage meter (strip text and tooltip).
import type { UsageView, UsageWindow } from './contract';

export interface Meter {
  na: boolean; pct: number; level: '' | 'warn' | 'crit';
  reset: string;            // "1h 12m", ticks with `now`
  soon: string;             // forecast when the limit is under an hour away ("38m"), else ''
  line2: string;            // unavailable: second line
  tip: string;
}

/** Meter colour band shared by the strip and the weekly row. */
export const level = (pct: number): '' | 'warn' | 'crit' => (pct >= 90 ? 'crit' : pct >= 70 ? 'warn' : '');

export function fmtDuration(ms: number): string {
  const m = Math.max(0, Math.round(ms / 60000));
  return m >= 1440 ? `${Math.floor(m / 1440)}d ${Math.floor((m % 1440) / 60)}h` : m >= 60 ? `${Math.floor(m / 60)}h ${m % 60}m` : `${m}m`;
}
const clock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
const day = (ms: number) => `${new Date(ms).toLocaleDateString([], { weekday: 'short' })} ${clock(ms)}`;
const clock12 = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' }).toLowerCase();
const mins = (ms: number) => Math.max(1, Math.round(ms / 60000));

const WHY: Record<string, string> = {
  'no-token': 'No Claude sign-in found.', expired: 'Sign-in expired.', 'rate-limited': 'Rate limited.',
  network: "Couldn't reach Anthropic.", 'bad-response': 'Unexpected response from Anthropic.',
};

function limit(label: string, w: UsageWindow | null, when: (ms: number) => string) {
  return w ? `${label}: ${w.pct}% used${w.resetsAtMs ? `, resets ${when(w.resetsAtMs)}` : ''}` : '';
}

export function meter(u: UsageView, now: number): Meter {
  const w = u.fiveHour;
  if (u.status === 'unavailable' || !w) {
    const ago = u.fetchedAtMs ? `Last updated ${mins(now - u.fetchedAtMs)} min ago.` : '';
    return {
      na: true, pct: 0, level: '', reset: '', soon: '',
      line2: u.nextPollAtMs ? `retrying in ${mins(u.nextPollAtMs - now)} min` : u.fetchedAtMs ? `last updated ${mins(now - u.fetchedAtMs)} min ago` : '',
      tip: [WHY[u.reason ?? 'network'], ago].filter(Boolean).join(' '),
    };
  }
  const stale = u.status === 'stale' && u.fetchedAtMs ? `\nLast updated ${mins(now - u.fetchedAtMs)} min ago.` : '';
  const full = u.fiveHourFullAtMs != null && u.fiveHourFullAtMs > now ? u.fiveHourFullAtMs : null;
  const pace = full ? `\nAt this pace: limit at ${clock12(full)}` : '';
  return {
    na: false, pct: w.pct, level: level(w.pct),
    reset: w.resetsAtMs ? fmtDuration(w.resetsAtMs - now) : '',
    soon: full && full - now <= 3600_000 && (!w.resetsAtMs || full < w.resetsAtMs) ? fmtDuration(full - now) : '',
    line2: '',
    tip: [limit('5-hour limit', w, clock), limit('Weekly limit', u.sevenDay, day)].filter(Boolean).join('\n') + pace + stale,
  };
}
