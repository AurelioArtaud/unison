<script lang="ts">
  import { Play, ListStart, ListPlus, Heart, ListMusic, Download, Trash2, X, Plus } from "@lucide/svelte";
  import { afterNavigate } from "$app/navigation";
  import * as api from "../api";
  import { player } from "../player.svelte";
  import { selection } from "../selection.svelte";
  import { plural } from "../format";
  import type { PlaylistSummary, Track } from "../types";

  let picking = $state(false);
  let lists = $state<PlaylistSummary[]>([]);
  const removal = $derived(selection.count ? selection.removal() : null);

  afterNavigate(() => selection.clear());
  $effect(() => { if (!selection.count) picking = false; });

  const titres = (n: number) => plural(n, "titre", "titres");

  /** Applique l'action aux titres choisis puis ferme la sélection. */
  async function run(action: (tracks: Track[]) => unknown, message?: (n: number) => string) {
    const tracks = selection.tracks();
    selection.clear();
    try {
      await action(tracks);
      if (message) player.toast(message(tracks.length));
    } catch (e) {
      player.toast(String(e));
    }
  }

  async function pick() {
    picking = !picking;
    if (picking) lists = await api.playlists();
  }

  const addTo = (pid: number) => run(async (t) => {
    const n = await api.addToPlaylist(pid, t);
    player.toast(n ? `${titres(n)} dans la playlist` : "Déjà dans la playlist");
  });

  const newPlaylist = () => run(async (t) => {
    const name = t[0].title.slice(0, 40);
    await api.addToPlaylist(await api.createPlaylist(name), t);
    player.toast(`Playlist « ${name} » créée`);
  });

  async function remove() {
    const r = removal;
    selection.clear();
    try { await r?.run(); } catch (e) { player.toast(String(e)); }
  }

  function key(e: KeyboardEvent) {
    if (!selection.count || player.nowPlayingOpen) return;
    const el = e.target as HTMLElement;
    if (e.key === "Escape") selection.clear();
    else if (e.key.toLowerCase() === "a" && (e.ctrlKey || e.metaKey) && el.tagName !== "INPUT") {
      e.preventDefault();
      selection.all();
    }
  }
</script>

<svelte:window onkeydown={key} />

{#if selection.count}
  <div class="bar" role="toolbar" aria-label="Actions sur la sélection">
    <button class="icon-btn" onclick={() => selection.clear()} aria-label="Annuler la sélection" title="Annuler (Échap)"><X size={18} /></button>
    <b>{titres(selection.count)}</b>
    <span class="sep"></span>
    <button class="icon-btn" onclick={() => run((t) => player.play(t))} aria-label="Lire" title="Lire"><Play size={18} fill="currentColor" /></button>
    <button class="icon-btn" onclick={() => run((t) => player.cmd({ t: "addMany", tracks: t, playNext: true }), (n) => `${titres(n)} à la suite`)} aria-label="Lire ensuite" title="Lire ensuite"><ListStart size={18} /></button>
    <button class="icon-btn" onclick={() => run((t) => player.cmd({ t: "addMany", tracks: t }), (n) => `${titres(n)} dans la file`)} aria-label="Ajouter à la file" title="Ajouter à la file"><ListPlus size={18} /></button>
    <button class="icon-btn" onclick={() => run(async (t) => { await api.addFavorites(t); await player.refreshFavorites(); }, (n) => `${titres(n)} dans les favoris`)} aria-label="Ajouter aux favoris" title="Ajouter aux favoris"><Heart size={18} /></button>
    <div class="pl">
      <button class="icon-btn" onclick={pick} aria-label="Ajouter à une playlist" title="Ajouter à une playlist"><ListMusic size={18} /></button>
      {#if picking}
        <div class="pop">
          <button onclick={newPlaylist}><Plus size={16} />Nouvelle playlist</button>
          {#each lists as p (p.pid)}<button onclick={() => addTo(p.pid)}><span class="ellipsis">{p.name}</span><span class="muted">{p.count}</span></button>{/each}
        </div>
      {/if}
    </div>
    <button class="icon-btn" onclick={() => run((t) => api.downloadTracks(t), (n) => `Téléchargement de ${titres(n)}`)} aria-label="Télécharger" title="Télécharger"><Download size={18} /></button>
    {#if removal}
      <button class="icon-btn danger" onclick={remove} aria-label={removal.label} title={removal.label}><Trash2 size={18} /></button>
    {/if}
  </div>
{/if}

<style>
  .bar { position: fixed; z-index: 40; bottom: calc(var(--player-h) + 28px); left: calc(50% + var(--sidebar) / 2); transform: translateX(-50%); display: flex; align-items: center; gap: 4px; padding: 8px 14px 8px 8px; border-radius: 999px; background: rgba(24,24,34,0.96); border: 1px solid var(--line); box-shadow: 0 24px 60px -10px rgba(0,0,0,0.8); white-space: nowrap; }
  b { margin: 0 6px; }
  .sep { width: 1px; height: 22px; background: var(--line); margin: 0 4px; }
  .danger { color: #ff7a8a; }
  .pl { position: relative; }
  .pop { position: absolute; bottom: calc(100% + 14px); left: 50%; transform: translateX(-50%); width: 240px; max-height: 260px; overflow: auto; padding: 6px; border-radius: 16px; background: rgba(24,24,34,0.98); border: 1px solid var(--line); box-shadow: 0 24px 60px -10px rgba(0,0,0,0.8); }
  .pop button { display: flex; align-items: center; gap: 10px; width: 100%; padding: 9px 12px; border-radius: 10px; font-weight: 600; text-align: left; }
  .pop button:hover { background: var(--surface-3); }
  .pop .muted { margin-left: auto; font-size: 12px; }
</style>
