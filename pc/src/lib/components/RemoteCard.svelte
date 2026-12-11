<script lang="ts">
  import { SkipBack, SkipForward, Play, Pause } from "@lucide/svelte";
  import * as api from "$lib/api";
  import Cover from "$lib/components/Cover.svelte";
  import Slider from "$lib/components/Slider.svelte";
  import { duration } from "$lib/format";

  let { device }: { device: api.RemoteDevice & { track: NonNullable<api.RemoteDevice["track"]> } } = $props();
  let scrub = $state<number | null>(null);

  const send = (action: api.RemoteAction) => api.remoteSend(device.id, action);
  const listenHere = () => api.resumePlay({ device: device.id, track: device.track, positionMs: device.positionMs });
</script>

<div class="remote glass">
  <div class="head">
    <Cover src={device.track.cover} size="46px" radius={12} />
    <div class="text">
      <div class="muted small">{device.playing ? "En cours" : "En pause"} sur ton {device.name}</div>
      <div class="title">{device.track.title} <span class="muted">· {device.track.artist}</span></div>
    </div>
  </div>
  <div class="progress">
    <span class="time">{duration(scrub ?? device.positionMs)}</span>
    <Slider value={device.positionMs} max={device.track.durationMs || 1} oninput={(v) => (scrub = v)}
      onchange={(v) => { scrub = null; send({ action: "seek", positionMs: Math.round(v) }); }} />
    <span class="time r">{duration(device.track.durationMs)}</span>
  </div>
  <div class="buttons">
    <button class="icon-btn" aria-label="Précédent" onclick={() => send({ action: "previous" })}><SkipBack size={20} fill="currentColor" /></button>
    <button class="icon-btn" aria-label={device.playing ? "Pause" : "Lecture"} onclick={() => send({ action: device.playing ? "pause" : "play" })}>
      {#if device.playing}<Pause size={22} fill="currentColor" />{:else}<Play size={22} fill="currentColor" />{/if}
    </button>
    <button class="icon-btn" aria-label="Suivant" onclick={() => send({ action: "next" })}><SkipForward size={20} fill="currentColor" /></button>
    <!-- A file on the other device's disk cannot be played here; it can still be controlled. -->
    {#if !device.track?.id.startsWith("local:")}<button class="btn primary" onclick={listenHere}>Écouter ici</button>{/if}
  </div>
</div>

<style>
  .remote { position: fixed; z-index: 31; right: 16px; bottom: calc(var(--player-h) + 28px); width: min(380px, calc(100vw - var(--sidebar) - 40px)); display: flex; flex-direction: column; gap: 10px; padding: 12px; border-radius: 20px; }
  .head { display: flex; align-items: center; gap: 12px; }
  .text { min-width: 0; flex: 1; }
  .small { font-size: 12px; }
  .title { font-weight: 650; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .progress { display: flex; align-items: center; gap: 10px; }
  .time { font-size: 12px; font-variant-numeric: tabular-nums; color: var(--muted); width: 36px; }
  .r { text-align: right; }
  .buttons { display: flex; align-items: center; gap: 8px; }
  .buttons .btn { margin-left: auto; }
</style>
