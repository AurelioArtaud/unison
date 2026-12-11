<script lang="ts">
  import { Timer } from "@lucide/svelte";
  import * as api from "../api";
  import { player } from "../player.svelte";

  const PRESETS = [5, 15, 30, 45, 60];
  const MAX_MIN = 720;

  let open = $state(false);
  let custom = $state("");
  let now = $state(Date.now());
  let root: HTMLDivElement | undefined = $state();

  const timer = $derived(player.sleep);
  const left = $derived(timer?.endsAtMs ? Math.max(0, timer.endsAtMs - now) : null);
  const label = $derived(timer ? (left === null ? "Fin du titre" : clock(left)) : "");

  $effect(() => {
    if (!timer?.endsAtMs) return;
    now = Date.now();
    const id = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(id);
  });

  function clock(ms: number) {
    const s = Math.ceil(ms / 1000);
    const h = Math.floor(s / 3600);
    const mm = String(Math.floor((s % 3600) / 60)).padStart(h ? 2 : 1, "0");
    return `${h ? `${h}:` : ""}${mm}:${String(s % 60).padStart(2, "0")}`;
  }

  async function start(minutes: number | null) {
    open = false;
    // Refusé à plusieurs : une pause couperait tout le monde.
    if (!(await api.setSleepTimer(minutes))) {
      player.toast("Le minuteur n'est disponible qu'en écoute seul");
      return;
    }
    player.toast(minutes === null ? "La musique s'arrêtera à la fin du titre" : `La musique s'arrêtera dans ${minutes} min`);
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    const m = Math.min(MAX_MIN, Math.floor(Number(custom)));
    if (m >= 1) {
      start(m);
      custom = "";
    }
  }

  function stop() {
    api.cancelSleepTimer();
    player.toast("Minuteur désactivé");
    open = false;
  }
</script>

<svelte:window
  onclick={(e) => open && !e.composedPath().includes(root!) && (open = false)}
  onkeydown={(e) => e.key === "Escape" && (open = false)}
/>

<!-- À plusieurs, une pause couperait tout le monde : pas de minuteur. -->
{#if !player.shared && player.together.state === "idle"}
  <div class="sleep" bind:this={root}>
    <button class="icon-btn" class:on={!!timer} onclick={() => (open = !open)} aria-label="Minuteur de sommeil" title={label || "Minuteur de sommeil"}>
      <Timer size={18} />
    </button>
    {#if open}
      <div class="pop">
        <div class="head">{timer ? `Arrêt : ${label}` : "Arrêter la musique dans"}</div>
        {#each PRESETS as m}
          <button onclick={() => start(m)}>{m === 60 ? "1 heure" : `${m} minutes`}</button>
        {/each}
        <button onclick={() => start(null)}>À la fin du titre</button>
        <form onsubmit={submit}>
          <input type="number" min="1" max={MAX_MIN} bind:value={custom} placeholder="Minutes" aria-label="Durée en minutes" />
          <button type="submit">Lancer</button>
        </form>
        {#if timer}<button class="danger" onclick={stop}>Désactiver le minuteur</button>{/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .sleep { position: relative; }
  .pop { position: absolute; right: 0; bottom: calc(100% + 10px); z-index: 100; width: 230px; padding: 6px; border-radius: 16px; background: rgba(24,24,34,0.96); border: 1px solid var(--line); box-shadow: 0 24px 60px -10px rgba(0,0,0,0.8); }
  .head { padding: 8px 12px; font-size: 12px; font-weight: 700; color: var(--muted); }
  .pop > button { display: block; width: 100%; padding: 9px 12px; border-radius: 10px; font-weight: 600; text-align: left; }
  .pop > button:hover, form button:hover { background: var(--surface-3); }
  form { display: flex; gap: 6px; padding: 6px; }
  input { flex: 1; min-width: 0; padding: 7px 10px; border-radius: 10px; background: var(--surface-2); border: 1px solid var(--line); }
  form button { padding: 7px 10px; border-radius: 10px; font-weight: 650; background: var(--surface-2); }
  .pop > .danger { color: #ff7a8a; }
</style>
