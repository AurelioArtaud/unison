<script lang="ts">
  import { Heart, EllipsisVertical, Play, Check } from "@lucide/svelte";
  import Cover from "./Cover.svelte";
  import { player } from "../player.svelte";
  import { menu } from "../ui.svelte";
  import { selection, type Removal } from "../selection.svelte";
  import { duration } from "../format";
  import type { Track } from "../types";

  let { track, index, onplay, showAlbum = true, showCover = true, extra = [], removal }: {
    track: Track; index?: number; onplay: () => void; showAlbum?: boolean; showCover?: boolean;
    extra?: { label: string; run: () => void; danger?: boolean }[];
    /** Retrait en lot quand plusieurs titres sont sélectionnés. */
    removal?: Removal;
  } = $props();
  const active = $derived(player.current?.id === track.id);
  const fav = $derived(player.isFav(track.id));

  let key = $state(0);
  const selected = $derived(selection.keys.has(key));

  function selectable(el: HTMLElement) {
    const row = selection.register({ el, track: () => track, removal: () => removal });
    key = row.key;
    return { destroy: row.remove };
  }

  /** Tant qu'une sélection est en cours (ou avec Ctrl / Maj), un clic sur la ligne la coche au lieu d'agir. */
  function pick(e: MouseEvent) {
    if (!(selection.count || e.ctrlKey || e.metaKey || e.shiftKey)) return;
    e.preventDefault();
    e.stopPropagation();
    menu.close();
    if (e.shiftKey) selection.extend(key);
    else selection.toggle(key);
  }

  function showMenu(e: MouseEvent) {
    menu.show(e, track, [{ label: selected ? "Désélectionner" : "Sélectionner", run: () => selection.toggle(key) }, ...extra]);
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<div class="row" class:active class:selected role="row" tabindex="-1" aria-selected={selected} use:selectable
  onclickcapture={pick} ondblclick={(e) => !(selection.count || e.ctrlKey || e.metaKey || e.shiftKey) && onplay()} oncontextmenu={showMenu}>
  <button class="lead" onclick={onplay} aria-label="Lire {track.title}">
    {#if selection.count}
      <span class="box">{#if selected}<Check size={13} strokeWidth={3.5} />{/if}</span>
    {:else if active && player.playing}
      <span class="eq"><i></i><i></i><i></i></span>
    {:else}
      <span class="num">{index !== undefined ? index + 1 : ""}</span>
      <span class="play"><Play size={16} fill="currentColor" /></span>
    {/if}
  </button>
  {#if showCover}<Cover src={track.cover} size={44} radius={8} />{/if}
  <div class="titles">
    <div class="t ellipsis">{track.title}{#if track.explicit}<em>E</em>{/if}</div>
    <div class="a ellipsis muted">{track.artist}</div>
  </div>
  {#if showAlbum}<div class="alb ellipsis muted">{track.album}</div>{/if}
  <button class="icon-btn fav" class:on={fav} onclick={() => player.toggleFav(track)} aria-label="Favori"><Heart size={17} fill={fav ? "currentColor" : "none"} /></button>
  <div class="dur muted">{duration(track.durationMs)}</div>
  <button class="icon-btn more" onclick={showMenu} aria-label="Plus"><EllipsisVertical size={18} /></button>
</div>

<style>
  .row { display: flex; align-items: center; gap: 14px; padding: 6px 10px; border-radius: 14px; transition: background 0.18s; }
  .row:hover { background: var(--surface-2); }
  .row.active { background: color-mix(in srgb, var(--c1) 14%, transparent); }
  .row.selected { background: color-mix(in srgb, var(--c1) 28%, transparent); }
  .box { width: 18px; height: 18px; display: grid; place-items: center; border-radius: 6px; border: 2px solid var(--faint); }
  .selected .box { background: var(--c1); border-color: var(--c1); color: #fff; }
  .lead { width: 28px; height: 28px; display: grid; place-items: center; color: var(--muted); position: relative; flex-shrink: 0; }
  .num { font-variant-numeric: tabular-nums; font-size: 13px; }
  .play { position: absolute; opacity: 0; color: var(--text); }
  .row:hover .num { opacity: 0; }
  .row:hover .play { opacity: 1; }
  .titles { flex: 1.6; min-width: 0; }
  .t { font-weight: 650; }
  .active .t { color: var(--c1); }
  .t em { font-style: normal; font-size: 9px; font-weight: 800; background: var(--surface-3); border-radius: 4px; padding: 1px 4px; margin-left: 7px; vertical-align: 2px; color: var(--muted); }
  .a { font-size: 13px; }
  .alb { flex: 1; min-width: 0; font-size: 13px; }
  .dur { width: 44px; text-align: right; font-variant-numeric: tabular-nums; font-size: 13px; }
  .fav { opacity: 0; } .row:hover .fav, .fav.on { opacity: 1; }
  .more { opacity: 0; } .row:hover .more { opacity: 1; }
  .eq { display: flex; gap: 2px; align-items: end; height: 14px; }
  .eq i { width: 3px; background: var(--c1); border-radius: 2px; animation: eq 0.9s ease-in-out infinite; height: 100%; transform-origin: bottom; }
  .eq i:nth-child(2) { animation-delay: -0.3s; } .eq i:nth-child(3) { animation-delay: -0.6s; }
  @keyframes eq { 0%, 100% { transform: scaleY(0.3); } 50% { transform: scaleY(1); } }
  @media (max-width: 900px) { .alb { display: none; } }
</style>
