<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { X, Heart, ListMusic, Trophy } from "@lucide/svelte";
  import * as api from "$lib/api";
  import * as blind from "$lib/blind";
  import { player } from "$lib/player.svelte";
  import Cover from "$lib/components/Cover.svelte";
  import { plural } from "$lib/format";
  import type { Track, UiEvent } from "$lib/types";

  /** Temps laissé à un extrait pour démarrer avant de passer au suivant. */
  const LOAD_TIMEOUT_MS = 20_000;

  let sources = $state<{ name: string; favorite: boolean; tracks: Track[] }[] | null>(null);
  let picked = $state(0);
  let count = $state(10);
  let seconds = $state(20);

  let phase = $state<"setup" | "loading" | "guess" | "reveal" | "done">("setup");
  let rounds = $state<blind.Round[]>([]);
  let at = $state(0);
  let chosen = $state<number | null>(null);
  let results = $state<blind.Result[]>([]);
  let left = $state(0);

  let uid = "";
  let startedAt = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let ticker: ReturnType<typeof setInterval> | undefined;
  let unlisten: (() => void) | undefined;

  const round = $derived(rounds[at]);
  const total = $derived(blind.summary(results));
  const source = $derived(sources?.[picked]);
  const playable = $derived(source ? blind.pool(source.tracks).length : 0);

  onMount(async () => {
    // Une partie restée ouverte (page rechargée) est refermée.
    await invoke("blind_end").catch(() => {});
    unlisten = await listen<UiEvent>("unison", (e) => {
      const ev = e.payload;
      // Le chronomètre part quand on entend vraiment l'extrait.
      if (phase === "loading" && ev.type === "position" && ev.uid === uid && !ev.loading) guess();
    });
    try {
      const [favorites, lists] = await Promise.all([api.favorites(), api.playlists()]);
      const playlists = await Promise.all(lists.map(async (p) => ({ name: p.name, favorite: false, tracks: (await api.playlistTracks(p.pid)).map((r) => r.track) })));
      sources = [{ name: "Favoris", favorite: true, tracks: favorites }, ...playlists];
      picked = Math.max(0, sources.findIndex((s) => blind.pool(s.tracks).length >= blind.MIN_TRACKS));
    } catch (e) {
      player.toast(String(e));
      sources = [];
    }
  });

  onDestroy(() => {
    stopTimers();
    unlisten?.();
    invoke("blind_end").catch(() => {});
  });

  function stopTimers() {
    clearTimeout(timer);
    clearInterval(ticker);
  }

  async function start() {
    const next = blind.rounds(source!.tracks, count, seconds * 1000);
    if (!next.length) return;
    try { await invoke("blind_start"); }
    catch (e) { player.toast(String(e)); return; }
    rounds = next;
    results = [];
    play(0);
  }

  async function play(i: number) {
    stopTimers();
    at = i;
    chosen = null;
    phase = "loading";
    uid = "";
    try { uid = await invoke<string>("blind_clip", { track: rounds[i].track, offsetMs: rounds[i].offsetMs }); }
    catch (e) { player.toast(String(e)); return quit(); }
    timer = setTimeout(() => {
      player.toast("Extrait illisible, manche sautée");
      advance();
    }, LOAD_TIMEOUT_MS);
  }

  function guess() {
    stopTimers();
    phase = "guess";
    startedAt = performance.now();
    left = seconds * 1000;
    ticker = setInterval(() => (left = Math.max(0, seconds * 1000 - (performance.now() - startedAt))), 100);
    timer = setTimeout(() => reveal(null), seconds * 1000);
  }

  function reveal(choice: number | null) {
    if (phase !== "guess") return;
    stopTimers();
    chosen = choice;
    const elapsedMs = performance.now() - startedAt;
    const ok = choice === round.correct;
    results = [...results, { ok, elapsedMs, points: ok ? blind.points(elapsedMs, seconds * 1000) : 0 }];
    phase = "reveal";
    // La musique continue pendant la révélation.
    timer = setTimeout(advance, blind.REVEAL_MS);
  }

  function advance() {
    stopTimers();
    if (at + 1 < rounds.length) play(at + 1);
    else {
      phase = "done";
      invoke("blind_end");
    }
  }

  function quit() {
    stopTimers();
    phase = "setup";
    invoke("blind_end");
  }

  function key(e: KeyboardEvent) {
    if (phase === "setup") return;
    if (e.key === "Escape") quit();
    else if (phase === "guess" && ["1", "2", "3", "4"].includes(e.key) && Number(e.key) <= round.choices.length) reveal(Number(e.key) - 1);
  }

  /** Les pages sont dans un conteneur animé, qui bornerait le plein écran : on remonte le jeu à côté de lui. */
  function fullscreen(el: HTMLElement) {
    document.querySelector("main")?.parentElement?.appendChild(el);
    return { destroy: () => el.remove() };
  }
</script>

<svelte:window onkeydown={key} />

<div class="page">
  <div class="page-head"><h1>Blind test</h1></div>

  {#if sources}
    <p class="muted">Devine le titre à partir d'un extrait. Plus tu réponds vite, plus tu marques.</p>
    <h3>Sur quoi ?</h3>
    <div class="sources">
      {#each sources as s, i}
        <button class="source" class:on={picked === i} onclick={() => (picked = i)} disabled={blind.pool(s.tracks).length < blind.MIN_TRACKS}>
          {#if s.favorite}<Heart size={19} />{:else}<ListMusic size={19} />{/if}
          <span class="ellipsis">{s.name}</span>
          <small>{plural(blind.pool(s.tracks).length, "titre", "titres")}</small>
        </button>
      {/each}
    </div>
    {#if playable >= blind.MIN_TRACKS}
      <h3>Nombre de manches</h3>
      <div class="chips">{#each [5, 10, 15, 20] as n}<button class="chip" class:active={count === n} onclick={() => (count = n)}>{n}</button>{/each}</div>
      <h3>Durée d'un extrait</h3>
      <div class="chips">{#each [10, 20, 30] as n}<button class="chip" class:active={seconds === n} onclick={() => (seconds = n)}>{n} s</button>{/each}</div>
      <button class="btn primary start" onclick={start}><Trophy size={18} />Lancer ({plural(Math.min(count, playable), "manche", "manches")})</button>
    {:else}
      <p class="muted">Il faut au moins {blind.MIN_TRACKS} titres dans tes favoris ou dans une playlist.</p>
    {/if}
  {/if}
</div>

<div>
  {#if phase !== "setup"}
    <div class="game" use:fullscreen>
      <header>
        {#if phase !== "done"}<span>Manche {at + 1} / {rounds.length}</span><b>{total.points} points</b>{:else}<span></span>{/if}
        <button class="icon-btn" onclick={quit} aria-label="Quitter le blind test"><X size={22} /></button>
      </header>

      <div class="body">
        {#if phase === "loading"}
          <h2>Écoute bien…</h2>
          <p class="muted">Chargement de l'extrait</p>
        {:else if phase === "guess"}
          <div class="count">{Math.ceil(left / 1000)}</div>
          <div class="time"><i style="width:{(left / (seconds * 1000)) * 100}%"></i></div>
          <h2>Quel est ce titre ?</h2>
          <div class="choices">
            {#each round.choices as c, i}<button onclick={() => reveal(i)}><kbd>{i + 1}</kbd>{c}</button>{/each}
          </div>
        {:else if phase === "reveal"}
          {@const r = results[results.length - 1]}
          <Cover src={round.track.cover} size={200} radius={20} />
          <h2>{round.track.title}</h2>
          <p class="muted">{round.track.artist}</p>
          <p class="verdict" class:ok={r.ok}>{r.ok ? `Bien joué ! +${r.points} points` : chosen === null ? "Temps écoulé" : `Raté : ${round.choices[chosen]}`}</p>
          <button class="btn primary" onclick={advance}>{at + 1 < rounds.length ? "Manche suivante" : "Voir le score"}</button>
        {:else}
          <Trophy size={54} />
          <div class="count">{total.points}</div>
          <h2>{total.correct} / {total.total} bonnes réponses</h2>
          <p class="muted">
            Meilleure série : {total.bestStreak}{#if total.averageMs !== null}{" · "}réponse en {(total.averageMs / 1000).toFixed(1)} s en moyenne{/if}
          </p>
          <div class="row"><button class="btn primary" onclick={start}>Rejouer</button><button class="btn" onclick={quit}>Terminer</button></div>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  h3 { margin: 22px 0 10px; }
  .sources { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: 10px; }
  .source { display: flex; align-items: center; gap: 10px; padding: 14px 16px; border-radius: 16px; background: var(--surface); border: 2px solid transparent; font-weight: 700; text-align: left; }
  .source.on { border-color: var(--c1); background: var(--surface-2); }
  .source:disabled { opacity: 0.4; cursor: default; }
  .source span { flex: 1; min-width: 0; } .source small { color: var(--muted); font-weight: 500; }
  .chips { display: flex; gap: 8px; }
  .start { margin-top: 28px; }
  .game { position: fixed; inset: 0; z-index: 60; display: flex; flex-direction: column; background: radial-gradient(120% 100% at 50% 0%, #3b2393, #0b0b14 70%); }
  header { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 18px 26px; }
  .body { flex: 1; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; align-items: center; justify-content: safe center; gap: 14px; padding: 20px; text-align: center; }
  .count { font-size: 72px; font-weight: 800; line-height: 1; font-variant-numeric: tabular-nums; }
  .time { width: min(560px, 100%); height: 8px; border-radius: 8px; background: var(--surface-2); overflow: hidden; }
  .time i { display: block; height: 100%; background: linear-gradient(90deg, var(--c2), var(--c1)); transition: width 0.1s linear; }
  .choices { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; width: min(720px, 100%); }
  .choices button { display: flex; align-items: center; gap: 12px; padding: 18px; border-radius: 18px; background: var(--surface-2); font-weight: 700; text-align: left; transition: background 0.15s; }
  .choices button:hover { background: var(--surface-3); }
  kbd { font: inherit; font-size: 12px; opacity: 0.6; border: 1px solid var(--line); border-radius: 6px; padding: 1px 7px; }
  .verdict { font-size: 18px; font-weight: 750; color: #ff7a8a; } .verdict.ok { color: #3ecf8e; }
  .row { display: flex; gap: 10px; }
</style>
