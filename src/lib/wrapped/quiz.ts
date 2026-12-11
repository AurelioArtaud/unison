/** Quiz bâti sur la carte d'un Wrapped : celui d'un ami, ou le sien pour s'entraîner. */
import { DAYS, DAY_PARTS, PERSONAS, dayPart, parsePeriod, periodLabel, type Persona } from "./stats";
import type { Card } from "./share";

export interface Question { text: string; options: string[]; answer: number; detail: string }

const MAX_QUESTIONS = 8;

function shuffle<T>(v: T[], random: () => number): T[] {
  const a = [...v];
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

/** La bonne réponse et trois leurres au plus, distincts d'elle, dans un ordre mélangé. */
function question(text: string, right: string, wrong: string[], detail: string, random: () => number): Question {
  const decoys = shuffle([...new Set(wrong.filter((w) => w !== right))], random).slice(0, 3);
  const options = shuffle([...decoys, right], random);
  return { text, options, answer: options.indexOf(right), detail };
}

/** Arrondit à un nombre qui se lit bien. */
function approx(n: number): number {
  const step = n < 100 ? 10 : n < 1000 ? 50 : 500;
  return Math.max(10, Math.floor((n + step / 2) / step) * step);
}

const minutesLabel = (m: number) => `${m.toLocaleString("fr-FR")} minutes`;
const capital = (s: string) => s[0].toUpperCase() + s.slice(1);

export function build(card: Card, random: () => number = Math.random): Question[] {
  const p = parsePeriod(card.period);
  const period = p ? `en ${periodLabel(p)}` : "";
  const who = card.name;
  const ofWho = who === "Un ami" ? "d'un ami" : /^[aeiouyéèêàâîôûh]/i.test(who) ? `d'${who}` : `de ${who}`;
  const out: Question[] = [];
  const ask = (text: string, right: string, wrong: string[], detail: string) => out.push(question(text, right, wrong, detail, random));

  if (card.artists.length >= 3) {
    ask(`Quel est l'artiste le plus écouté ${ofWho} ${period} ?`, card.artists[0], card.artists.slice(1), `C'était ${card.artists[0]}.`);
  }
  const tracks = card.tracks.map((t, i) => (card.trackArtists[i] ? `${t} · ${card.trackArtists[i]}` : t));
  if (tracks.length >= 3) {
    ask(`Quel est le titre numéro un ${ofWho} ${period} ?`, tracks[0], tracks.slice(1), `Le titre numéro un : ${tracks[0]}.`);
  }
  if (card.minutes >= 10) {
    ask(`Environ combien de minutes de musique ${who} a écoutées ${period} ?`, minutesLabel(approx(card.minutes)),
      [0.5, 0.7, 1.6, 2.4].map((k) => minutesLabel(approx(Math.floor(card.minutes * k)))), `Exactement ${minutesLabel(card.minutes)}.`);
  }
  ask(`À quel moment de la journée ${who} écoute le plus de musique ?`, dayPart(card.peakHour), DAY_PARTS, `Le pic d'écoute se situe vers ${card.peakHour} h.`);
  const day = DAYS[card.peakDay - 1];
  ask(`Quel jour de la semaine ${who} écoute le plus de musique ?`, capital(day), DAYS.map(capital), `C'est le ${day}.`);
  if (card.artistCount >= 3) {
    const n = card.artistCount;
    ask(`Combien d'artistes différents ${who} a écoutés ${period} ?`, `${n}`, [0.4, 0.6, 1.5, 2.2].map((k) => `${Math.max(1, Math.floor(n * k))}`), `Il y en a eu ${n}.`);
  }
  if (card.streak >= 3) {
    const n = card.streak;
    ask(`Quelle est la plus longue série de jours d'affilée avec de la musique chez ${who} ?`, `${n} jours`,
      [Math.floor(n / 2), n + 3, n * 2, n - 2].map((k) => `${Math.max(1, k)} jours`), `Une série de ${n} jours.`);
  }
  const persona = PERSONAS[card.persona];
  ask(`Quel type d'auditeur est ${who} ?`, persona.title, (Object.keys(PERSONAS) as Persona[]).map((k) => PERSONAS[k].title), persona.tagline);
  return out.slice(0, MAX_QUESTIONS);
}

export function verdict(score: number, total: number): string {
  const r = total ? score / total : 0;
  if (r >= 1) return "Parfait. Tu connais ses goûts par cœur.";
  if (r >= 0.75) return "Bravo, tu es un vrai pote.";
  if (r >= 0.5) return "Pas mal du tout. Il te reste des choses à découvrir.";
  if (r >= 0.25) return "Hmm. Vous devriez écouter de la musique ensemble.";
  return "Aucune idée de ses goûts. Il est temps de lancer une session Unison !";
}
