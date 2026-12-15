<script lang="ts">
  import { Heart, Volume2, VolumeX, Volume1, ChevronUp, ListMusic, Mic2 } from "@lucide/svelte";
  import Cover from "./Cover.svelte";
  import Transport from "./Transport.svelte";
  import Progress from "./Progress.svelte";
  import Slider from "./Slider.svelte";
  import DevicePicker from "./DevicePicker.svelte";
  import SleepButton from "./SleepButton.svelte";
  import { player } from "../player.svelte";
  const t = $derived(player.current);
  const fav = $derived(t ? player.isFav(t.id) : false);
  let lastVol = 1;
  function mute() { if (player.volume > 0) { lastVol = player.volume; player.setVolume(0); } else player.setVolume(lastVol || 1); }
</script>

<div class="bar glass" class:idle={!t}>
  <button class="now" onclick={() => (player.nowPlayingOpen = true)} disabled={!t}>
    <Cover src={t?.cover} size={60} radius={12} />
    <div class="meta">
      <div class="title ellipsis">{t?.title ?? "Rien en lecture"}</div>
      <div class="artist ellipsis muted">{t?.artist ?? "Choisis un titre pour commencer"}</div>
    </div>
  </button>
  {#if t}
    <button class="icon-btn" class:on={fav} onclick={() => player.toggleFav(t)} aria-label="Favori"><Heart size={19} fill={fav ? "currentColor" : "none"} /></button>
  {/if}

  <div class="center">
    <Transport />
    <Progress />
  </div>

  <div class="right">
    <DevicePicker />
    <button class="icon-btn" onclick={() => { player.panel = "lyrics"; player.nowPlayingOpen = true; }} aria-label="Paroles" disabled={!t}><Mic2 size={18} /></button>
    <button class="icon-btn" onclick={() => { player.panel = "queue"; player.nowPlayingOpen = true; }} aria-label="File d'attente" disabled={!t}><ListMusic size={18} /></button>
    <SleepButton />
    <button class="icon-btn" onclick={mute} aria-label="Volume">
      {#if player.volume === 0}<VolumeX size={18} />{:else if player.volume < 0.5}<Volume1 size={18} />{:else}<Volume2 size={18} />{/if}
    </button>
    <div class="vol"><Slider value={player.volume} max={1} live oninput={(v) => player.setVolume(v)} /></div>
    <button class="icon-btn" onclick={() => (player.nowPlayingOpen = true)} aria-label="Agrandir" disabled={!t}><ChevronUp size={20} /></button>
  </div>
</div>

<style>
  .bar { position: fixed; z-index: 30; left: calc(var(--sidebar) + 4px); right: 16px; bottom: 14px; height: var(--player-h); border-radius: 26px; display: grid; grid-template-columns: minmax(200px, 1fr) auto minmax(260px, 1fr) minmax(0, 0);
    display: flex; align-items: center; gap: 14px; padding: 0 20px 0 14px; box-shadow: 0 20px 60px -20px rgba(0,0,0,0.8), inset 0 1px 0 rgba(255,255,255,0.06); background: linear-gradient(135deg, color-mix(in srgb, var(--c1) 10%, rgba(255,255,255,0.05)), rgba(255,255,255,0.03)); transition: background 1.2s; }
  .now { display: flex; align-items: center; gap: 14px; width: 28%; min-width: 0; text-align: left; border-radius: 16px; padding: 4px; }
  .now:disabled { cursor: default; }
  .now :global(.cover) { box-shadow: 0 8px 24px -8px rgba(0,0,0,0.7); }
  .meta { min-width: 0; } .title { font-weight: 700; } .artist { font-size: 13px; }
  .center { flex: 1; display: flex; flex-direction: column; align-items: center; gap: 2px; min-width: 0; max-width: 640px; margin: 0 auto; }
  .right { display: flex; align-items: center; gap: 2px; width: 28%; justify-content: flex-end; }
  .vol { width: 96px; }
  .idle .center { opacity: 0.5; }
  @media (max-width: 1000px) { .vol { display: none; } .now { width: 34%; } }
</style>
