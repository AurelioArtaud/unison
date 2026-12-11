<script lang="ts">
  import { onMount } from "svelte";
  import { page } from "$app/state";
  import { goto } from "$app/navigation";
  import { X, Share2, Gamepad2, RotateCcw } from "@lucide/svelte";
  import * as api from "$lib/api";
  import { player } from "$lib/player.svelte";
  import Cover from "$lib/components/Cover.svelte";
  import { events, markSeen } from "$lib/wrapped/data";
  import { cardOf, link, message } from "$lib/wrapped/share";
  import { DAYS, MONTHS, PERSONAS, compute, dayPart, funFact, parsePeriod, periodLabel, type Wrapped } from "$lib/wrapped/stats";

  const SLIDE_MS = 6500;

  let w = $state<Wrapped | null>(null);
  let missing = $state(false);
  let at = $state(0);
  let held = $state(false);
  let name = $state("");

  type Slide = "intro" | "minutes" | "artist" | "artists" | "tracks" | "habits" | "discover" | "months" | "persona";
  const slides = $derived<Slide[]>(
    !w ? [] : (["intro", "minutes", w.topArtists.length && "artist", w.topArtists.length > 1 && "artists", "tracks", "habits", w.newArtists > 0 && "discover", w.monthlyMinutes.length && "months", "persona"].filter(Boolean) as Slide[]),
  );
  const slide = $derived(slides[at]);
  const last = $derived(at === slides.length - 1);
  const bestMonth = $derived(w?.monthlyMinutes.length ? w.monthlyMinutes.indexOf(Math.max(...w.monthlyMinutes)) : 0);
  const num = (n: number) => n.toLocaleString("fr-FR");

  onMount(async () => {
    const period = parsePeriod(page.url.searchParams.get("p") ?? "");
    if (period) {
      w = compute(period, await events());
      if (w) markSeen(period);
    }
    missing = !w;
    api.getSettings().then((s) => (name = s.name)).catch(() => {});
  });

  /** Les pages sont dans un conteneur animé, qui bornerait le plein écran : on remonte les stories à côté de lui. */
  function fullscreen(el: HTMLElement) {
    document.querySelector("main")?.parentElement?.appendChild(el);
    return { destroy: () => el.remove() };
  }

  const next = () => (at = Math.min(at + 1, slides.length - 1));
  const prev = () => (at = Math.max(at - 1, 0));
  const close = () => goto("/wrapped");

  /** Un clic court change de page, un appui long met en pause. */
  let pressedAt = 0;
  function press() { held = true; pressedAt = performance.now(); }
  function release(e: PointerEvent) {
    held = false;
    if (performance.now() - pressedAt > 300) return;
    if (e.clientX < window.innerWidth / 3) prev();
    else next();
  }

  function key(e: KeyboardEvent) {
    if (e.key === "Escape") close();
    else if (e.key === "ArrowRight") next();
    else if (e.key === "ArrowLeft") prev();
  }

  async function challenge() {
    try {
      await navigator.clipboard.writeText(await message(cardOf(w!, name)));
      player.toast("Message copié : envoie-le à tes amis");
    } catch { player.toast("Copie impossible"); }
  }

  async function tryQuiz() {
    goto(`/wrapped/quiz?d=${(await link(cardOf(w!, name))).split("d=")[1]}`);
  }
</script>

<svelte:window onkeydown={key} onpointerup={() => (held = false)} />

<div>
<div class="stories s{at % 4}" use:fullscreen>
  <button class="close" onclick={close} aria-label="Fermer"><X size={24} /></button>

  {#if w}
    <div class="bars">
      {#each slides as _, i}
        <span>
          {#if i < at || (i === at && last)}<i class="full"></i>
          {:else if i === at}{#key at}<i class="run" style="animation-duration:{SLIDE_MS}ms; animation-play-state:{held ? 'paused' : 'running'}" onanimationend={next}></i>{/key}{/if}
        </span>
      {/each}
    </div>

    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="stage" onpointerdown={press} onpointerup={release}>
      {#key at}
        <div class="slide">
          {#if slide === "intro"}
            <p class="kicker">Ton Wrapped</p>
            <h1 class="huge">{periodLabel(w.period)}</h1>
            <p>{num(w.plays)} écoutes à raconter.</p>
          {:else if slide === "minutes"}
            <p class="kicker">Tu as écouté</p>
            <h1 class="huge">{num(w.minutes)}</h1>
            <h2>minutes de musique</h2>
            <p>{funFact(w.minutes)}</p>
          {:else if slide === "artist"}
            <p class="kicker">Ton artiste numéro un</p>
            <div class="cover"><Cover src={w.topArtists[0].cover} size={220} round /></div>
            <h1>{w.topArtists[0].name}</h1>
            <p>{w.topArtists[0].plays} écoutes · {num(w.topArtists[0].minutes)} minutes</p>
          {:else if slide === "artists"}
            <p class="kicker">Tes artistes</p>
            <ol>
              {#each w.topArtists as a, i}<li style="animation-delay:{i * 120}ms"><b>{i + 1}</b><Cover src={a.cover} size={52} round /><span class="ellipsis">{a.name}</span><em>{a.plays}×</em></li>{/each}
            </ol>
          {:else if slide === "tracks"}
            <p class="kicker">Tes titres</p>
            <ol>
              {#each w.topTracks as t, i}<li style="animation-delay:{i * 120}ms"><b>{i + 1}</b><Cover src={t.cover} size={52} radius={10} /><span class="ellipsis">{t.title}<small>{t.artist}</small></span><em>{t.plays}×</em></li>{/each}
            </ol>
          {:else if slide === "habits"}
            <p class="kicker">Tes habitudes</p>
            <h1>{dayPart(w.peakHour)}, vers {w.peakHour} h</h1>
            <div class="chart">{#each w.hours as h, i}<i class:top={i === w.peakHour} style="height:{(h / Math.max(...w.hours)) * 100}%; animation-delay:{i * 25}ms" title="{i} h : {h}"></i>{/each}</div>
            <p>Ton jour préféré : <b>{DAYS[w.peakWeekday]}</b>.</p>
            <p>{w.activeDays} jours avec de la musique, dont {w.longestStreak} d'affilée.</p>
          {:else if slide === "discover"}
            <p class="kicker">Découvertes</p>
            <h1 class="huge">{w.newArtists}</h1>
            <h2>{w.newArtists > 1 ? "nouveaux artistes" : "nouvel artiste"}</h2>
            <p>sur {w.distinctArtists} écoutés, et {w.distinctTracks} titres différents.</p>
          {:else if slide === "months"}
            <p class="kicker">Ton meilleur mois</p>
            <h1>{MONTHS[bestMonth]}</h1>
            <div class="chart">{#each w.monthlyMinutes as m, i}<i class:top={i === bestMonth} style="height:{(m / Math.max(1, ...w.monthlyMinutes)) * 100}%; animation-delay:{i * 50}ms" title="{MONTHS[i]} : {m} min"></i>{/each}</div>
            <p>{num(w.monthlyMinutes[bestMonth])} minutes.</p>
          {:else if slide === "persona"}
            <div class="confetti">{#each { length: 40 } as _, i}<i style="left:{(i * 37) % 100}%; animation-delay:{(i % 10) * 0.25}s; background:hsl({i * 47} 90% 65%)"></i>{/each}</div>
            <p class="kicker">Ton profil d'auditeur</p>
            <h1 class="big">{PERSONAS[w.persona].title}</h1>
            <p>{PERSONAS[w.persona].tagline}</p>
          {/if}
        </div>
      {/key}
    </div>

    {#if last}
      <div class="actions">
        <button class="btn primary" onclick={challenge}><Share2 size={17} />Défier mes amis</button>
        <button class="btn" onclick={tryQuiz}><Gamepad2 size={17} />Essayer le quiz</button>
        <button class="btn ghost" onclick={() => (at = 0)}><RotateCcw size={16} />Revoir</button>
      </div>
    {/if}
  {:else if missing}
    <div class="slide"><h2>Pas assez d'écoutes sur cette période.</h2></div>
  {/if}
</div>
</div>

<style>
  .stories { position: fixed; inset: 0; z-index: 60; display: flex; flex-direction: column; color: #fff; transition: background 0.8s; }
  .s0 { background: radial-gradient(120% 100% at 20% 0%, #6a3df0, #1b1040 70%); }
  .s1 { background: radial-gradient(120% 100% at 80% 0%, #d23f87, #2a0d2b 70%); }
  .s2 { background: radial-gradient(120% 100% at 30% 100%, #1f9e8f, #07222b 70%); }
  .s3 { background: radial-gradient(120% 100% at 70% 100%, #e0702f, #2b1008 70%); }
  .close { position: absolute; top: 30px; right: 22px; z-index: 2; }
  .bars { display: flex; gap: 6px; padding: 16px 22px 0; }
  .bars span { flex: 1; height: 4px; border-radius: 4px; background: rgba(255,255,255,0.25); overflow: hidden; }
  .bars i { display: block; height: 100%; background: #fff; }
  .bars .full { width: 100%; }
  .bars .run { width: 100%; transform-origin: left; animation: fill linear both; }
  @keyframes fill { from { transform: scaleX(0); } to { transform: scaleX(1); } }
  .stage { flex: 1; display: flex; min-height: 0; cursor: pointer; }
  .slide { margin: auto; display: flex; flex-direction: column; align-items: center; text-align: center; gap: 12px; padding: 20px; width: min(640px, 100%); }
  .slide > * { animation: rise 0.7s var(--ease) both; }
  .slide > :nth-child(2) { animation-delay: 0.15s; } .slide > :nth-child(3) { animation-delay: 0.3s; } .slide > :nth-child(n+4) { animation-delay: 0.45s; }
  @keyframes rise { from { opacity: 0; transform: translateY(24px); } }
  .kicker { font-size: 13px; font-weight: 800; letter-spacing: 0.18em; text-transform: uppercase; opacity: 0.75; }
  h1 { font-size: clamp(32px, 5vw, 52px); }
  .huge { font-size: clamp(64px, 12vw, 132px); text-transform: capitalize; }
  .big { font-size: clamp(40px, 7vw, 72px); }
  p { font-size: 17px; }
  ol { list-style: none; width: 100%; max-width: 480px; display: flex; flex-direction: column; gap: 10px; }
  li { display: flex; align-items: center; gap: 14px; padding: 10px 16px; border-radius: 16px; background: rgba(255,255,255,0.1); text-align: left; font-weight: 700; animation: rise 0.6s var(--ease) both; }
  li b { width: 18px; opacity: 0.7; } li span { flex: 1; min-width: 0; } li small { display: block; font-weight: 500; opacity: 0.7; } li em { font-style: normal; opacity: 0.7; }
  .chart { display: flex; align-items: flex-end; gap: 4px; width: 100%; max-width: 480px; height: 140px; }
  .chart i { flex: 1; min-height: 3px; border-radius: 4px 4px 0 0; background: rgba(255,255,255,0.35); transform-origin: bottom; animation: grow 0.7s var(--ease) both; }
  .chart i.top { background: #fff; }
  @keyframes grow { from { transform: scaleY(0); } }
  .confetti { position: fixed; inset: 0; pointer-events: none; animation: none !important; }
  .confetti i { position: absolute; top: -20px; width: 8px; height: 14px; border-radius: 2px; animation: fall 3.5s linear infinite; }
  @keyframes fall { to { transform: translateY(110vh) rotate(720deg); } }
  .actions { display: flex; justify-content: center; flex-wrap: wrap; gap: 10px; padding: 0 20px 34px; }
  @media (prefers-reduced-motion: reduce) {
    .slide > *, li, .chart i { animation: none; }
    .confetti { display: none; }
  }
</style>
