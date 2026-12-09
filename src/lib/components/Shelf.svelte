<script lang="ts">
  import { ChevronLeft, ChevronRight } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  let { title, more, children }: { title: string; more?: { href: string; label?: string }; children: Snippet } = $props();
  let scroller: HTMLDivElement;
  let atStart = $state(true);
  let atEnd = $state(false);
  function update() {
    atStart = scroller.scrollLeft < 8;
    atEnd = scroller.scrollLeft + scroller.clientWidth >= scroller.scrollWidth - 8;
  }
  function go(dir: number) { scroller.scrollBy({ left: dir * scroller.clientWidth * 0.8, behavior: "smooth" }); }
  $effect(() => { update(); });
</script>

<section class="section">
  <div class="section-head">
    <h2>{title}</h2>
    <div class="ctrl">
      {#if more}<a class="more muted" href={more.href}>{more.label ?? "Tout voir"}</a>{/if}
      <button class="icon-btn" disabled={atStart} onclick={() => go(-1)} aria-label="Précédent"><ChevronLeft size={20} /></button>
      <button class="icon-btn" disabled={atEnd} onclick={() => go(1)} aria-label="Suivant"><ChevronRight size={20} /></button>
    </div>
  </div>
  <div class="scroller" bind:this={scroller} onscroll={update}>{@render children()}</div>
</section>

<style>
  .ctrl { display: flex; align-items: center; gap: 4px; }
  .more { font-size: 13px; font-weight: 650; margin-right: 8px; } .more:hover { color: var(--text); }
  .icon-btn:disabled { opacity: 0.25; pointer-events: none; }
  .scroller { display: flex; gap: 22px; overflow-x: auto; scroll-snap-type: x proximity; padding: 12px 10px 18px; margin: -12px -10px -18px; scrollbar-width: none; }
  .scroller::-webkit-scrollbar { display: none; }
  .scroller > :global(*) { scroll-snap-align: start; }
</style>
