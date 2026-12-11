<script lang="ts">
  import { onMount } from "svelte";
  import { page } from "$app/state";
  import { decode } from "$lib/wrapped/share";
  import { build, verdict, type Question } from "$lib/wrapped/quiz";

  let questions = $state<Question[]>([]);
  let who = $state("");
  let broken = $state(false);
  let at = $state(0);
  let chosen = $state<number | null>(null);
  let score = $state(0);

  const q = $derived(questions[at]);
  const over = $derived(questions.length > 0 && at >= questions.length);

  onMount(async () => {
    const card = await decode(page.url.searchParams.get("d") ?? "");
    if (!card) { broken = true; return; }
    who = card.name;
    questions = build(card);
  });

  function answer(i: number) {
    if (chosen !== null) return;
    chosen = i;
    if (i === q.answer) score++;
  }

  function next() { at++; chosen = null; }
  function again() { at = 0; chosen = null; score = 0; }
</script>

<div class="page quiz">
  {#if broken}
    <h2>Ce lien de quiz est illisible.</h2>
    <a class="btn" href="/wrapped">Retour</a>
  {:else if over}
    <p class="muted">Quiz de {who}</p>
    <h1>{score} / {questions.length}</h1>
    <p>{verdict(score, questions.length)}</p>
    <div class="row"><button class="btn primary" onclick={again}>Rejouer</button><a class="btn" href="/wrapped">Terminer</a></div>
  {:else if q}
    <p class="muted">Quiz de {who} · question {at + 1} / {questions.length}</p>
    <h2>{q.text}</h2>
    <div class="options">
      {#each q.options as o, i}
        <button class:right={chosen !== null && i === q.answer} class:wrong={chosen === i && i !== q.answer} onclick={() => answer(i)} disabled={chosen !== null}>{o}</button>
      {/each}
    </div>
    {#if chosen !== null}
      <p>{chosen === q.answer ? "Bien vu !" : "Raté."} {q.detail}</p>
      <button class="btn primary" onclick={next}>{at + 1 < questions.length ? "Question suivante" : "Voir le score"}</button>
    {/if}
  {/if}
</div>

<style>
  .quiz { display: flex; flex-direction: column; align-items: center; text-align: center; gap: 18px; padding-top: 50px; }
  h1 { font-size: 72px; }
  .options { display: flex; flex-direction: column; gap: 10px; width: min(520px, 100%); }
  .options button { padding: 15px 20px; border-radius: 16px; font-weight: 700; background: var(--surface-2); border: 2px solid transparent; transition: background 0.2s; }
  .options button:not(:disabled):hover { background: var(--surface-3); }
  .options button:disabled { cursor: default; }
  .options .right { border-color: #3ecf8e; background: rgba(62,207,142,0.2); }
  .options .wrong { border-color: #ff7a8a; background: rgba(255,122,138,0.2); }
  .row { display: flex; gap: 10px; }
</style>
