import type { Track, YtItem } from "./types";

export function itemHref(i: YtItem): string | undefined {
  if (i.type === "album" || i.type === "playlist") return `/collection/${encodeURIComponent(i.browseId)}`;
  if (i.type === "artist") return `/artist/${encodeURIComponent(i.browseId)}`;
  return undefined;
}

export function toTrack(i: YtItem & { type: "song" }): Track {
  const { type: _t, ...t } = i;
  return t;
}

export function songs(items: YtItem[]): Track[] {
  return items.filter((i): i is YtItem & { type: "song" } => i.type === "song").map(toTrack);
}

export function greeting(): string {
  const h = new Date().getHours();
  return h < 6 ? "Bonne nuit" : h < 12 ? "Bonjour" : h < 18 ? "Bon après-midi" : "Bonsoir";
}
