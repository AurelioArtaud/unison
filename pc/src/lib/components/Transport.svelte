<script lang="ts">
  import { Shuffle, SkipBack, SkipForward, Play, Pause, Repeat, Repeat1, LoaderCircle } from "@lucide/svelte";
  import { player } from "../player.svelte";
  let { size = "md" }: { size?: "md" | "lg" } = $props();
  const s = $derived(size === "lg" ? 1.25 : 1);
</script>

<div class="transport" style="--k:{s}">
  <button class="icon-btn" class:on={player.snap.shuffle} onclick={() => player.cmd({ t: "shuffle", on: !player.snap.shuffle })} aria-label="Aléatoire"><Shuffle size={18} /></button>
  <button class="icon-btn" onclick={() => player.cmd({ t: "previous" })} aria-label="Précédent"><SkipBack size={22} fill="currentColor" /></button>
  <button class="play" onclick={() => player.toggle()} aria-label={player.playing ? "Pause" : "Lecture"} disabled={!player.current}>
    {#if player.loading && player.playing}
      <LoaderCircle size={24} class="spin" />
    {:else if player.playing}
      <Pause size={24} fill="currentColor" />
    {:else}
      <Play size={24} fill="currentColor" style="margin-left:2px" />
    {/if}
  </button>
  <button class="icon-btn" onclick={() => player.cmd({ t: "skip" })} aria-label="Suivant"><SkipForward size={22} fill="currentColor" /></button>
  <button class="icon-btn" class:on={player.snap.repeat !== "OFF"} onclick={() => player.cycleRepeat()} aria-label="Répéter">
    {#if player.snap.repeat === "ONE"}<Repeat1 size={18} />{:else}<Repeat size={18} />{/if}
  </button>
</div>

<style>
  .transport { display: flex; align-items: center; gap: calc(10px * var(--k)); }
  .play { width: calc(52px * var(--k)); height: calc(52px * var(--k)); border-radius: 50%; display: grid; place-items: center; color: #fff;
    background: linear-gradient(135deg, var(--c1), color-mix(in srgb, var(--c1) 50%, var(--c2))); box-shadow: 0 10px 30px -8px var(--c1);
    transition: transform 0.25s var(--ease), box-shadow 0.4s, filter 0.2s; }
  .play:hover { transform: scale(1.07); filter: brightness(1.1); }
  .play:active { transform: scale(0.94); }
  .play:disabled { opacity: 0.4; pointer-events: none; box-shadow: none; }
  :global(.spin) { animation: spin 0.9s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>
