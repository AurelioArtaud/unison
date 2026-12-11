<script lang="ts">
  import { onMount } from "svelte";
  import { Play, Shuffle, Heart, ListMusic, Disc3, Mic2 } from "@lucide/svelte";
  import * as api from "$lib/api";
  import { player } from "$lib/player.svelte";
  import Shelf from "$lib/components/Shelf.svelte";
  import Card from "$lib/components/Card.svelte";
  import Cover from "$lib/components/Cover.svelte";
  import { greeting, itemHref, songs, toTrack } from "$lib/nav";
  import { events, fresh } from "$lib/wrapped/data";
  import { periodKey, periodLabel, type Period } from "$lib/wrapped/stats";
  import type { HistoryEntry, PlayContext, Section, Track, YtItem } from "$lib/types";

  let sections = $state<Section[]>([]);
  let shortcuts = $state<PlayContext[]>([]);
  let recent = $state<HistoryEntry[]>([]);
  let personal = $state<api.Personal | null>(null);
  let subs = $state<import("$lib/types").Subscription[]>([]);
  let loading = $state(true);
  let error = $state("");
  let wrapped = $state<Period | null>(null);

  onMount(async () => {
    events().then((log) => (wrapped = fresh(log))).catch(() => {});
    api.homeShortcuts().then((s) => (shortcuts = s.items)).catch(() => {});
    api.history(24).then((h) => (recent = h)).catch(() => {});
    api.homePersonal().then((p) => (personal = p)).catch(() => {});
    api.subscriptions().then((v) => (subs = v)).catch(() => {});
    try { sections = await api.home(); } catch (e) { error = String(e); }
    loading = false;
  });

  function href(c: PlayContext) {
    if (c.key === "fav") return "/library/favorites";
    if (c.key.startsWith("p:")) return `/playlist/${c.key.slice(2)}`;
    if (c.key.startsWith("c:")) return `/collection/${encodeURIComponent(c.key.slice(2))}`;
    if (c.key.startsWith("a:")) return `/artist/${encodeURIComponent(c.key.slice(2))}`;
    return "/";
  }

  async function playContext(c: PlayContext, e: Event) {
    e.preventDefault();
    if (c.key === "fav") { const t = await api.favorites(); if (t.length) player.play(t, 0, false, c); }
    else if (c.key.startsWith("p:")) { const t = (await api.playlistTracks(+c.key.slice(2))).map((r) => r.track); if (t.length) player.play(t, 0, false, c); }
    else if (c.key.startsWith("c:")) { const p = await api.collection(c.key.slice(2)); if (p.tracks.length) player.play(p.tracks, 0, false, c); }
  }

  const quick = (items: YtItem[]) => items.length > 0 && items.every((i) => i.type === "song");
  const key = (c: PlayContext) => c.kind === "favorites" ? Heart : c.kind === "playlist" ? ListMusic : c.kind === "artist" ? Mic2 : Disc3;
  const recentTracks = $derived(recent.map((r) => r.track).filter((t, i, a) => a.findIndex((x) => x.id === t.id) === i));
</script>

<div class="page">
  <div class="page-head">
    <div>
      <div class="kicker muted">{new Date().toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long" })}</div>
      <h1>{greeting()}.</h1>
    </div>
  </div>

  {#if wrapped}
    <a class="wrapped" href="/wrapped/story?p={periodKey(wrapped)}">✨ Ton Wrapped de {periodLabel(wrapped)} est prêt</a>
  {/if}

  {#if shortcuts.length}
    <div class="shortcuts">
      {#each shortcuts as c, i (c.key)}
        {@const Icon = key(c)}
        <a class="sc enter" style="animation-delay:{i * 40}ms" href={href(c)}>
          {#if c.thumbnail}<Cover src={c.thumbnail} size={64} radius={0} />{:else}<div class="ico"><Icon size={26} /></div>{/if}
          <span class="n clamp2">{c.title}</span>
          <button class="go" aria-label="Lire" onclick={(e) => playContext(c, e)}><Play size={18} fill="currentColor" /></button>
        </a>
      {/each}
    </div>
  {/if}

  {#if recentTracks.length}
    <Shelf title="Réécouter">
      {#each recentTracks.slice(0, 16) as t (t.id)}
        <Card title={t.title} subtitle={t.artist} image={t.cover} onplay={() => player.play(recentTracks, recentTracks.indexOf(t))} onclick={() => player.play(recentTracks, recentTracks.indexOf(t))} />
      {/each}
    </Shelf>
  {/if}

  {#if personal?.forYou.length}
    <Shelf title="Pour toi">
      {#each personal.forYou as t, i (t.id)}<Card title={t.title} subtitle={t.artist} image={t.cover} onplay={() => player.play(personal!.forYou, i)} onclick={() => player.play(personal!.forYou, i)} />{/each}
    </Shelf>
  {/if}
  {#if subs.length}
    <Shelf title="Tes artistes">
      {#each subs as a (a.browseId)}<Card title={a.name} subtitle="Artiste" image={a.thumbnail} round href="/artist/{encodeURIComponent(a.browseId)}" />{/each}
    </Shelf>
  {/if}
  {#if personal?.discover.length}
    <Shelf title="À découvrir">
      {#each personal.discover as t, i (t.id)}<Card title={t.title} subtitle={t.artist} image={t.cover} onplay={() => player.play(personal!.discover, i)} onclick={() => player.play(personal!.discover, i)} />{/each}
    </Shelf>
  {/if}
  {#if personal?.similarArtists.length}
    <Shelf title="Artistes proches de tes goûts">
      {#each personal.similarArtists as it}{#if it.type === "artist"}<Card title={it.title} subtitle={it.subtitle} image={it.thumbnail} round href={itemHref(it)} />{/if}{/each}
    </Shelf>
  {/if}
  {#if personal?.mostPlayed.length}
    <Shelf title="Les plus écoutés">
      {#each personal.mostPlayed as t, i (t.id)}<Card title={t.title} subtitle={t.artist} image={t.cover} onplay={() => player.play(personal!.mostPlayed, i)} onclick={() => player.play(personal!.mostPlayed, i)} />{/each}
    </Shelf>
  {/if}

  {#if loading}
    <div class="skeletons">{#each Array(6) as _}<div class="sk"></div>{/each}</div>
  {:else if error}
    <div class="err glass">Impossible de charger l'accueil YouTube Music.<br /><span class="muted">{error}</span></div>
  {/if}

  {#each sections as s (s.title)}
    {#if quick(s.items)}
      {@const tr = songs(s.items)}
      <section class="section">
        <div class="section-head"><h2>{s.title}</h2></div>
        <div class="quickgrid">
          {#each tr.slice(0, 12) as t, i (t.id)}
            <button class="q" onclick={() => player.play(tr, i)}>
              <Cover src={t.cover} size={52} radius={10} />
              <span class="qi"><span class="ellipsis b">{t.title}</span><span class="ellipsis muted s">{t.artist}</span></span>
            </button>
          {/each}
        </div>
      </section>
    {:else}
      <Shelf title={s.title}>
        {#each s.items as it, i (it.type + (it.type === "song" ? it.id : it.browseId) + i)}
          {#if it.type === "song"}
            {@const tr = songs(s.items)}
            <Card title={it.title} subtitle={it.artist} image={it.cover} onclick={() => player.play(tr, tr.findIndex((x) => x.id === it.id))} onplay={() => player.play(tr, tr.findIndex((x) => x.id === it.id))} />
          {:else}
            <Card title={it.title} subtitle={it.subtitle} image={it.thumbnail} href={itemHref(it)} round={it.type === "artist"} />
          {/if}
        {/each}
      </Shelf>
    {/if}
  {/each}
</div>

<style>
  .wrapped { display: block; margin-bottom: 22px; padding: 18px 22px; border-radius: 20px; font-weight: 750; font-size: 17px; color: #fff; background: linear-gradient(120deg, #5b3df5, #c43d8c); }
  .kicker { font-size: 13px; font-weight: 650; text-transform: capitalize; margin-bottom: 4px; }
  h1 { font-size: 44px; background: linear-gradient(135deg, #fff, color-mix(in srgb, var(--c1) 60%, #fff)); -webkit-background-clip: text; background-clip: text; color: transparent; }
  .shortcuts { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 12px; }
  .sc { position: relative; display: flex; align-items: center; gap: 14px; height: 64px; padding-right: 14px; border-radius: 14px; overflow: hidden; background: var(--surface); border: 1px solid var(--line); transition: background 0.25s, transform 0.3s var(--ease); }
  .sc:hover { background: var(--surface-3); transform: translateY(-2px); }
  .sc :global(.cover) { flex-shrink: 0; }
  .ico { width: 64px; height: 64px; display: grid; place-items: center; background: linear-gradient(135deg, var(--c1), var(--c2)); color: #fff; flex-shrink: 0; }
  .n { font-weight: 700; flex: 1; }
  .go { width: 38px; height: 38px; border-radius: 50%; display: grid; place-items: center; color: #fff; background: var(--c1); box-shadow: 0 6px 18px -4px var(--c1); opacity: 0; transform: translateX(8px); transition: all 0.3s var(--ease); flex-shrink: 0; }
  .sc:hover .go { opacity: 1; transform: none; }
  .quickgrid { display: grid; grid-template-columns: repeat(auto-fill, minmax(300px, 1fr)); grid-auto-flow: row; gap: 4px 20px; }
  .q { display: flex; align-items: center; gap: 14px; padding: 7px 10px; border-radius: 14px; text-align: left; transition: background 0.2s; min-width: 0; }
  .q:hover { background: var(--surface-2); } .qi { display: flex; flex-direction: column; min-width: 0; } .b { font-weight: 650; } .s { font-size: 13px; }
  .skeletons { display: flex; gap: 22px; margin-top: 40px; } .sk { width: 176px; height: 220px; border-radius: 18px; background: linear-gradient(110deg, var(--surface) 30%, var(--surface-2) 50%, var(--surface) 70%); background-size: 200% 100%; animation: sh 1.4s linear infinite; }
  @keyframes sh { to { background-position: -200% 0; } }
  .err { margin-top: 40px; padding: 24px; border-radius: 18px; }
</style>
