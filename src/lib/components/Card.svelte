<script lang="ts">
  import { Play } from "@lucide/svelte";
  import Cover from "./Cover.svelte";
  let { title, subtitle = "", image = "", href, round = false, onplay, onclick, width = 176 }: {
    title: string; subtitle?: string; image?: string; href?: string; round?: boolean; onplay?: () => void; onclick?: () => void; width?: number;
  } = $props();
</script>

<a class="card" {href} style="width:{width}px" onclick={(e) => { if (!href) { e.preventDefault(); onclick?.(); } }}>
  <div class="art">
    <Cover src={image} size="100%" radius={round ? 999 : 16} round={round} />
    {#if onplay}
      <button class="go" aria-label="Lire" onclick={(e) => { e.preventDefault(); e.stopPropagation(); onplay?.(); }}><Play size={20} fill="currentColor" /></button>
    {/if}
  </div>
  <div class="t ellipsis" class:center={round}>{title}</div>
  {#if subtitle}<div class="s clamp2 muted" class:center={round}>{subtitle}</div>{/if}
</a>

<style>
  .card { display: block; flex-shrink: 0; padding: 10px; margin: -10px; border-radius: 22px; transition: background 0.25s; }
  .card:hover { background: var(--surface); }
  .art { position: relative; width: 100%; aspect-ratio: 1; margin-bottom: 12px; }
  .art :global(.cover) { box-shadow: 0 14px 30px -14px rgba(0,0,0,0.7); transition: transform 0.4s var(--ease); }
  .card:hover .art :global(.cover) { transform: translateY(-3px); }
  .go { position: absolute; right: 10px; bottom: 10px; width: 46px; height: 46px; border-radius: 50%; display: grid; place-items: center; color: #fff;
    background: linear-gradient(135deg, var(--c1), var(--c2)); box-shadow: 0 10px 24px -6px var(--c1); opacity: 0; transform: translateY(8px) scale(0.9); transition: all 0.3s var(--ease); }
  .card:hover .go { opacity: 1; transform: none; }
  .go:hover { transform: scale(1.08) !important; }
  .t { font-weight: 650; } .s { font-size: 13px; margin-top: 2px; } .center { text-align: center; }
</style>
