import sharp from 'sharp';
import { join } from 'node:path';

const PAPER: [number, number, number] = [0xf7, 0xf2, 0xff];

function luminance([r, g, b]: number[]) {
  const c = [r, g, b].map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
}

const contrast = (a: number[], b: number[]) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

function rgbToHsl([r, g, b]: number[]): [number, number, number] {
  [r, g, b] = [r / 255, g / 255, b / 255];
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  const h = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h / 6, s, l];
}

function hslToRgb(h: number, s: number, l: number): [number, number, number] {
  const f = (n: number) => {
    const k = (n + h * 12) % 12;
    const a = s * Math.min(l, 1 - l);
    return Math.round(255 * (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
  };
  return [f(0), f(8), f(4)];
}

const hex = (c: number[]) => '#' + c.map((v) => v.toString(16).padStart(2, '0')).join('');

/**
 * The colour a cover gives its panel, like the app tints the player from the artwork: the most present vivid hue,
 * darkened until body text (paper at 80%) keeps AA contrast on it. `file` is a name from covers.json.
 */
export async function coverTint(file: string): Promise<string> {
  // Builds run from the project root, where the covers live.
  const path = join(process.cwd(), 'src/assets/covers', file);
  const { data } = await sharp(path).resize(32, 32, { fit: 'cover' }).removeAlpha().raw().toBuffer({ resolveWithObject: true });
  // Hue buckets weighted by saturation, so a small red badge does not beat a blue sky, but grey never wins.
  const buckets = Array.from({ length: 18 }, () => ({ w: 0, s: 0 }));
  for (let i = 0; i < data.length; i += 3) {
    const [h, s, l] = rgbToHsl([data[i], data[i + 1], data[i + 2]]);
    const w = s * (1 - Math.abs(l - 0.5) * 2);
    const b = buckets[Math.floor(h * 18) % 18];
    b.w += w;
    b.s += s * w;
  }
  const best = buckets.reduce((a, b, i) => (b.w > buckets[a].w ? i : a), 0);
  const hue = (best + 0.5) / 18;
  const sat = buckets[best].w > 0.5 ? Math.min(0.85, 0.15 + buckets[best].s / buckets[best].w) : 0.35;
  // Body copy is paper at 80% opacity: 6:1 for full paper keeps it above AA.
  let l = 0.4;
  let rgb = hslToRgb(hue, sat, l);
  while (contrast(rgb, PAPER) < 6 && l > 0.08) {
    l -= 0.01;
    rgb = hslToRgb(hue, sat, l);
  }
  return hex(rgb);
}
