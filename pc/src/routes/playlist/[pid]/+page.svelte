<script lang="ts">
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import { Play, Shuffle, Pencil, Trash2, Check } from "@lucide/svelte";
  import * as api from "$lib/api";
  import { player } from "$lib/player.svelte";
  import TrackRow from "$lib/components/TrackRow.svelte";
  import Cover from "$lib/components/Cover.svelte";
  import { longDuration, plural } from "$lib/format";
  import type { PlayContext, PlaylistSummary, PlaylistTrack } from "$lib/types";

  const pid = $derived(Number(page.params.pid));
  let info = $state<PlaylistSummary | null>(null);
  let rows = $state<PlaylistTrack[]>([]);
  let editing = $state(false);
  let name = $state("");

  async function load() {
    const [all, r] = await Promise.all([api.playlists(), api.playlistTracks(pid)]);
    info = all.find((p) => p.pid === pid) ?? null;
    rows = r;
    name = info?.name ?? "";
  }
  $effect(() => { pid; player.libraryVersion; load(); });

  const tracks = $derived(rows.map((r) => r.track));
  const total = $derived(tracks.reduce((a, t) => a + t.durationMs, 0));
  const ctx = $derived<PlayContext>({ key: `p:${pid}`, kind: "playlist", title: info?.name ?? "", subtitle: plural(rows.length, "titre", "titres"), thumbnail: info?.cover ?? "" });

  async function rename() { await api.renamePlaylist(pid, name); editing = false; await load(); }
  async function remove() { if (confirm(`Supprimer « ${info?.name} » ?`)) { await api.deletePlaylist(pid); goto("/library/playlists"); } }
  async function drop(rowIds: number[]) {
    for (const id of rowIds) await api.removePlaylistTrack(id);
    await load();
  }
</script>

<div class="page">
  {#if info}
    <div class="head enter">
      <div class="cov"><Cover src={info.cover ?? ""} size="100%" radius={22} /></div>
      <div class="meta">
        <div class="kicker muted">Playlist</div>
        {#if editing}
          <form onsubmit={(e) => { e.preventDefault(); rename(); }} class="edit"><input bind:value={name} /><button class="btn primary" type="submit"><Check size={17} />OK</button></form>
        {:else}<h1 class="clamp2">{info.name}</h1>{/if}
        <div class="muted">{plural(rows.length, "titre", "titres")}{#if total} · {longDuration(total)}{/if}</div>
        <div class="actions">
          <button class="btn primary" onclick={() => player.play(tracks, 0, false, ctx)} disabled={!rows.length}><Play size={18} fill="currentColor" />Lire</button>
          <button class="btn" onclick={() => player.play(tracks, 0, true, ctx)} disabled={!rows.length}><Shuffle size={17} />Aléatoire</button>
          <button class="icon-btn" onclick={() => (editing = !editing)} aria-label="Renommer"><Pencil size={18} /></button>
          <button class="icon-btn" onclick={remove} aria-label="Supprimer"><Trash2 size={18} /></button>
        </div>
      </div>
    </div>
    {#each rows as r, i (r.rowId)}
      <TrackRow track={r.track} index={i} onplay={() => player.play(tracks, i, false, ctx)} extra={[{ label: "Retirer de la playlist", danger: true, run: () => drop([r.rowId]) }]} removal={{ label: "Retirer de la playlist", item: r.rowId, run: drop }} />
    {:else}
      <div class="muted empty">Cette playlist est vide. Ajoute des titres avec le menu ⋮ de n'importe quel morceau.</div>
    {/each}
  {/if}
</div>

<style>
  .head { display: flex; gap: 36px; align-items: end; margin-bottom: 30px; }
  .cov { width: 220px; flex-shrink: 0; aspect-ratio: 1; box-shadow: 0 30px 70px -20px color-mix(in srgb, var(--c1) 60%, #000); border-radius: 22px; }
  .meta { display: flex; flex-direction: column; gap: 8px; min-width: 0; } .kicker { font-size: 12px; font-weight: 800; letter-spacing: 0.14em; text-transform: uppercase; }
  .actions { display: flex; gap: 10px; margin-top: 14px; align-items: center; } .btn:disabled { opacity: 0.4; pointer-events: none; }
  .edit { display: flex; gap: 10px; } .edit input { font-size: 30px; font-weight: 800; background: var(--surface); border: 1px solid var(--line); border-radius: 14px; padding: 6px 14px; outline: none; user-select: text; }
  .empty { padding: 50px; text-align: center; }
</style>
