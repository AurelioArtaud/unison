<script lang="ts">
  let { value = 0, max = 1, onchange, oninput, height = 4, live = false }: {
    value?: number; max?: number; onchange?: (v: number) => void; oninput?: (v: number) => void; height?: number; live?: boolean;
  } = $props();
  let el: HTMLDivElement;
  let dragging = $state(false);
  let drag = $state(0);
  const shown = $derived(dragging ? drag : value);
  const pct = $derived(max > 0 ? Math.min(100, Math.max(0, (shown / max) * 100)) : 0);

  function at(e: PointerEvent) {
    const r = el.getBoundingClientRect();
    return Math.min(max, Math.max(0, ((e.clientX - r.left) / r.width) * max));
  }
  function down(e: PointerEvent) {
    dragging = true;
    drag = at(e);
    el.setPointerCapture(e.pointerId);
    oninput?.(drag);
    if (live) onchange?.(drag);
  }
  function move(e: PointerEvent) {
    if (!dragging) return;
    drag = at(e);
    oninput?.(drag);
    if (live) onchange?.(drag);
  }
  function up(e: PointerEvent) {
    if (!dragging) return;
    dragging = false;
    if (!live) onchange?.(at(e));
  }
</script>

<div class="slider" class:dragging bind:this={el} style="--h:{height}px;--p:{pct}%" onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up} role="slider" tabindex="0" aria-valuenow={shown} aria-valuemax={max}>
  <div class="track"><div class="fill"></div></div>
  <div class="thumb"></div>
</div>

<style>
  .slider { position: relative; height: 18px; display: flex; align-items: center; cursor: pointer; touch-action: none; flex: 1; }
  .track { width: 100%; height: var(--h); border-radius: 999px; background: rgba(255,255,255,0.14); overflow: hidden; transition: height 0.15s; }
  .slider:hover .track, .dragging .track { height: calc(var(--h) + 2px); }
  .fill { height: 100%; width: var(--p); background: linear-gradient(90deg, var(--c1), var(--c2)); border-radius: inherit; }
  .thumb { position: absolute; left: var(--p); top: 50%; width: 12px; height: 12px; border-radius: 50%; background: #fff; transform: translate(-50%, -50%) scale(0); box-shadow: 0 2px 8px rgba(0,0,0,0.4); transition: transform 0.15s var(--ease); }
  .slider:hover .thumb, .dragging .thumb { transform: translate(-50%, -50%) scale(1); }
</style>
