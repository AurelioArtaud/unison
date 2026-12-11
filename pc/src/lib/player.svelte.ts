import { listen } from "@tauri-apps/api/event";
import * as api from "./api";
import type { Cmd, Lyrics, PlayContext, SleepStatus, Snapshot, TogetherStatus, Track, UiEvent } from "./types";

const empty: Snapshot = {
  sessionId: "", hostName: "", transport: "LOCAL", members: [], queue: [], history: [],
  anchor: { item: null, positionMs: 0, hostTimeMs: 0, playing: false },
  repeat: "OFF", autoplay: true, shuffle: false, queueOrder: [], version: 0,
};

const DEFAULT_PALETTE = ["#7c5cff", "#ff5c93", "#3ec8ff"];

class PlayerStore {
  snap = $state<Snapshot>(empty);
  loading = $state(false);
  volume = $state(1);
  bass = $state(0);
  palette = $state<string[]>(DEFAULT_PALETTE);
  favIds = $state<Set<string>>(new Set());
  /** Augmente quand la synchro apporte du nouveau : les pages de la bibliothèque se rechargent. */
  libraryVersion = $state(0);
  lyrics = $state<Lyrics | null>(null);
  lyricsState = $state<"idle" | "loading" | "none">("idle");
  nowPlayingOpen = $state(false);
  panel = $state<"lyrics" | "queue">("lyrics");
  errors = $state<{ id: number; message: string }[]>([]);
  together = $state<TogetherStatus>({ state: "idle" });
  sleep = $state<SleepStatus | null>(null);

  current = $derived(this.snap.anchor.item?.track ?? null);
  playing = $derived(this.snap.anchor.playing);
  shared = $derived(this.snap.members.length > 1);

  private baseMs = 0;
  private baseAt = 0;
  private baseUid: string | null = null;
  private errId = 0;
  private paletteFor = "";
  private lyricsFor = "";
  private started = false;

  /** Position courante en ms, interpolée entre deux mesures du moteur. */
  position(): number {
    const a = this.snap.anchor;
    if (!a.item) return 0;
    const elapsed = this.playing && !this.loading ? performance.now() - this.baseAt : 0;
    const base = this.baseUid === a.item.uid ? this.baseMs : a.positionMs;
    return Math.max(0, Math.min(base + elapsed, a.item.track.durationMs || Infinity));
  }

  async init() {
    if (this.started) return;
    this.started = true;
    await listen<UiEvent>("unison", (e) => this.onEvent(e.payload));
    await listen("library-synced", () => { this.libraryVersion++; this.refreshFavorites(); });
    this.apply(await api.snapshot());
    const s = await api.getSettings();
    this.volume = s.volume;
    this.bass = s.bass;
    this.refreshFavorites();
    this.together = await api.togetherStatus();
    this.sleep = await api.sleepTimer();
  }

  private onEvent(ev: UiEvent) {
    switch (ev.type) {
      case "state":
        this.apply(ev.snapshot);
        break;
      case "position":
        this.baseUid = ev.uid;
        this.baseMs = ev.positionMs;
        this.baseAt = performance.now();
        this.loading = ev.loading;
        break;
      case "error":
        this.toast(ev.message);
        break;
      case "together":
        this.together = ev.status;
        break;
      case "sleep":
        this.sleep = ev.timer;
        break;
    }
  }

  private apply(s: Snapshot) {
    const prev = this.snap.anchor.item?.uid;
    this.snap = s;
    const now = s.anchor.item?.uid;
    if (prev !== now) {
      this.baseUid = now ?? null;
      this.baseMs = s.anchor.positionMs;
      this.baseAt = performance.now();
      this.loading = !!now;
      this.onTrackChange();
    } else if (s.anchor.item) {
      // Seek ou pause : on repart de l'ancre.
      this.baseUid = s.anchor.item.uid;
      this.baseMs = s.anchor.positionMs;
      this.baseAt = performance.now();
    }
  }

  private async onTrackChange() {
    const t = this.current;
    if (!t) {
      this.lyrics = null;
      this.lyricsState = "idle";
      this.setPalette(DEFAULT_PALETTE);
      return;
    }
    if (t.cover && t.cover !== this.paletteFor) {
      this.paletteFor = t.cover;
      api.palette(t.cover).then((p) => this.paletteFor === t.cover && this.setPalette(p.colors)).catch(() => {});
    }
    // Blind test : chercher les paroles n'aurait pas de sens.
    if (t.id.startsWith("blind:")) {
      this.lyricsFor = t.id;
      this.lyrics = null;
      this.lyricsState = "none";
      return;
    }
    if (t.id !== this.lyricsFor) {
      this.lyricsFor = t.id;
      this.lyrics = null;
      this.lyricsState = "loading";
      api.lyrics(t)
        .then((l) => {
          if (this.lyricsFor !== t.id) return;
          this.lyrics = l;
          this.lyricsState = l && (l.lines.length > 0) ? "idle" : "none";
        })
        .catch(() => this.lyricsFor === t.id && (this.lyricsState = "none"));
    }
  }

  private setPalette(c: string[]) {
    const full = [c[0] ?? DEFAULT_PALETTE[0], c[1] ?? c[0] ?? DEFAULT_PALETTE[1], c[2] ?? c[1] ?? c[0] ?? DEFAULT_PALETTE[2]];
    this.palette = full;
    const r = document.documentElement.style;
    r.setProperty("--c1", full[0]);
    r.setProperty("--c2", full[1]);
    r.setProperty("--c3", full[2]);
  }

  toast(message: string) {
    const id = ++this.errId;
    this.errors = [...this.errors, { id, message }];
    setTimeout(() => (this.errors = this.errors.filter((e) => e.id !== id)), 5000);
  }

  async refreshFavorites() {
    this.favIds = new Set(await api.favoriteIds());
  }

  isFav(id: string) {
    return this.favIds.has(id);
  }

  async toggleFav(t: Track) {
    const on = await api.toggleFavorite(t);
    const next = new Set(this.favIds);
    on ? next.add(t.id) : next.delete(t.id);
    this.favIds = next;
    this.toast(on ? "Ajouté aux favoris" : "Retiré des favoris");
  }

  cmd(c: Cmd) {
    return api.dispatch(c);
  }

  play(tracks: Track[], index = 0, shuffle = false, ctx: PlayContext | null = null) {
    return api.playTracks(tracks, index, shuffle, ctx);
  }

  toggle() {
    return this.cmd({ t: this.playing ? "pause" : "resume" });
  }

  seek(ms: number) {
    this.baseMs = ms;
    this.baseAt = performance.now();
    return this.cmd({ t: "seek", positionMs: Math.round(ms) });
  }

  cycleRepeat() {
    const next = this.snap.repeat === "OFF" ? "ALL" : this.snap.repeat === "ALL" ? "ONE" : "OFF";
    return this.cmd({ t: "repeat", mode: next });
  }

  addNext(t: Track) {
    this.toast("Sera lu ensuite");
    return this.cmd({ t: "add", track: t, playNext: true });
  }

  addToQueue(t: Track) {
    this.toast("Ajouté à la file");
    return this.cmd({ t: "add", track: t });
  }

  setVolume(v: number) {
    this.volume = v;
    api.setVolume(v);
  }

  setBass(l: number) {
    this.bass = l;
    api.setBass(l);
  }
}

export const player = new PlayerStore();
