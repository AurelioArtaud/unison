/** Calculs du Wrapped, portés de l'app Android. Les dates sont celles du fuseau de l'ordinateur. */

export interface PlayEvent { trackId: string; title: string; artist: string; album: string; cover: string; durationMs: number; playedAt: number }

/** Un mois (`month` de 1 à 12) ou une année entière (`month` null). */
export interface Period { year: number; month: number | null }

export const MONTHS = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
export const DAYS = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];

export const PERSONAS = {
  Repeater: { title: "Le Disque rayé", tagline: "Quand un titre te plaît, tu ne le lâches plus." },
  Loyal: { title: "Le Fidèle", tagline: "Un artiste, une religion. Le reste n'est que décor." },
  NightOwl: { title: "L'Oiseau de nuit", tagline: "La musique, c'est mieux quand la ville dort." },
  EarlyBird: { title: "Le Lève-tôt", tagline: "Le matin appartient à ceux qui ont déjà leur playlist." },
  Explorer: { title: "L'Explorateur", tagline: "Tu ne t'arrêtes jamais : toujours un nouvel artiste à découvrir." },
  Marathon: { title: "Le Marathonien", tagline: "Pas un jour sans musique. Les écouteurs sont ta seconde peau." },
  Balanced: { title: "L'Équilibriste", tagline: "Un peu de tout, au bon moment. Un goût sûr." },
} as const;
export type Persona = keyof typeof PERSONAS;

/** Il faut un minimum d'écoutes pour qu'un Wrapped ait de quoi raconter. */
export const MIN_PLAYS = 5;
const DEFAULT_TRACK_MS = 3 * 60_000;

/** « 2026-11 » ou « 2026 ». */
export const periodKey = (p: Period) => (p.month === null ? `${p.year}` : `${p.year}-${String(p.month).padStart(2, "0")}`);
export const periodLabel = (p: Period) => (p.month === null ? `${p.year}` : `${MONTHS[p.month - 1]} ${p.year}`);

export function parsePeriod(key: string): Period | null {
  const m = /^(\d{4})(?:-(\d{1,2}))?$/.exec(key);
  if (!m) return null;
  const year = Number(m[1]);
  const month = m[2] === undefined ? null : Number(m[2]);
  if (year < 2000 || year > 2200 || (month !== null && (month < 1 || month > 12))) return null;
  return { year, month };
}

export const periodStart = (p: Period) => new Date(p.year, (p.month ?? 1) - 1, 1).getTime();
/** Premier instant qui suit la période. */
export const periodEnd = (p: Period) => (p.month === null ? new Date(p.year + 1, 0, 1) : new Date(p.year, p.month, 1)).getTime();
const periodDays = (p: Period) => Math.round((periodEnd(p) - periodStart(p)) / 86_400_000);

/** Périodes depuis la première écoute, les plus récentes d'abord ; l'année passe avant son dernier mois. */
export function allPeriods(firstPlay: number | undefined, now: number): Period[] {
  if (firstPlay === undefined || firstPlay > now) return [];
  const from = new Date(firstPlay);
  const to = new Date(now);
  const out: Period[] = [];
  let y = to.getFullYear();
  let m = to.getMonth() + 1;
  while (y > from.getFullYear() || (y === from.getFullYear() && m >= from.getMonth() + 1)) {
    if (!out.some((p) => p.year === y && p.month === null)) out.push({ year: y, month: null });
    out.push({ year: y, month: m });
    if (--m === 0) { m = 12; y--; }
  }
  return out;
}

export interface RankedArtist { name: string; plays: number; minutes: number; cover: string }
export interface RankedTrack { title: string; artist: string; cover: string; plays: number }

export interface Wrapped {
  period: Period;
  plays: number;
  minutes: number;
  distinctTracks: number;
  distinctArtists: number;
  newArtists: number;
  topArtists: RankedArtist[];
  topTracks: RankedTrack[];
  hours: number[];
  peakHour: number;
  /** Du lundi (0) au dimanche (6). */
  weekdays: number[];
  peakWeekday: number;
  activeDays: number;
  longestStreak: number;
  /** Pour une année seulement, sinon vide. */
  monthlyMinutes: number[];
  persona: Persona;
}

const artistKey = (name: string) => name.trim().toLowerCase();
const argmax = (v: number[]) => v.indexOf(Math.max(...v));
const sum = (v: number[]) => v.reduce((a, b) => a + b, 0);

function group<K>(indices: number[], key: (i: number) => K): Map<K, number[]> {
  const out = new Map<K, number[]>();
  for (const i of indices) {
    const k = key(i);
    const list = out.get(k);
    if (list) list.push(i);
    else out.set(k, [i]);
  }
  return out;
}

/** Plus longue suite de jours consécutifs avec au moins une écoute. */
function longestStreak(days: Date[]): number {
  // Numéro du jour calendaire, insensible aux changements d'heure.
  const numbers = [...new Set(days.map((d) => Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / 86_400_000))].sort((a, b) => a - b);
  let best = 0;
  let run = 0;
  numbers.forEach((n, i) => {
    run = i > 0 && numbers[i - 1] === n - 1 ? run + 1 : 1;
    best = Math.max(best, run);
  });
  return best;
}

/** Statistiques d'une période, ou null s'il n'y a pas assez d'écoutes. `events` : tout le journal. */
export function compute(period: Period, events: PlayEvent[]): Wrapped | null {
  const start = periodStart(period);
  const end = periodEnd(period);
  const sorted = events.filter((e) => e.playedAt >= start && e.playedAt < end).sort((a, b) => a.playedAt - b.playedAt);
  if (sorted.length < MIN_PLAYS) return null;

  // Un titre sauté au bout de trente secondes ne compte pas pour trois minutes.
  const listened = sorted.map((e, i) => {
    const own = e.durationMs > 0 ? e.durationMs : DEFAULT_TRACK_MS;
    const gap = i + 1 < sorted.length ? sorted[i + 1].playedAt - e.playedAt : Infinity;
    return Math.max(0, Math.min(own, gap));
  });
  const minutesOf = (idx: number[]) => Math.floor(sum(idx.map((i) => listened[i])) / 60_000);
  const all = sorted.map((_, i) => i);

  const byArtist = group(all.filter((i) => artistKey(sorted[i].artist)), (i) => artistKey(sorted[i].artist));
  const byTrack = group(all, (i) => sorted[i].trackId);

  const topArtists = [...byArtist.values()]
    .map((idx) => {
      // Pochette et nom : ceux du titre le plus écouté de l'artiste.
      const best = [...group(idx, (i) => sorted[i].trackId).values()].sort((a, b) => b.length - a.length)[0][0];
      return { name: sorted[best].artist.trim(), plays: idx.length, minutes: minutesOf(idx), cover: sorted[best].cover };
    })
    .sort((a, b) => b.plays - a.plays || b.minutes - a.minutes || a.name.localeCompare(b.name))
    .slice(0, 5);
  const topTracks = [...byTrack.values()]
    .map((idx) => {
      const e = sorted[idx[idx.length - 1]];
      return { title: e.title, artist: e.artist, cover: e.cover, plays: idx.length };
    })
    .sort((a, b) => b.plays - a.plays || a.title.localeCompare(b.title))
    .slice(0, 5);

  const dates = sorted.map((e) => new Date(e.playedAt));
  const hours = new Array<number>(24).fill(0);
  const weekdays = new Array<number>(7).fill(0);
  const monthly = new Array<number>(12).fill(0);
  dates.forEach((d, i) => {
    hours[d.getHours()]++;
    weekdays[(d.getDay() + 6) % 7]++;
    monthly[d.getMonth()] += listened[i];
  });
  const known = new Set(events.filter((e) => e.playedAt < start).map((e) => artistKey(e.artist)));
  const streak = longestStreak(dates);

  return {
    period,
    plays: sorted.length,
    minutes: minutesOf(all),
    distinctTracks: byTrack.size,
    distinctArtists: byArtist.size,
    newArtists: [...byArtist.keys()].filter((a) => !known.has(a)).length,
    topArtists,
    topTracks,
    hours,
    peakHour: argmax(hours),
    weekdays,
    peakWeekday: argmax(weekdays),
    activeDays: new Set(dates.map((d) => d.toDateString())).size,
    longestStreak: streak,
    monthlyMinutes: period.month === null ? monthly.map((m) => Math.floor(m / 60_000)) : [],
    persona: persona(period, sorted.length, topArtists, topTracks, byArtist.size, hours, streak),
  };
}

function persona(period: Period, plays: number, artists: RankedArtist[], tracks: RankedTrack[], distinct: number, hours: number[], streak: number): Persona {
  const night = hours[23] + sum(hours.slice(0, 5));
  const morning = sum(hours.slice(5, 9));
  if ((tracks[0]?.plays ?? 0) >= Math.max(8, Math.floor(plays / 10))) return "Repeater";
  if ((artists[0]?.plays ?? 0) * 100 >= plays * 35 && distinct > 1) return "Loyal";
  if (night * 100 >= plays * 40) return "NightOwl";
  if (morning * 100 >= plays * 35) return "EarlyBird";
  if (distinct >= 15 && distinct * 100 >= plays * 60) return "Explorer";
  if (streak * 100 >= periodDays(period) * 35) return "Marathon";
  return "Balanced";
}

export const DAY_PARTS = ["Le matin", "L'après-midi", "En soirée", "La nuit"];
export const dayPart = (hour: number) => DAY_PARTS[hour >= 5 && hour <= 11 ? 0 : hour >= 12 && hour <= 17 ? 1 : hour >= 18 && hour <= 22 ? 2 : 3];

const count = (n: number, word: string) => `${n} ${word}${n > 1 ? "s" : ""}`;

/** Une équivalence parlante pour un temps d'écoute. */
export function funFact(minutes: number): string {
  const albums = count(Math.max(1, Math.floor(minutes / 40)), "album");
  if (minutes < 60) return `De quoi écouter ${albums} à peu près.`;
  if (minutes < 1440) return `Soit ${Math.floor(minutes / 60)} h de musique, ou environ ${albums}.`;
  const d = Math.floor(minutes / 1440);
  return `Soit ${count(d, "jour")} entier${d > 1 ? "s" : ""} de musique sans dormir.`;
}
