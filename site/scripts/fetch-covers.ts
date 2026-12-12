/// <reference types="bun" />
// Downloads album covers once from the iTunes Search API into src/assets/covers.
// The site itself never calls a third-party API: run `bun run covers`, review, commit.
import { mkdir, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

const ALBUMS: [artist: string, album: string][] = [
  ['Daft Punk', 'Random Access Memories'],
  ['Rihanna', 'Anti'],
  ['Billie Eilish', 'Hit Me Hard and Soft'],
  ['Kendrick Lamar', 'GNX'],
  ['Angèle', 'Nonante-Cinq'],
  ['Harry Styles', "Harry's House"],
  ['Coldplay', 'Parachutes'],
  ['Christine and the Queens', 'Chaleur humaine'],
  ['The Weeknd', 'After Hours'],
  ['SZA', 'SOS'],
  ['Aya Nakamura', 'Nakamura'],
  ['Arctic Monkeys', 'AM'],
  ['Adele', '25'],
  ['Bon Iver', '22, A Million'],
  ['Massive Attack', 'Mezzanine'],
  ['Sabrina Carpenter', "Short n' Sweet"],
  ['Clara Luciani', 'Sainte-Victoire'],
  ['Fleetwood Mac', 'Rumours'],
  ['Beyoncé', 'Renaissance'],
  ['Justice', 'Cross'],
  ['Jain', 'Zanaka'],
  ['MGMT', 'Oracular Spectacular'],
  ['Gorillaz', 'Demon Days'],
  ['Phoenix', 'Wolfgang Amadeus Phoenix'],
  ['Taylor Swift', '1989'],
  ['Orelsan', 'Civilisation'],
  ['Nirvana', 'Nevermind'],
  ['Radiohead', 'In Rainbows'],
  ['Björk', 'Homogenic'],
  ['Juliette Armanet', 'Brûler le feu'],
  ['Kanye West', 'Graduation'],
  ['M83', "Hurry Up, We're Dreaming"],
  ['Doja Cat', 'Planet Her'],
  ['The Strokes', 'Is This It'],
  ['Zaho de Sagazan', 'La symphonie des éclairs'],
  ['Lana Del Rey', 'Born to Die'],
  ['Air', 'Moon Safari'],
  ['Olivia Rodrigo', 'GUTS'],
  ['Michael Jackson', 'Thriller'],
  ['Disclosure', 'Settle'],
];

const OUT = join(import.meta.dir, '..', 'src', 'assets', 'covers');
const slug = (s: string) =>
  s
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '');

/** The iTunes API allows roughly 20 requests a minute: pace requests and back off on 429. */
async function politeFetch(url: URL | string): Promise<Response> {
  for (let attempt = 0; ; attempt++) {
    await Bun.sleep(3200);
    const res = await fetch(url);
    if (res.status !== 429 || attempt === 3) return res;
    await Bun.sleep(20_000 * (attempt + 1));
  }
}

type Hit = { artistName: string; collectionName: string; artworkUrl100?: string };

await rm(OUT, { recursive: true, force: true });
await mkdir(OUT, { recursive: true });
const manifest: { file: string; artist: string; album: string }[] = [];

for (const [artist, album] of ALBUMS) {
  const url = new URL('https://itunes.apple.com/search');
  url.search = new URLSearchParams({ term: album, attribute: 'albumTerm', entity: 'album', limit: '50', country: 'FR' }).toString();
  const res = await politeFetch(url);
  if (!res.ok) {
    console.warn(`skip ${artist} – ${album}: HTTP ${res.status}`);
    continue;
  }
  const { results } = (await res.json()) as { results: Hit[] };
  // Prefer the exact album by the main artist, never a single or an EP.
  const byArtist = results.filter((r) => r.artworkUrl100 && slug(r.artistName).startsWith(slug(artist)));
  const albums = byArtist.filter((r) => !/ - (single|ep)$/i.test(r.collectionName));
  const hit =
    albums.find((r) => slug(r.collectionName) === slug(album)) ??
    albums.find((r) => slug(r.collectionName).startsWith(slug(album))) ??
    albums.find((r) => slug(r.collectionName).includes(slug(album)));
  if (!hit?.artworkUrl100) {
    console.warn(`skip ${artist} – ${album}: no match`);
    continue;
  }
  const art = hit.artworkUrl100.replace(/\/\d+x\d+bb\.(jpg|png)$/, '/600x600bb.jpg');
  const img = await politeFetch(art);
  const type = img.headers.get('content-type') ?? '';
  if (!img.ok || !type.startsWith('image/jpeg')) {
    console.warn(`skip ${artist} – ${album}: artwork ${img.status} ${type}`);
    continue;
  }
  const file = `${slug(artist)}--${slug(album)}.jpg`;
  await writeFile(join(OUT, file), new Uint8Array(await img.arrayBuffer()));
  manifest.push({ file, artist: hit.artistName, album: hit.collectionName });
  console.log(`ok  ${file}`);
}

await writeFile(join(import.meta.dir, '..', 'src', 'data', 'covers.json'), JSON.stringify(manifest, null, 2) + '\n');
console.log(`\n${manifest.length}/${ALBUMS.length} covers saved`);
