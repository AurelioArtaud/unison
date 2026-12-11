<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import Sidebar from "$lib/components/Sidebar.svelte";
  import PlayerBar from "$lib/components/PlayerBar.svelte";
  import NowPlaying from "$lib/components/NowPlaying.svelte";
  import ContextMenu from "$lib/components/ContextMenu.svelte";
  import SelectionBar from "$lib/components/SelectionBar.svelte";
  import Toasts from "$lib/components/Toasts.svelte";
  import ResumeBanner from "$lib/components/ResumeBanner.svelte";
  import UpdateBanner from "$lib/components/UpdateBanner.svelte";
  import { player } from "$lib/player.svelte";
  import { navigating } from "$app/state";

  let { children } = $props();
  onMount(() => { player.init(); });

  function key(e: KeyboardEvent) {
    const el = e.target as HTMLElement;
    if (el.tagName === "INPUT" || el.tagName === "TEXTAREA") return;
    if (e.code === "Space") { e.preventDefault(); player.toggle(); }
    else if (e.key === "ArrowRight" && e.ctrlKey) player.cmd({ t: "skip" });
    else if (e.key === "ArrowLeft" && e.ctrlKey) player.cmd({ t: "previous" });
  }
</script>

<svelte:window onkeydown={key} />

<div class="ambient"></div>
<Sidebar />
<main>
  {#key navigating.to?.url.pathname ?? ""}
    <div class="view">{@render children()}</div>
  {/key}
</main>
<div class="fade"></div>
<ResumeBanner />
<PlayerBar />
<NowPlaying />
<ContextMenu />
<SelectionBar />
<Toasts />
<UpdateBanner />

<style>
  .ambient { position: fixed; inset: 0; z-index: 0; pointer-events: none;
    background: radial-gradient(60vw 50vh at 85% -10%, color-mix(in srgb, var(--c1) 26%, transparent), transparent 70%),
                radial-gradient(50vw 45vh at 10% 110%, color-mix(in srgb, var(--c2) 18%, transparent), transparent 70%); }
  main { position: relative; z-index: 1; margin-left: calc(var(--sidebar) + 4px); height: 100vh; overflow-y: auto; scroll-behavior: smooth; }
  .fade { position: fixed; z-index: 25; left: 0; right: 0; bottom: 0; height: 120px; pointer-events: none; background: linear-gradient(transparent, color-mix(in srgb, var(--bg) 92%, transparent) 70%); }
  .view { animation: fade-up 0.45s var(--ease) both; }
</style>
