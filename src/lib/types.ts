export interface Track {
  id: string;
  title: string;
  artist: string;
  album: string;
  cover: string;
  durationMs: number;
  explicit: boolean;
}

export interface QueueItem {
  uid: string;
  track: Track;
  addedBy: string;
}

export interface Member {
  id: string;
  name: string;
  color: number;
  isHost: boolean;
}

export interface PlayAnchor {
  item: QueueItem | null;
  positionMs: number;
  hostTimeMs: number;
  playing: boolean;
}

export type RepeatMode = "OFF" | "ALL" | "ONE";

export interface Snapshot {
  sessionId: string;
  hostName: string;
  transport: "LOCAL" | "LAN" | "NEARBY";
  members: Member[];
  queue: QueueItem[];
  history: QueueItem[];
  anchor: PlayAnchor;
  repeat: RepeatMode;
  autoplay: boolean;
  shuffle: boolean;
  queueOrder: string[];
  version: number;
}

export type YtItem =
  | ({ type: "song" } & Track)
  | { type: "album" | "artist" | "playlist"; browseId: string; title: string; subtitle: string; thumbnail: string };

export interface BrowseRef {
  browseId: string;
  params: string | null;
  pageType: string;
}

export interface Section {
  title: string;
  items: YtItem[];
  more: BrowseRef | null;
}

export interface CollectionPage {
  title: string;
  subtitle: string;
  info: string;
  thumbnail: string;
  artist: string;
  artistId: string | null;
  isAlbum: boolean;
  tracks: Track[];
  related: Section[];
}

export interface ArtistPage {
  name: string;
  thumbnail: string;
  listeners: string;
  description: string;
  sections: Section[];
}

export interface LyricWord {
  startMs: number;
  endMs: number;
  text: string;
}
export interface LyricLine {
  timeMs: number;
  text: string;
  words: LyricWord[] | null;
}
export interface Lyrics {
  lines: LyricLine[];
  synced: boolean;
  source: string;
  wordSynced: boolean;
}

export interface PlayContext {
  key: string;
  kind: string;
  title: string;
  subtitle: string;
  thumbnail: string;
}

export interface PlaylistSummary {
  pid: number;
  name: string;
  count: number;
  cover: string | null;
}
export interface PlaylistTrack {
  rowId: number;
  track: Track;
}
export interface Saved {
  browseId: string;
  title: string;
  subtitle: string;
  thumbnail: string;
  isAlbum: boolean;
  addedAt: number;
}
export interface Subscription {
  browseId: string;
  name: string;
  thumbnail: string;
  addedAt: number;
}
export interface HistoryEntry {
  track: Track;
  playedAt: number;
  plays: number;
  ctx: string | null;
}

export interface Settings {
  deviceId: string;
  name: string;
  color: number;
  bass: number;
  volume: number;
  ytDlp: string;
  dataSaver: boolean;
  preferSaavn: boolean;
  accent: string | null;
  discordEnabled: boolean;
  tray: boolean;
  ytCookiesBrowser: string;
}

export interface Palette {
  colors: string[];
  dark: boolean;
}

export type SearchFilter = "songs" | "albums" | "artists" | "playlists";

export type Cmd =
  | { t: "add"; track: Track; playNext?: boolean }
  | { t: "addMany"; tracks: Track[]; playNext?: boolean; auto?: boolean }
  | { t: "playAll"; tracks: Track[]; index?: number; shuffle?: boolean }
  | { t: "remove"; uid: string }
  | { t: "move"; uid: string; toIndex: number }
  | { t: "playNow"; uid: string }
  | { t: "skip" }
  | { t: "previous" }
  | { t: "pause" }
  | { t: "resume" }
  | { t: "seek"; positionMs: number }
  | { t: "shuffle"; on: boolean }
  | { t: "clear" }
  | { t: "repeat"; mode: RepeatMode }
  | { t: "autoplay"; on: boolean };

export type UiEvent =
  | { type: "state"; snapshot: Snapshot }
  | { type: "position"; uid: string | null; positionMs: number; playing: boolean; loading: boolean }
  | { type: "error"; message: string }
  | { type: "together"; status: TogetherStatus }
  | { type: "sleep"; timer: SleepStatus | null };

/** endsAtMs null : arrêt à la fin du titre en cours. */
export interface SleepStatus { endsAtMs: number | null }

export type TogetherStatus = { state: "idle" } | { state: string; [k: string]: unknown };
