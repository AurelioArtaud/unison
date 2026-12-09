export function duration(ms: number): string {
  if (!ms || ms < 0) return "0:00";
  const s = Math.floor(ms / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

export function longDuration(ms: number): string {
  const m = Math.round(ms / 60000);
  if (m < 60) return `${m} min`;
  return `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, "0")}`;
}

export function plural(n: number, one: string, many: string): string {
  return `${n} ${n > 1 ? many : one}`;
}

export function hexToRgb(hex: string): [number, number, number] {
  const h = hex.replace("#", "");
  return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16)];
}

export function colorInt(hex: string): number {
  const [r, g, b] = hexToRgb(hex);
  return ((0xff << 24) | (r << 16) | (g << 8) | b) | 0;
}

export function intColor(n: number): string {
  const v = n >>> 0;
  return "#" + (v & 0xffffff).toString(16).padStart(6, "0");
}

export function ytLink(id: string): string {
  return `https://music.youtube.com/watch?v=${id}`;
}
