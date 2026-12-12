/// <reference types="bun" />
// Builds the favicon, touch icon and social preview from the logo and the covers.
// Run with `bun scripts/make-images.ts` after changing the logo or the covers.
import sharp from 'sharp';
import { readdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

const root = join(import.meta.dir, '..');
const icon = await readFile(join(root, 'public/images/icon.svg'));

await sharp(icon, { density: 400 }).resize(180, 180).png().toFile(join(root, 'public/images/apple-touch-icon.png'));
// A PNG inside .ico is valid for every current browser.
const png32 = await sharp(icon, { density: 300 }).resize(32, 32).png().toBuffer();
const header = Buffer.alloc(22);
header.writeUInt16LE(0, 0);
header.writeUInt16LE(1, 2);
header.writeUInt16LE(1, 4);
header.writeUInt8(32, 6);
header.writeUInt8(32, 7);
header.writeUInt16LE(1, 10);
header.writeUInt16LE(32, 12);
header.writeUInt32LE(png32.length, 14);
header.writeUInt32LE(22, 18);
await writeFile(join(root, 'public/favicon.ico'), Buffer.concat([header, png32]));

// Social preview: a strip of covers under a dark veil, with the logo and the promise.
const coversDir = join(root, 'src/assets/covers');
const files = (await readdir(coversDir)).filter((f) => f.endsWith('.jpg')).slice(0, 14);
const size = 180;
const tiles = await Promise.all(
  files.map(async (f, i) => ({
    input: await sharp(join(coversDir, f)).resize(size, size).toBuffer(),
    left: (i % 7) * (size + 12) - 40,
    top: Math.floor(i / 7) * (size + 12) + 250 + (i % 2) * 30,
  }))
);
const text = Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="630">
  <defs><linearGradient id="v" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#140b2a"/><stop offset=".45" stop-color="#140b2a" stop-opacity=".92"/><stop offset="1" stop-color="#140b2a" stop-opacity=".35"/></linearGradient></defs>
  <rect width="1200" height="630" fill="url(#v)"/>
  <text x="72" y="150" font-family="Bricolage Grotesque, sans-serif" font-weight="800" font-size="104" fill="#f7f2ff">Unison</text>
  <text x="76" y="215" font-family="Bricolage Grotesque, sans-serif" font-weight="500" font-size="34" fill="#f7f2ffcc">La même musique, à la même seconde, sur tous les téléphones.</text>
</svg>`);
const logo = await sharp(icon, { density: 400 }).resize(120, 120).png().toBuffer();
await sharp({ create: { width: 1200, height: 630, channels: 3, background: '#140b2a' } })
  .composite([...tiles, { input: text, left: 0, top: 0 }, { input: logo, left: 1200 - 72 - 120, top: 60 }])
  .jpeg({ quality: 84 })
  .toFile(join(root, 'public/images/og.jpg'));
console.log('images written');
