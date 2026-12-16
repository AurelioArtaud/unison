<script lang="ts">
  import { player } from "../player.svelte";
  import type { LyricLine } from "../types";
  import { Mic2 } from "@lucide/svelte";

  let box: HTMLDivElement;
  let active = $state(-1);
  let userUntil = 0;
  const lyr = $derived(player.lyrics);

  function indexAt(lines: LyricLine[], pos: number) {
    let lo = 0, hi = lines.length - 1, ans = -1;
    while (lo <= hi) { const m = (lo + hi) >> 1; if (lines[m].timeMs <= pos) { ans = m; lo = m + 1; } else hi = m - 1; }
    return ans;
  }

  function scrollTo(i: number, smooth = true) {
    const el = box?.querySelector<HTMLElement>(`[data-i="${i}"]`);
    if (!el) return;
    box.scrollTo({ top: el.offsetTop - box.clientHeight * 0.38 + el.clientHeight / 2, behavior: smooth ? "smooth" : "instant" });
  }

  $effect(() => {
    lyr;
    active = -1;
    if (box) box.scrollTop = 0;
    let raf = 0;
    const loop = () => {
      const l = player.lyrics;
      if (l && l.synced && box) {
        const pos = player.position();
        const i = indexAt(l.lines, pos);
        if (i !== active) {
          active = i;
          if (performance.now() > userUntil && i >= 0) scrollTo(i);
        }
        if (i >= 0) {
          const line = l.lines[i];
          const el = box.querySelector<HTMLElement>(`[data-i="${i}"]`);
          if (el && line.words) {
            const ws = el.querySelectorAll<HTMLElement>(".w");
            for (let k = 0; k < line.words.length; k++) {
              const w = line.words[k];
              const p = Math.max(0, Math.min(1, (pos - w.startMs) / Math.max(1, w.endMs - w.startMs)));
              ws[k]?.style.setProperty("--p", `${(p * 100).toFixed(1)}%`);
            }
          } else if (el) {
            const next = l.lines[i + 1]?.timeMs ?? line.timeMs + 5000;
            el.style.setProperty("--p", `${Math.min(100, Math.max(0, ((pos - line.timeMs) / (next - line.timeMs)) * 100)).toFixed(1)}%`);
          }
        }
      }
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(raf);
  });

  function userScroll() { userUntil = performance.now() + 3500; }
</script>

<div class="lyrics" bind:this={box} onwheel={userScroll} ontouchmove={userScroll} role="region" aria-label="Paroles">
  {#if player.lyricsState === "loading"}
    <div class="state"><div class="dots"><i></i><i></i><i></i></div>Recherche des paroles…</div>
  {:else if player.lyricsState === "none" || !lyr}
    <div class="state"><Mic2 size={34} />Pas de paroles pour ce titre</div>
  {:else}
    <div class="pad"></div>
    {#each lyr.lines as line, i (i)}
      {#if !line.text.trim()}
        <div class="interlude" class:on={i === active} data-i={i}><i></i><i></i><i></i></div>
      {:else}
        <button class="line" class:active={i === active} class:past={lyr.synced && i < active} class:plain={!lyr.synced} data-i={i}
          onclick={() => lyr.synced && player.seek(line.timeMs)}>
          {#if line.words}{#each line.words as w}<span class="w" data-t={w.text}>{w.text}</span>{/each}{:else}<span class="lw" data-t={line.text}>{line.text}</span>{/if}
        </button>
      {/if}
    {/each}
    <div class="src muted">Paroles · {lyr.source}</div>
    <div class="pad"></div>
  {/if}
</div>

<style>
  .lyrics { height: 100%; overflow-y: auto; padding: 0 8px; mask-image: linear-gradient(transparent, #000 12%, #000 80%, transparent); -webkit-mask-image: linear-gradient(transparent, #000 12%, #000 80%, transparent); scrollbar-width: none; }
  .lyrics::-webkit-scrollbar { display: none; }
  .pad { height: 40%; }
  .state { height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 14px; color: var(--muted); font-weight: 650; }
  .line { display: block; width: 100%; text-align: left; font-size: clamp(26px, 3vw, 40px); font-weight: 800; letter-spacing: -0.02em; line-height: 1.22; padding: 9px 4px; opacity: 0.32;
    transform-origin: left center; transform: scale(0.94); transition: opacity 0.45s var(--ease), transform 0.5s var(--ease); cursor: pointer; }
  .line:hover { opacity: 0.6; }
  .line.past { opacity: 0.4; }
  .line.active { opacity: 1; transform: scale(1); }
  .line.plain { opacity: 0.85; transform: none; font-size: 22px; font-weight: 650; cursor: default; padding: 5px 4px; }
  /* Le surlignage du chant est une copie blanche du texte, révélée par clip-path : pas de background-clip: text ni de
     filtre par mot, que WebKitGTK repeint mal quand --p change à chaque image (des carrés cachaient des bouts). */
  .w, .lw { position: relative; white-space: pre-wrap; color: rgba(255,255,255,0.55); --p: 0%; }
  .lw { display: block; }
  .w::after, .lw::after { content: attr(data-t); position: absolute; left: 0; top: 0; white-space: pre-wrap; color: #fff; pointer-events: none;
    clip-path: inset(0 calc(100% - var(--p)) 0 0); }
  .lw::after { width: 100%; }
  .line.past .w, .line.plain .w, .line.past .lw, .line.plain .lw { --p: 100%; }
  .line:not(.active) .w { color: #fff; }
  .line:not(.active) .w::after { display: none; }
  .line.active .w { text-shadow: 0 0 14px color-mix(in srgb, var(--c1) 55%, transparent); }
  .interlude { display: flex; gap: 8px; padding: 14px 6px; opacity: 0.25; height: 52px; align-items: center; transition: opacity 0.4s; }
  .interlude.on { opacity: 1; }
  .interlude i { width: 11px; height: 11px; border-radius: 50%; background: #fff; }
  .interlude.on i { animation: breathe 1.6s ease-in-out infinite; }
  .interlude.on i:nth-child(2) { animation-delay: 0.2s; } .interlude.on i:nth-child(3) { animation-delay: 0.4s; }
  @keyframes breathe { 0%, 100% { transform: scale(0.7); opacity: 0.5; } 50% { transform: scale(1.15); opacity: 1; } }
  .dots { display: flex; gap: 7px; } .dots i { width: 9px; height: 9px; border-radius: 50%; background: var(--muted); animation: breathe 1.2s infinite; } .dots i:nth-child(2) { animation-delay: 0.15s; } .dots i:nth-child(3) { animation-delay: 0.3s; }
  .src { font-size: 12px; padding: 30px 4px; }
</style>
