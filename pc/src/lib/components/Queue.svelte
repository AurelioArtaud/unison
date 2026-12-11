<script lang="ts">
  import { X, GripVertical, Trash2, Sparkles } from "@lucide/svelte";
  import Cover from "./Cover.svelte";
  import { player } from "../player.svelte";
  import { duration } from "../format";
  import { menu } from "../ui.svelte";

  let dragUid = $state<string | null>(null);
  let overIdx = $state<number | null>(null);
  const q = $derived(player.snap.queue);
  const cur = $derived(player.snap.anchor.item);
  const total = $derived(q.reduce((a, i) => a + i.track.durationMs, 0));

  function drop() {
    if (dragUid !== null && overIdx !== null) player.cmd({ t: "move", uid: dragUid, toIndex: overIdx });
    dragUid = null; overIdx = null;
  }
</script>

<div class="queue">
  {#if cur}
    <h3 class="label">En cours</h3>
    <div class="item now">
      <Cover src={cur.track.cover} size={46} radius={10} />
      <div class="info"><div class="t ellipsis">{cur.track.title}</div><div class="a ellipsis muted">{cur.track.artist}</div></div>
      <span class="eq"><i></i><i></i><i></i></span>
    </div>
  {/if}

  <div class="head">
    <h3 class="label">À suivre{#if q.length} <span class="muted">· {q.length} · {duration(total)}</span>{/if}</h3>
    {#if q.length}<button class="clear" onclick={() => player.cmd({ t: "clear" })}><Trash2 size={14} />Vider</button>{/if}
  </div>

  <div class="list" role="list" ondragover={(e) => e.preventDefault()}>
    {#each q as item, i (item.uid)}
      <div class="item" class:over={overIdx === i && dragUid !== item.uid} class:dragging={dragUid === item.uid} role="listitem" draggable="true"
        ondragstart={() => (dragUid = item.uid)} ondragover={(e) => { e.preventDefault(); overIdx = i; }} ondrop={drop} ondragend={() => { dragUid = null; overIdx = null; }}
        ondblclick={() => player.cmd({ t: "playNow", uid: item.uid })} oncontextmenu={(e) => menu.show(e, item.track)}>
        <span class="grip"><GripVertical size={16} /></span>
        <button class="main" onclick={() => player.cmd({ t: "playNow", uid: item.uid })}>
          <Cover src={item.track.cover} size={42} radius={9} />
          <div class="info">
            <div class="t ellipsis">{item.track.title}</div>
            <div class="a ellipsis muted">{#if item.addedBy === "auto"}<Sparkles size={11} style="vertical-align:-1px" /> {/if}{item.track.artist}</div>
          </div>
        </button>
        <span class="d muted">{duration(item.track.durationMs)}</span>
        <button class="icon-btn rm" onclick={() => player.cmd({ t: "remove", uid: item.uid })} aria-label="Retirer"><X size={16} /></button>
      </div>
    {:else}
      <div class="empty muted">La file est vide.{#if player.snap.autoplay} La radio la remplira automatiquement.{/if}</div>
    {/each}
  </div>

  <label class="auto">
    <input type="checkbox" checked={player.snap.autoplay} onchange={(e) => player.cmd({ t: "autoplay", on: e.currentTarget.checked })} />
    <span class="sw"></span>
    <span><b>Radio automatique</b><br /><span class="muted">Prolonge la file avec des titres proches</span></span>
  </label>
</div>

<style>
  .queue { height: 100%; overflow-y: auto; padding: 0 6px 20px; scrollbar-width: thin; }
  .label { font-size: 12px; text-transform: uppercase; letter-spacing: 0.1em; color: var(--faint); font-weight: 750; margin: 6px 4px 10px; }
  .label .muted { text-transform: none; letter-spacing: 0; font-weight: 600; }
  .head { display: flex; align-items: center; justify-content: space-between; margin-top: 20px; }
  .clear { display: flex; gap: 6px; align-items: center; font-size: 12px; font-weight: 650; color: var(--muted); padding: 5px 10px; border-radius: 999px; } .clear:hover { background: var(--surface-2); color: var(--text); }
  .item { display: flex; align-items: center; gap: 8px; padding: 5px 8px 5px 2px; border-radius: 14px; position: relative; transition: background 0.15s; }
  .item:hover { background: var(--surface-2); }
  .item.now { background: color-mix(in srgb, var(--c1) 16%, transparent); padding: 8px 12px; gap: 14px; }
  .item.dragging { opacity: 0.35; }
  .item.over::before { content: ""; position: absolute; left: 8px; right: 8px; top: -2px; height: 3px; border-radius: 3px; background: var(--c1); }
  .grip { color: var(--faint); cursor: grab; opacity: 0; width: 20px; display: grid; place-items: center; } .item:hover .grip { opacity: 1; }
  .main { display: flex; align-items: center; gap: 12px; flex: 1; min-width: 0; text-align: left; }
  .info { flex: 1; min-width: 0; } .t { font-weight: 650; } .a { font-size: 13px; }
  .d { font-size: 12px; font-variant-numeric: tabular-nums; } .rm { opacity: 0; width: 30px; height: 30px; } .item:hover .rm { opacity: 1; }
  .empty { padding: 24px 12px; text-align: center; }
  .auto { display: flex; gap: 14px; align-items: center; margin-top: 18px; padding: 14px; border-radius: 16px; background: var(--surface); border: 1px solid var(--line); cursor: pointer; font-size: 13px; }
  .auto input { display: none; }
  .sw { width: 40px; height: 24px; border-radius: 999px; background: var(--surface-3); position: relative; flex-shrink: 0; transition: background 0.25s; }
  .sw::after { content: ""; position: absolute; top: 3px; left: 3px; width: 18px; height: 18px; border-radius: 50%; background: #fff; transition: transform 0.3s var(--ease); }
  input:checked + .sw { background: var(--c1); } input:checked + .sw::after { transform: translateX(16px); }
  .eq { display: flex; gap: 2px; align-items: end; height: 14px; } .eq i { width: 3px; height: 100%; background: var(--c1); border-radius: 2px; animation: eq 0.9s ease-in-out infinite; transform-origin: bottom; } .eq i:nth-child(2) { animation-delay: -0.3s; } .eq i:nth-child(3) { animation-delay: -0.6s; }
  @keyframes eq { 0%, 100% { transform: scaleY(0.3); } 50% { transform: scaleY(1); } }
</style>
