<script lang="ts">
  import { page } from "$app/state";
  import { Play, Shuffle, BookmarkPlus, BookmarkCheck, ListPlus, Download } from "@lucide/svelte";
  import * as api from "$lib/api";
  import { player } from "$lib/player.svelte";
  import TrackRow from "$lib/components/TrackRow.svelte";
  import Cover from "$lib/components/Cover.svelte";
  import Shelf from "$lib/components/Shelf.svelte";
  import Card from "$lib/components/Card.svelte";
  import { itemHref, songs } from "$lib/nav";
  import { longDuration, plural } from "$lib/format";
  import type { CollectionPage, PlayContext } from "$lib/types";

  const id = $derived(decodeURIComponent(page.params.id ?? ""));
  let data = $state<CollectionPage | null>(null);
  let saved = $state(false);
  let error = $state("");

  $effect(() => {
    const cur = id;
    data = null; error = "";
    api.collection(cur).then((d) => (data = d)).catch((e) => (error = String(e)));
    api.saved().then((s) => (saved = s.some((x) => x.browseId === cur)));
  });

  const ctx = $derived<PlayContext | null>(data ? { key: `c:${id}`, kind: data.isAlbum ? "album" : "ytplaylist", title: data.title, subtitle: data.subtitle, thumbnail: data.thumbnail } : null);
  const total = $derived(data ? data.tracks.reduce((a, t) => a + t.durationMs, 0) : 0);

  async function toggleSave() {
    if (!data) return;
    if (saved) await api.unsaveItem(id);
    else await api.saveItem({ browseId: id, title: data.title, subtitle: data.subtitle, thumbnail: data.thumbnail, isAlbum: data.isAlbum, addedAt: 0 });
    saved = !saved;
    player.toast(saved ? "Ajouté à ta bibliothèque" : "Retiré de ta bibliothèque");
  }
</script>

<div class="page">
  {#if error}
    <div class="glass err">Impossible de charger cette page.<br /><span class="muted">{error}</span></div>
  {:else if !data}
    <div class="head"><div class="sk cov"></div><div class="sk line"></div></div>
  {:else}
    <div class="head enter">
      <div class="cov"><Cover src={data.thumbnail} size="100%" radius={22} /></div>
      <div class="meta">
        <div class="kicker muted">{data.isAlbum ? "Album" : "Playlist"}</div>
        <h1 class="clamp2">{data.title}</h1>
        <div class="sub">
          {#if data.artistId}<a class="who" href="/artist/{encodeURIComponent(data.artistId)}">{data.artist}</a>{:else if data.artist}<span class="who">{data.artist}</span>{/if}
          <span class="muted">{data.subtitle}</span>
        </div>
        <div class="muted info">{plural(data.tracks.length, "titre", "titres")}{#if total} · {longDuration(total)}{/if}{#if data.info} · {data.info}{/if}</div>
        <div class="actions">
          <button class="btn primary" onclick={() => player.play(data!.tracks, 0, false, ctx)} disabled={!data.tracks.length}><Play size={18} fill="currentColor" />Lire</button>
          <button class="btn" onclick={() => player.play(data!.tracks, 0, true, ctx)} disabled={!data.tracks.length}><Shuffle size={17} />Aléatoire</button>
          <button class="btn" onclick={toggleSave}>{#if saved}<BookmarkCheck size={17} />Enregistré{:else}<BookmarkPlus size={17} />Enregistrer{/if}</button>
          <button class="icon-btn" onclick={() => { api.downloadTracks(data!.tracks); player.toast(`Téléchargement de ${data!.tracks.length} titres`); }} aria-label="Télécharger"><Download size={20} /></button>
          <button class="icon-btn" onclick={() => { player.cmd({ t: "addMany", tracks: data!.tracks }); player.toast("Ajouté à la file"); }} aria-label="Ajouter à la file"><ListPlus size={20} /></button>
        </div>
      </div>
    </div>

    <div class="list">
      {#each data.tracks as t, i (t.id + i)}
        <TrackRow track={t} index={i} showAlbum={!data.isAlbum} showCover={!data.isAlbum ? true : false} onplay={() => player.play(data!.tracks, i, false, ctx)} />
      {/each}
    </div>

    {#each data.related as s (s.title)}
      <Shelf title={s.title}>
        {#each s.items as it, i (i)}
          {#if it.type === "song"}{@const tr = songs(s.items)}<Card title={it.title} subtitle={it.artist} image={it.cover} onclick={() => player.play(tr, tr.findIndex((x) => x.id === it.id))} />
          {:else}<Card title={it.title} subtitle={it.subtitle} image={it.thumbnail} href={itemHref(it)} round={it.type === "artist"} />{/if}
        {/each}
      </Shelf>
    {/each}
  {/if}
</div>

<style>
  .head { display: flex; gap: 36px; align-items: end; margin-bottom: 30px; }
  .cov { width: 260px; flex-shrink: 0; aspect-ratio: 1; box-shadow: 0 30px 70px -20px color-mix(in srgb, var(--c1) 60%, #000); border-radius: 22px; }
  .meta { min-width: 0; display: flex; flex-direction: column; gap: 8px; }
  .kicker { font-size: 12px; font-weight: 800; letter-spacing: 0.14em; text-transform: uppercase; }
  .sub { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; font-weight: 650; } .who { color: var(--text); } a.who:hover { text-decoration: underline; }
  .info { font-size: 13px; } .actions { display: flex; gap: 10px; margin-top: 14px; align-items: center; }
  .btn:disabled { opacity: 0.4; pointer-events: none; }
  .err { padding: 24px; border-radius: 18px; }
  .sk { background: linear-gradient(110deg, var(--surface) 30%, var(--surface-2) 50%, var(--surface) 70%); background-size: 200% 100%; animation: sh 1.4s linear infinite; border-radius: 22px; } .sk.line { height: 120px; flex: 1; }
  @keyframes sh { to { background-position: -200% 0; } }
</style>
