<script lang="ts">
  import { ChevronDown, Heart, Mic2, ListMusic, Users } from "@lucide/svelte";
  import Cover from "./Cover.svelte";
  import Transport from "./Transport.svelte";
  import Progress from "./Progress.svelte";
  import Lyrics from "./Lyrics.svelte";
  import Queue from "./Queue.svelte";
  import SleepButton from "./SleepButton.svelte";
  import { player } from "../player.svelte";

  const t = $derived(player.current);
  const fav = $derived(t ? player.isFav(t.id) : false);
  $effect(() => {
    if (!player.nowPlayingOpen) return;
    const k = (e: KeyboardEvent) => e.key === "Escape" && (player.nowPlayingOpen = false);
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  });
</script>

<div class="np" class:open={player.nowPlayingOpen} aria-hidden={!player.nowPlayingOpen}>
  <div class="aurora"><i class="a1"></i><i class="a2"></i><i class="a3"></i></div>
  <div class="veil"></div>

  <header>
    <button class="icon-btn" onclick={() => (player.nowPlayingOpen = false)} aria-label="Réduire"><ChevronDown size={26} /></button>
    <div class="ctx">
      <span class="kicker">{player.shared ? "Écoute partagée" : "En lecture"}</span>
      {#if player.shared}<span class="who"><Users size={13} />{player.snap.members.length} auditeurs</span>{/if}
    </div>
    <div class="tabs">
      <button class:active={player.panel === "lyrics"} onclick={() => (player.panel = "lyrics")}><Mic2 size={16} />Paroles</button>
      <button class:active={player.panel === "queue"} onclick={() => (player.panel = "queue")}><ListMusic size={16} />File{#if player.snap.queue.length}<b>{player.snap.queue.length}</b>{/if}</button>
    </div>
  </header>

  <div class="body">
    <section class="left">
      <div class="art" class:paused={!player.playing}>
        <div class="glow"></div>
        <Cover src={t?.cover} size="100%" radius={26} />
      </div>
      <div class="info">
        <div class="titles">
          <h1 class="clamp2">{t?.title ?? ""}</h1>
          <div class="artist ellipsis">{t?.artist ?? ""}{#if t?.album}<span class="muted">&nbsp;· {t.album}</span>{/if}</div>
        </div>
        {#if t}<button class="icon-btn" class:on={fav} onclick={() => player.toggleFav(t)} aria-label="Favori"><Heart size={24} fill={fav ? "currentColor" : "none"} /></button>{/if}
      </div>
      <div class="prog"><Progress /></div>
      <div class="ctl"><Transport size="lg" /><div class="sleep"><SleepButton /></div></div>
    </section>

    <section class="right">
      {#if player.panel === "lyrics"}<Lyrics />{:else}<Queue />{/if}
    </section>
  </div>
</div>

<style>
  .np { position: fixed; inset: 0; z-index: 50; background: #07070b; transform: translateY(102%); transition: transform 0.7s var(--ease); display: flex; flex-direction: column; overflow: hidden; }
  .np.open { transform: none; }
  .aurora { position: absolute; inset: 0; overflow: hidden; }
  .aurora i { position: absolute; border-radius: 50%; will-change: transform; opacity: 0.6; }
  .np:not(.open) .aurora i { animation-play-state: paused !important; }
  .a1 { width: 80vw; height: 80vw; left: -22vw; top: -28vw; background: radial-gradient(circle, var(--c1) 0%, transparent 62%); animation: drift1 22s ease-in-out infinite alternate; }
  .a2 { width: 70vw; height: 70vw; right: -22vw; top: 0; background: radial-gradient(circle, var(--c2) 0%, transparent 62%); animation: drift2 28s ease-in-out infinite alternate; opacity: 0.5; }
  .a3 { width: 64vw; height: 64vw; left: 16vw; bottom: -34vw; background: radial-gradient(circle, var(--c3) 0%, transparent 62%); animation: drift3 25s ease-in-out infinite alternate; opacity: 0.45; }
  @keyframes drift1 { to { transform: translate(14vw, 10vh) scale(1.15); } }
  @keyframes drift2 { to { transform: translate(-12vw, 14vh) scale(0.9); } }
  @keyframes drift3 { to { transform: translate(-10vw, -12vh) scale(1.2); } }
  .veil { position: absolute; inset: 0; background: radial-gradient(120% 90% at 30% 20%, transparent, rgba(7,7,11,0.55) 80%); }
  header { position: relative; display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; padding: 18px 26px 0; }
  .ctx { display: flex; flex-direction: column; align-items: center; gap: 2px; }
  .kicker { font-size: 11px; font-weight: 800; letter-spacing: 0.16em; text-transform: uppercase; color: var(--muted); }
  .who { display: flex; gap: 6px; align-items: center; font-size: 12px; color: var(--c1); font-weight: 650; }
  .tabs { justify-self: end; display: flex; gap: 4px; padding: 4px; border-radius: 999px; background: rgba(255,255,255,0.07); }
  .tabs button { display: flex; align-items: center; gap: 7px; padding: 8px 16px; border-radius: 999px; font-weight: 650; color: var(--muted); transition: all 0.25s; }
  .tabs button.active { background: rgba(255,255,255,0.16); color: var(--text); }
  .tabs b { font-size: 11px; background: var(--c1); color: #fff; border-radius: 999px; padding: 1px 7px; }
  .body { position: relative; flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(340px, 46%) 1fr; gap: clamp(30px, 5vw, 90px); padding: 20px clamp(30px, 6vw, 110px) 34px; align-items: center; }
  .left { display: flex; flex-direction: column; gap: 22px; max-width: 560px; justify-self: center; width: 100%; }
  .art { position: relative; width: min(100%, 52vh); aspect-ratio: 1; align-self: center; transition: transform 0.7s var(--ease); }
  .art.paused { transform: scale(0.9); }
  .glow { position: absolute; inset: 8%; border-radius: 30px; background: linear-gradient(135deg, var(--c1), var(--c2)); filter: blur(40px); opacity: 0.5; transform: translateY(6%); }
  .art :global(.cover) { position: relative; box-shadow: 0 40px 80px -20px rgba(0,0,0,0.8); }
  .info { display: flex; align-items: center; gap: 12px; }
  .titles { flex: 1; min-width: 0; } h1 { font-size: clamp(24px, 2.6vw, 34px); } .artist { font-size: 17px; font-weight: 600; margin-top: 4px; }
  .ctl { position: relative; display: flex; justify-content: center; align-items: center; }
  .sleep { position: absolute; right: 0; }
  .right { height: 100%; min-height: 0; max-height: calc(100vh - 110px); }
  @media (max-width: 1000px) { .body { grid-template-columns: 1fr; overflow-y: auto; } .right { height: 60vh; } }
</style>
