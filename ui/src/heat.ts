// Plan-usage heat (red body, sweat, panting) and context backpack stages. Pure.
import type { UsageView } from './contract';

/** 0 = normal; 1 = from the warn setting; 2 = from 90 (also sweats); 3 = from 97 (also pants). */
export function heatStep(u: UsageView, warnPct: number): 0 | 1 | 2 | 3 {
  const heat = Math.max(u.fiveHour?.pct ?? 0, u.sevenDay?.pct ?? 0);
  if (heat >= 97) return 3;
  if (heat >= Math.max(90, warnPct)) return 2;
  return heat >= warnPct ? 1 : 0;
}

/** Backpack stage from context fill: 0 none, 1 = 40-69, 2 = 70-89, 3 = 90+. */
export const ctxStage = (pct: number | null): 0 | 1 | 2 | 3 =>
  pct == null || pct < 40 ? 0 : pct < 70 ? 1 : pct < 90 ? 2 : 3;
