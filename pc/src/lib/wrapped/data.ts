import { invoke } from "@tauri-apps/api/core";
import { MIN_PLAYS, allPeriods, periodEnd, periodKey, periodStart, type Period, type PlayEvent } from "./stats";

export const events = () => invoke<PlayEvent[]>("wrapped_events");

export interface Available { period: Period; plays: number; over: boolean }

/** Périodes qui ont assez d'écoutes pour un Wrapped. `over` : terminée, sinon ce n'est qu'un aperçu. */
export function available(log: PlayEvent[], now = Date.now()): Available[] {
  return allPeriods(log[0]?.playedAt, now)
    .map((period) => {
      const from = periodStart(period);
      const to = periodEnd(period);
      return { period, plays: log.filter((e) => e.playedAt >= from && e.playedAt < to).length, over: now >= to };
    })
    .filter((a) => a.plays >= MIN_PLAYS);
}

const SEEN = "wrapped-seen";
const seen = (): string[] => JSON.parse(localStorage.getItem(SEEN) ?? "[]");

export const markSeen = (p: Period) => localStorage.setItem(SEEN, JSON.stringify([...new Set([...seen(), periodKey(p)])]));

/** Le Wrapped terminé le plus récent, s'il n'a pas encore été ouvert : le mois passé, ou l'année passée en janvier. */
export function fresh(log: PlayEvent[], now = Date.now()): Period | null {
  const d = new Date(now);
  const done = available(log, now).filter((a) => a.over);
  const year = d.getMonth() === 0 ? done.find((a) => a.period.month === null && a.period.year === d.getFullYear() - 1) : undefined;
  const last = new Date(d.getFullYear(), d.getMonth() - 1, 1);
  const month = done.find((a) => a.period.year === last.getFullYear() && a.period.month === last.getMonth() + 1);
  return [year, month].find((a) => a && !seen().includes(periodKey(a.period)))?.period ?? null;
}
