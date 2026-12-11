/** Règles du blind test, portées de l'app Android. */
import type { Track } from "./types";

export const MIN_TRACKS = 4;
const CHOICES = 4;
export const REVEAL_MS = 7_000;
const MIN_OFFSET_MS = 10_000;

export interface Round {
  track: Track;
  choices: string[];
  correct: number;
  /** Où l'extrait commence dans le titre. */
  offsetMs: number;
}

/** Résultat d'une manche. `elapsedMs` : temps de réponse. */
export interface Result { ok: boolean; elapsedMs: number; points: number }

const key = (t: Track) => `${t.title.trim().toLowerCase()}\u0000${t.artist.trim().toLowerCase()}`;
export const label = (t: Track) => (t.artist.trim() ? `${t.title} — ${t.artist}` : t.title);

/** Titres jouables, sans doublon. */
export const pool = (tracks: Track[]) => [...new Map(tracks.filter((t) => t.title.trim()).map((t) => [key(t), t])).values()];

function shuffle<T>(v: T[], random: () => number): T[] {
  const a = [...v];
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

/** Manches tirées au hasard, ou aucune s'il y a trop peu de titres. */
export function rounds(tracks: Track[], count: number, clipMs: number, random: () => number = Math.random): Round[] {
  const all = pool(tracks);
  if (all.length < MIN_TRACKS) return [];
  return shuffle(all, random).slice(0, Math.max(1, count)).map((track) => {
    // Des propositions d'autres artistes d'abord : elles se confondent moins avec la bonne.
    const rest = shuffle(all.filter((t) => key(t) !== key(track)), random);
    const same = (t: Track) => t.artist.toLowerCase() === track.artist.toLowerCase();
    const choices = [...rest.filter((t) => !same(t)), ...rest.filter(same)].slice(0, CHOICES - 1).map(label);
    const correct = Math.floor(random() * (choices.length + 1));
    choices.splice(correct, 0, label(track));
    // Pas l'intro, mais assez de marge pour toute la manche.
    const room = track.durationMs - (clipMs + REVEAL_MS + 2_000);
    const offsetMs = room <= MIN_OFFSET_MS ? 0 : MIN_OFFSET_MS + Math.floor(random() * (room - MIN_OFFSET_MS));
    return { track, choices, correct, offsetMs };
  });
}

/** 1 000 points pour une réponse immédiate, 100 à la dernière seconde. */
export function points(elapsedMs: number, clipMs: number): number {
  const remaining = 1 - Math.min(Math.max(elapsedMs, 0), clipMs) / clipMs;
  return 100 + Math.round(900 * remaining);
}

export function summary(results: Result[]) {
  const good = results.filter((r) => r.ok);
  let run = 0;
  let bestStreak = 0;
  for (const r of results) {
    run = r.ok ? run + 1 : 0;
    bestStreak = Math.max(bestStreak, run);
  }
  return {
    points: results.reduce((a, r) => a + r.points, 0),
    correct: good.length,
    total: results.length,
    bestStreak,
    averageMs: good.length ? good.reduce((a, r) => a + r.elapsedMs, 0) / good.length : null,
  };
}
