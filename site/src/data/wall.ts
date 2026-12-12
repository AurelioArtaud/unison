import type { ImageMetadata } from 'astro';
import covers from './covers.json';

const files = import.meta.glob<{ default: ImageMetadata }>('../assets/covers/*.jpg', { eager: true });

/** Tiles of the hero's 3D wall: mostly album covers, with a few Unison moments mixed in. */
export type WallTile =
  | { type: 'cover'; image: ImageMetadata; alt: string }
  | { type: 'lyric'; before: string; word: string; after: string }
  | { type: 'sync'; count: number; ms: number };

/** A cover by file-name prefix (e.g. "daft-punk--"), or the first one available. */
export function findCover(prefix: string) {
  const entry = covers.find((c) => c.file.startsWith(prefix) && files[`../assets/covers/${c.file}`]) ?? covers.find((c) => files[`../assets/covers/${c.file}`]);
  return entry ? { ...entry, image: files[`../assets/covers/${entry.file}`].default } : undefined;
}

export const coverTiles: WallTile[] = covers.flatMap((c) => {
  const mod = files[`../assets/covers/${c.file}`];
  return mod ? [{ type: 'cover' as const, image: mod.default, alt: `${c.album}, ${c.artist}` }] : [];
});

const moments: WallTile[] = [
  { type: 'lyric', before: 'on a mis la', word: 'même', after: 'chanson' },
  { type: 'sync', count: 3, ms: 8 },
  { type: 'lyric', before: 'and for', word: 'once', after: 'nobody is late' },
  { type: 'sync', count: 5, ms: 12 },
  { type: 'lyric', before: 'sur trois', word: 'téléphones', after: '' },
  { type: 'sync', count: 2, ms: 4 },
];

export const WALL_COLUMNS = 8;

export function wallColumns(): WallTile[][] {
  const all: WallTile[] = [];
  // One Unison moment roughly every five covers.
  coverTiles.forEach((tile, i) => {
    all.push(tile);
    if (i % 5 === 2) all.push(moments[Math.floor(i / 5) % moments.length]);
  });
  const cols: WallTile[][] = Array.from({ length: WALL_COLUMNS }, () => []);
  // Offset each column's start so neighbours never line up.
  all.forEach((tile, i) => cols[(i + Math.floor(i / WALL_COLUMNS)) % WALL_COLUMNS].push(tile));
  return cols;
}
