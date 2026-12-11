<script lang="ts">
  import Slider from "./Slider.svelte";
  import { player } from "../player.svelte";
  import { duration } from "../format";
  let pos = $state(0);
  let raf = 0;
  let scrubbing = $state(false);
  let scrub = $state(0);
  const total = $derived(player.current?.durationMs ?? 0);
  $effect(() => {
    const loop = () => { if (!scrubbing) pos = player.position(); raf = requestAnimationFrame(loop); };
    raf = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(raf);
  });
</script>

<div class="progress">
  <span class="time">{duration(scrubbing ? scrub : pos)}</span>
  <Slider value={pos} max={total || 1} oninput={(v) => { scrubbing = true; scrub = v; }} onchange={(v) => { scrubbing = false; player.seek(v); }} />
  <span class="time r">{duration(total)}</span>
</div>

<style>
  .progress { display: flex; align-items: center; gap: 12px; width: 100%; }
  .time { font-size: 12px; font-variant-numeric: tabular-nums; color: var(--muted); width: 40px; }
  .r { text-align: right; }
</style>
