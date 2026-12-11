<script lang="ts">
  import { Search, X, Clock, TrendingUp } from "@lucide/svelte";
  import * as api from "$lib/api";
  import { player } from "$lib/player.svelte";
  import TrackRow from "$lib/components/TrackRow.svelte";
  import Card from "$lib/components/Card.svelte";
  import { itemHref, songs } from "$lib/nav";
  import type { SearchFilter, Track, YtItem } from "$lib/types";

  const filters: { id: SearchFilter; label: string }[] = [
    { id: "songs", label: "Titres" }, { id: "albums", label: "Albums" }, { id: "artists", label: "Artistes" }, { id: "playlists", label: "Playlists" },
  ];
  let q = $state("");
  let filter = $state<SearchFilter>("songs");
  let results = $state<YtItem[]>([]);
  let srcList = $state<api.SourceCfg[]>([]);
  let srcId = $state<string | null>(null);
  let srcTracks = $state<Track[]>([]);
  let mine = $state<Track[]>([]);
  let sugg = $state<string[]>([]);
  let busy = $state(false);
  let searched = $state("");
  let focused = $state(false);
  let recent = $state<string[]>(JSON.parse(localStorage.getItem("recent-searches") ?? "[]"));
  let timer: ReturnType<typeof setTimeout>;
  let input: HTMLInputElement;

  $effect(() => { input?.focus(); });
  $effect(() => { api.sources().then((v) => (srcList = [{ id: "saavn", name: "JioSaavn", base: "" }, ...v])); });

  function typing() {
    clearTimeout(timer);
    if (!q.trim()) { sugg = []; return; }
    timer = setTimeout(async () => { try { sugg = (await api.suggestions(q)).slice(0, 7); } catch {} }, 180);
  }

  async function run(text = q, f = filter) {
    text = text.trim();
    if (!text) return;
    q = text; focused = false; sugg = []; busy = true; searched = text;
    recent = [text, ...recent.filter((r) => r !== text)].slice(0, 8);
    localStorage.setItem("recent-searches", JSON.stringify(recent));
    api.searchLibrary(text).then((t) => (mine = t.slice(0, 6))).catch(() => {});
    if (srcId) {
      try { srcTracks = await api.searchSource(srcId, text); } catch (e) { player.toast("Source : " + e); srcTracks = []; }
      busy = false; return;
    }
    try { results = await api.search(text, f); } catch (e) { player.toast("Recherche impossible : " + e); results = []; }
    busy = false;
  }

  function setFilter(f: SearchFilter) { srcId = null; filter = f; if (searched) run(searched, f); }
  function setSource(id: string) { srcId = id; if (searched) run(searched); }
  const tracks = $derived(songs(results));
</script>

<div class="page">
  <div class="bar glass" class:focus={focused}>
    <Search size={20} />
    <input bind:this={input} bind:value={q} placeholder="Titres, albums, artistes, playlists…" oninput={typing} onfocus={() => (focused = true)} onblur={() => setTimeout(() => (focused = false), 150)}
      onkeydown={(e) => e.key === "Enter" && run()} />
    {#if q}<button class="icon-btn" onclick={() => { q = ""; sugg = []; results = []; searched = ""; input.focus(); }} aria-label="Effacer"><X size={18} /></button>{/if}
    {#if focused && (sugg.length || (!q && recent.length))}
      <div class="drop glass">
        {#each q ? sugg : recent as s}
          <button onmousedown={() => run(s)}>{#if q}<TrendingUp size={16} />{:else}<Clock size={16} />{/if}{s}</button>
        {/each}
      </div>
    {/if}
  </div>

  <div class="chips">
    {#each filters as f}<button class="chip" class:active={!srcId && filter === f.id} onclick={() => setFilter(f.id)}>{f.label}</button>{/each}
    {#each srcList as c}<button class="chip src" class:active={srcId === c.id} onclick={() => setSource(c.id)}>{c.name}</button>{/each}
  </div>

  {#if busy}
    <div class="muted center">Recherche…</div>
  {:else if searched && srcId && !srcTracks.length}
    <div class="muted center">Aucun résultat dans cette source.</div>
  {:else if searched && !srcId && !results.length}
    <div class="muted center">Aucun résultat pour « {searched} ».</div>
  {:else if !searched}
    <div class="hint">
      <Search size={42} />
      <h2>Que veux-tu écouter ?</h2>
      <p class="muted">Cherche un titre, un album, un artiste ou une playlist sur YouTube Music.</p>
    </div>
  {/if}

  {#if mine.length && !busy}
    <section class="section">
      <div class="section-head"><h2>Dans ta bibliothèque</h2></div>
      {#each mine as t, i (t.id)}<TrackRow track={t} index={i} showAlbum={false} onplay={() => player.play(mine, i)} />{/each}
    </section>
  {/if}

  {#if srcId && srcTracks.length && !busy}
    <section class="section">{#each srcTracks as t, i (t.id)}<TrackRow track={t} index={i} onplay={() => player.play(srcTracks, i)} />{/each}</section>
  {:else if results.length && !busy}
    <section class="section">
      {#if filter === "songs"}
        {#each tracks as t, i (t.id)}<TrackRow track={t} index={i} onplay={() => player.play(tracks, i)} />{/each}
      {:else}
        <div class="grid">
          {#each results as it (it.type === "song" ? it.id : it.browseId)}
            {#if it.type !== "song"}<Card title={it.title} subtitle={it.subtitle} image={it.thumbnail} href={itemHref(it)} round={it.type === "artist"} width={176} />{/if}
          {/each}
        </div>
      {/if}
    </section>
  {/if}
</div>

<style>
  .bar { position: relative; display: flex; align-items: center; gap: 14px; padding: 6px 12px 6px 22px; height: 60px; border-radius: 999px; max-width: 760px; color: var(--muted); transition: box-shadow 0.3s, border-color 0.3s; }
  .bar.focus { border-color: color-mix(in srgb, var(--c1) 60%, transparent); box-shadow: 0 0 0 4px color-mix(in srgb, var(--c1) 18%, transparent); color: var(--text); }
  input { flex: 1; background: none; border: none; outline: none; font-size: 17px; font-weight: 600; user-select: text; }
  input::placeholder { color: var(--faint); }
  .drop { position: absolute; z-index: 10; top: 68px; left: 0; right: 0; border-radius: 22px; padding: 8px; background: rgba(22,22,32,0.96); box-shadow: 0 24px 60px -10px rgba(0,0,0,0.8); }
  .drop button { display: flex; gap: 14px; align-items: center; width: 100%; padding: 11px 16px; border-radius: 14px; font-weight: 600; text-align: left; color: var(--text); } .drop button:hover { background: var(--surface-3); } .drop :global(svg) { color: var(--faint); }
  .chips { display: flex; gap: 8px; margin: 22px 0 6px; }
  .center { text-align: center; padding: 60px; } .hint { display: flex; flex-direction: column; align-items: center; gap: 10px; padding: 90px 0; color: var(--faint); text-align: center; } .hint h2 { color: var(--text); }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, 176px); gap: 28px 24px; padding: 10px; }
</style>
