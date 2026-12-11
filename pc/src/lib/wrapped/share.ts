/**
 * Le lien d'un quiz Wrapped, au même format que sur Android : `unison://wrapped?d=…`, un résumé JSON compressé
 * (deflate brut) puis encodé en base64 URL. Rien ne passe par un serveur.
 */
import { PERSONAS, parsePeriod, periodKey, periodLabel, type Persona, type Wrapped } from "./stats";

export interface Card {
  name: string; period: string; minutes: number; plays: number; artistCount: number;
  artists: string[]; tracks: string[]; trackArtists: string[];
  peakHour: number;
  /** De 1 (lundi) à 7 (dimanche). */
  peakDay: number;
  streak: number;
  persona: Persona;
}

const VERSION = 1;
const MAX_NAME = 24;
const MAX_TEXT = 80;
const MAX_LINK_DATA = 6 * 1024;
const MAX_INFLATED = 8 * 1024;

export function cardOf(w: Wrapped, name: string): Card {
  const cut = (s: string) => s.slice(0, MAX_TEXT);
  return {
    name: name.trim().slice(0, MAX_NAME) || "Un ami",
    period: periodKey(w.period),
    minutes: w.minutes,
    plays: w.plays,
    artistCount: w.distinctArtists,
    artists: w.topArtists.map((a) => cut(a.name)),
    tracks: w.topTracks.map((t) => cut(t.title)),
    trackArtists: w.topTracks.map((t) => cut(t.artist)),
    peakHour: w.peakHour,
    peakDay: w.peakWeekday + 1,
    streak: w.longestStreak,
    persona: w.persona,
  };
}

async function pipe(data: Uint8Array<ArrayBuffer>, through: CompressionStream | DecompressionStream, max: number): Promise<Uint8Array> {
  const reader = new Blob([data]).stream().pipeThrough(through).getReader();
  const chunks: Uint8Array[] = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.length;
    // Un lien qui gonfle sans fin n'a rien d'une carte.
    if (size > max) {
      await reader.cancel();
      throw new Error("trop gros");
    }
    chunks.push(value);
  }
  const out = new Uint8Array(size);
  let at = 0;
  for (const c of chunks) { out.set(c, at); at += c.length; }
  return out;
}

export async function link(c: Card): Promise<string> {
  const json = JSON.stringify({ v: VERSION, n: c.name, p: c.period, m: c.minutes, c: c.plays, r: c.artistCount, a: c.artists, t: c.tracks, u: c.trackArtists, h: c.peakHour, d: c.peakDay, s: c.streak, e: c.persona });
  const packed = await pipe(new TextEncoder().encode(json), new CompressionStream("deflate-raw"), MAX_INFLATED);
  const b64 = btoa(String.fromCharCode(...packed)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  return `unison://wrapped?d=${b64}`;
}

export const message = async (c: Card) => {
  const p = parsePeriod(c.period);
  return `Mon Wrapped Unison de ${p ? periodLabel(p) : c.period} : sauras-tu deviner ce que j'ai écouté ? Ouvre ce lien dans Unison pour passer mon quiz.\n${await link(c)}`;
};

/** Les données d'un lien trouvé dans un texte collé, ou null. */
export const extract = (text: string) => /unison:\/\/wrapped\?d=([A-Za-z0-9_-]+)/.exec(text)?.[1] ?? null;

/** Lit les données d'un lien ; null si elles sont abîmées, trop grosses ou d'une version inconnue. Tout est borné. */
export async function decode(data: string): Promise<Card | null> {
  if (!data || data.length > MAX_LINK_DATA) return null;
  try {
    const bytes = Uint8Array.from(atob(data.replace(/-/g, "+").replace(/_/g, "/")), (ch) => ch.charCodeAt(0));
    const o = JSON.parse(new TextDecoder().decode(await pipe(bytes, new DecompressionStream("deflate-raw"), MAX_INFLATED)));
    // Android n'écrit pas les valeurs par défaut : « v » absent vaut 1.
    if ((o.v ?? VERSION) !== VERSION || typeof o.p !== "string" || !parsePeriod(o.p)) return null;
    const int = (v: unknown, min: number, max: number) => Math.min(max, Math.max(min, Math.trunc(Number(v)) || 0));
    const list = (v: unknown) => (Array.isArray(v) ? v.slice(0, 5).map((s) => String(s).slice(0, MAX_TEXT)) : []);
    const tracks = list(o.t);
    const trackArtists = list(o.u);
    return {
      name: String(o.n ?? "").trim().slice(0, MAX_NAME) || "Un ami",
      period: o.p,
      minutes: int(o.m, 0, 10_000_000),
      plays: int(o.c, 0, 10_000_000),
      artistCount: int(o.r, 0, 10_000_000),
      artists: list(o.a),
      tracks,
      trackArtists: tracks.map((_, i) => trackArtists[i] ?? ""),
      peakHour: int(o.h, 0, 23),
      peakDay: int(o.d, 1, 7),
      streak: int(o.s, 0, 366),
      persona: Object.hasOwn(PERSONAS, o.e) ? o.e : "Balanced",
    };
  } catch {
    return null;
  }
}
