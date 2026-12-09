<script lang="ts">
  import { page } from "$app/state";
  import { Play, Shuffle, Plus, Heart, Download } from "@lucide/svelte";
  import * as api from "$lib/api";
  import { player } from "$lib/player.svelte";
  import TrackRow from "$lib/components/TrackRow.svelte";
  import Card from "$lib/components/Card.svelte";
  import Cover from "$lib/components/Cover.svelte";
  import { plural } from "$lib/format";
  import type { PlaylistSummary, Saved, Subscription, Track } from "$lib/types";

  const tab = $derived(page.params.tab ?? "favorites");
  const titles: Record<string, string> = { favorites: "Favoris", playlists: "Playlists", albums: "Albums & playlists", artists: "Artistes suivis", downloads: "Téléchargements" };

  let favs = $state<Track[]>([]);
  let lists = $state<PlaylistSummary[]>([]);
  let albums = $state<Saved[]>([]);
  let artists = $state<Subscription[]>([]);
  let naming = $state(false);
  let name = $state("");

  $effect(() => {
    const t = tab;
    if (t === "favorites") api.favorites().then((v) => (favs = v));
    else if (t === "playlists") api.playlists().then((v) => (lists = v));
    else if (t === "albums") api.saved().then((v) => (albums = v));
    else if (t === "artists") api.subscriptions().then((v) => (artists = v));
  });

  const favCtx = { key: "fav", kind: "favorites", title: "Favoris", subtitle: "", thumbnail: "" };

  async function create() {
    if (!name.trim()) return;
    const pid = await api.createPlaylist(name);
    name = ""; naming = false;
    lists = await api.playlists();
    location.assign(`/playlist/${pid}`);
  }
</script>

<div class="page">
  <div class="page-head">
    <h1>{titles[tab] ?? "Bibliothèque"}</h1>
    {#if tab === "favorites" && favs.length}
      <div class="acts">
        <button class="btn primary" onclick={() => player.play(favs, 0, false, favCtx)}><Play size={18} fill="currentColor" />Lire</button>
        <button class="btn" onclick={() => player.play(favs, 0, true, favCtx)}><Shuffle size={17} />Aléatoire</button>
      </div>
    {/if}
    {#if tab === "playlists"}
      <button class="btn primary" onclick={() => (naming = true)}><Plus size={18} />Nouvelle playlist</button>
    {/if}
  </div>

  {#if tab === "favorites"}
    {#if favs.length}
      <p class="muted sub">{plural(favs.length, "titre", "titres")}</p>
      {#each favs as t, i (t.id)}<TrackRow track={t} index={i} onplay={() => player.play(favs, i, false, favCtx)} extra={[{ label: "Retirer des favoris", danger: true, run: async () => { await player.toggleFav(t); favs = favs.filter((x) => x.id !== t.id); } }]} />{/each}
    {:else}
      <div class="empty"><Heart size={42} /><h2>Aucun favori pour l'instant</h2><p class="muted">Appuie sur le cœur d'un titre pour le retrouver ici.</p></div>
    {/if}
  {:else if tab === "playlists"}
    {#if naming}
      <form class="naming glass" onsubmit={(e) => { e.preventDefault(); create(); }}>
        <input placeholder="Nom de la playlist" bind:value={name} />
        <button class="btn primary" type="submit">Créer</button>
        <button class="btn ghost" type="button" onclick={() => (naming = false)}>Annuler</button>
      </form>
    {/if}
    <div class="grid">
      {#each lists as p (p.pid)}<Card title={p.name} subtitle={plural(p.count, "titre", "titres")} image={p.cover ?? ""} href="/playlist/{p.pid}" />{/each}
    </div>
    {#if !lists.length && !naming}<div class="empty"><h2>Pas encore de playlist</h2><p class="muted">Crée-en une pour ranger tes titres préférés.</p></div>{/if}
  {:else if tab === "albums"}
    <div class="grid">
      {#each albums as a (a.browseId)}<Card title={a.title} subtitle={a.subtitle} image={a.thumbnail} href="/collection/{encodeURIComponent(a.browseId)}" />{/each}
    </div>
    {#if !albums.length}<div class="empty"><h2>Rien d'enregistré</h2><p class="muted">Enregistre un album ou une playlist depuis sa page.</p></div>{/if}
  {:else if tab === "artists"}
    <div class="grid">
      {#each artists as a (a.browseId)}<Card title={a.name} subtitle="Artiste" image={a.thumbnail} round href="/artist/{encodeURIComponent(a.browseId)}" />{/each}
    </div>
    {#if !artists.length}<div class="empty"><h2>Aucun artiste suivi</h2><p class="muted">Suis un artiste depuis sa page pour nourrir ton accueil et la radio.</p></div>{/if}
  {:else}
    <div class="empty"><Download size={42} /><h2>Téléchargements</h2><p class="muted">Bientôt : écoute tes titres hors ligne.</p></div>
  {/if}
</div>

<style>
  .acts { display: flex; gap: 10px; } .sub { margin: -10px 0 14px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, 176px); gap: 28px 24px; padding: 10px; }
  .empty { display: flex; flex-direction: column; align-items: center; text-align: center; gap: 10px; padding: 100px 0; color: var(--faint); } .empty h2 { color: var(--text); }
  .naming { display: flex; gap: 10px; padding: 12px; border-radius: 999px; max-width: 560px; margin-bottom: 24px; }
  .naming input { flex: 1; background: none; border: none; outline: none; padding: 0 14px; font-weight: 600; font-size: 16px; user-select: text; }
</style>
