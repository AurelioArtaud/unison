<script lang="ts">
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { Sparkles } from "@lucide/svelte";
  import { player } from "$lib/player.svelte";
  import { available, events, type Available } from "$lib/wrapped/data";
  import { extract } from "$lib/wrapped/share";
  import { periodKey, periodLabel, MIN_PLAYS } from "$lib/wrapped/stats";
  import { plural } from "$lib/format";

  let list = $state<Available[] | null>(null);
  let pasted = $state("");

  onMount(async () => {
    try { list = available(await events()); }
    catch (e) { player.toast(String(e)); list = []; }
  });

  function openQuiz(e: SubmitEvent) {
    e.preventDefault();
    const data = extract(pasted);
    if (data) goto(`/wrapped/quiz?d=${data}`);
    else player.toast("Ce n'est pas un lien de quiz Unison");
  }
</script>

<div class="page">
  <div class="page-head"><h1>Wrapped</h1></div>

  <form class="friend" onsubmit={openQuiz}>
    <input bind:value={pasted} placeholder="Un ami t'a envoyé son quiz ? Colle le lien ici" />
    <button class="btn" type="submit" disabled={!pasted.trim()}>Jouer</button>
  </form>

  {#if list?.length}
    <div class="grid">
      {#each list as a (periodKey(a.period))}
        <a class="tile" class:year={a.period.month === null} href="/wrapped/story?p={periodKey(a.period)}">
          <Sparkles size={22} />
          <b>{periodLabel(a.period)}</b>
          <span>{plural(a.plays, "écoute", "écoutes")}{#if !a.over} · aperçu{/if}</span>
        </a>
      {/each}
    </div>
  {:else if list}
    <div class="empty">
      <Sparkles size={42} />
      <h2>Ton Wrapped se prépare</h2>
      <p class="muted">Il faut au moins {MIN_PLAYS} écoutes sur un mois. Les écoutes d'avant cette version ne comptent pas.</p>
    </div>
  {/if}
</div>

<style>
  .friend { display: flex; gap: 10px; max-width: 560px; margin-bottom: 28px; }
  .friend input { flex: 1; min-width: 0; background: var(--surface); border: 1px solid var(--line); border-radius: 999px; padding: 10px 18px; outline: none; user-select: text; }
  .friend input:focus { border-color: var(--c1); }
  .btn:disabled { opacity: 0.4; pointer-events: none; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); gap: 18px; }
  .tile { display: flex; flex-direction: column; justify-content: flex-end; gap: 4px; aspect-ratio: 4 / 3; padding: 18px; border-radius: 22px; color: #fff; background: linear-gradient(140deg, #5b3df5, #c43d8c); transition: transform 0.25s var(--ease); }
  .tile:hover { transform: translateY(-4px); }
  .tile.year { background: linear-gradient(140deg, #f2763a, #c43d8c 55%, #5b3df5); }
  .tile b { font-size: 21px; font-weight: 800; text-transform: capitalize; }
  .tile span { opacity: 0.8; font-size: 13px; }
  .empty { display: flex; flex-direction: column; align-items: center; text-align: center; gap: 10px; padding: 80px 0; color: var(--faint); } .empty h2 { color: var(--text); }
</style>
