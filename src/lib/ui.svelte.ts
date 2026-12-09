import * as api from "./api";
import { player } from "./player.svelte";
import type { PlaylistSummary, Track } from "./types";
import { ytLink } from "./format";

class MenuStore {
  open = $state(false);
  x = $state(0);
  y = $state(0);
  track = $state<Track | null>(null);
  extra = $state<{ label: string; run: () => void; danger?: boolean }[]>([]);
  playlists = $state<PlaylistSummary[]>([]);
  sub = $state(false);

  async show(e: MouseEvent, track: Track, extra: { label: string; run: () => void; danger?: boolean }[] = []) {
    e.preventDefault();
    e.stopPropagation();
    this.track = track;
    this.extra = extra;
    this.sub = false;
    this.x = e.clientX;
    this.y = e.clientY;
    this.open = true;
    this.playlists = await api.playlists();
  }

  close() {
    this.open = false;
  }

  async addToPlaylist(pid: number) {
    if (!this.track) return;
    const n = await api.addToPlaylist(pid, [this.track]);
    player.toast(n ? "Ajouté à la playlist" : "Déjà dans la playlist");
    this.close();
  }

  async newPlaylist() {
    if (!this.track) return;
    const name = this.track.title.slice(0, 40);
    const pid = await api.createPlaylist(name);
    await api.addToPlaylist(pid, [this.track]);
    player.toast(`Playlist « ${name} » créée`);
    this.close();
  }

  copyLink() {
    if (this.track) navigator.clipboard?.writeText(ytLink(this.track.id));
    player.toast("Lien copié");
    this.close();
  }
}

export const menu = new MenuStore();
