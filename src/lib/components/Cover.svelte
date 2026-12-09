<script lang="ts">
  let { src, size = 56, radius = 12, round = false, alt = "" }: { src?: string; size?: number | string; radius?: number; round?: boolean; alt?: string } = $props();
  let loaded = $state(false);
  let failed = $state(false);
  $effect(() => { src; loaded = false; failed = false; });
  const px = $derived(typeof size === "number" ? `${size}px` : size);
</script>

<div class="cover" style="width:{px};height:{px};border-radius:{round ? '50%' : radius + 'px'}">
  {#if src && !failed}
    <img {src} {alt} loading="lazy" draggable="false" class:loaded onload={() => (loaded = true)} onerror={() => (failed = true)} />
  {:else}
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" class="ph"><path d="M9 18V5l12-2v13" /><circle cx="6" cy="18" r="3" /><circle cx="18" cy="16" r="3" /></svg>
  {/if}
</div>

<style>
  .cover { position: relative; flex-shrink: 0; overflow: hidden; background: linear-gradient(135deg, rgba(255,255,255,0.08), rgba(255,255,255,0.02)); display: grid; place-items: center; }
  img { width: 100%; height: 100%; object-fit: cover; opacity: 0; transition: opacity 0.4s ease; }
  img.loaded { opacity: 1; }
  .ph { position: absolute; width: 38%; height: 38%; color: var(--faint); }
</style>
