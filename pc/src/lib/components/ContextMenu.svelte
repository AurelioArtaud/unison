<script lang="ts">
  import { ListStart, ListPlus, Heart, ListMusic, Link, Plus, ChevronRight, Play, Download } from "@lucide/svelte";
  import * as api from "../api";
  import { menu } from "../ui.svelte";
  import { player } from "../player.svelte";

  let el: HTMLDivElement | undefined = $state();
  const pos = $derived.by(() => {
    const w = 250, h = 60 + 44 * (6 + menu.extra.length);
    return { x: Math.min(menu.x, window.innerWidth - w - 12), y: Math.min(menu.y, window.innerHeight - h - 12) };
  });
  const fav = $derived(menu.track ? player.isFav(menu.track.id) : false);
  function run(f: () => void) { f(); menu.close(); }
</script>

<svelte:window onclick={() => menu.close()} onkeydown={(e) => e.key === "Escape" && menu.close()} oncontextmenu={() => menu.open && menu.close()} />

{#if menu.open && menu.track}
  {@const t = menu.track}
  <div class="menu glass" bind:this={el} style="left:{pos.x}px;top:{pos.y}px" onclick={(e) => e.stopPropagation()} role="menu" tabindex="-1" onkeydown={() => {}}>
    <button onclick={() => run(() => player.play([t]))}><Play size={17} />Lire maintenant</button>
    <button onclick={() => run(() => player.addNext(t))}><ListStart size={17} />Lire ensuite</button>
    <button onclick={() => run(() => player.addToQueue(t))}><ListPlus size={17} />Ajouter à la file</button>
    <button onclick={() => run(() => player.toggleFav(t))}><Heart size={17} fill={fav ? "currentColor" : "none"} />{fav ? "Retirer des favoris" : "Ajouter aux favoris"}</button>
    <div class="sep"></div>
    <button class="has-sub" onclick={() => (menu.sub = !menu.sub)}><ListMusic size={17} />Ajouter à une playlist<ChevronRight size={16} class="chev" /></button>
    {#if menu.sub}
      <div class="sub">
        <button onclick={() => menu.newPlaylist()}><Plus size={16} />Nouvelle playlist</button>
        {#each menu.playlists as p (p.pid)}
          <button onclick={() => menu.addToPlaylist(p.pid)}>{p.name}<span class="muted">{p.count}</span></button>
        {/each}
      </div>
    {/if}
    <button onclick={() => run(() => { api.downloadTracks([t]); player.toast("Téléchargement lancé"); })}><Download size={17} />Télécharger</button>
    <button onclick={() => menu.copyLink()}><Link size={17} />Copier le lien</button>
    {#if menu.extra.length}<div class="sep"></div>{/if}
    {#each menu.extra as x}
      <button class:danger={x.danger} onclick={() => run(x.run)}>{x.label}</button>
    {/each}
  </div>
{/if}

<style>
  .menu { position: fixed; z-index: 100; width: 250px; padding: 6px; border-radius: 16px; box-shadow: 0 24px 60px -10px rgba(0,0,0,0.8); background: rgba(24,24,34,0.92); animation: pop 0.16s var(--ease); transform-origin: top left; }
  @keyframes pop { from { opacity: 0; transform: scale(0.95) translateY(-4px); } }
  button { display: flex; align-items: center; gap: 11px; width: 100%; padding: 10px 12px; border-radius: 10px; font-weight: 600; text-align: left; transition: background 0.12s; }
  button:hover { background: var(--surface-3); }
  button :global(svg) { color: var(--muted); flex-shrink: 0; }
  .has-sub :global(.chev) { margin-left: auto; }
  .sub { margin: 2px 0 4px 14px; padding-left: 8px; border-left: 1px solid var(--line); max-height: 200px; overflow: auto; }
  .sub button span { margin-left: auto; font-size: 12px; }
  .sep { height: 1px; background: var(--line); margin: 5px 6px; }
  .danger { color: #ff7a8a; }
</style>
