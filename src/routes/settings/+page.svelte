<script lang="ts">
  import { onMount } from "svelte";
  import * as api from "$lib/api";
  import { player } from "$lib/player.svelte";
  import { colorInt, intColor } from "$lib/format";
  import type { Settings } from "$lib/types";

  let s = $state<Settings | null>(null);
  const colors = ["#8b5cf6", "#ec4899", "#f97316", "#eab308", "#22c55e", "#06b6d4", "#3b82f6", "#ef4444"];
  const levels = ["Désactivé", "Léger", "Modéré", "Fort", "Très fort", "Maximum"];
  let name = $state("");
  onMount(async () => { s = await api.getSettings(); name = s.name; });

  async function saveProfile(color?: string) {
    if (!s) return;
    s = await api.setName(name || s.name, color ? colorInt(color) : s.color);
  }
</script>

<div class="page narrow">
  <div class="page-head"><h1>Paramètres</h1></div>

  {#if s}
    <section class="card glass">
      <h2>Profil</h2>
      <p class="muted">Ce nom et cette couleur sont montrés aux autres quand vous écoutez ensemble.</p>
      <div class="row">
        <input class="field" bind:value={name} onblur={() => saveProfile()} placeholder="Ton nom" maxlength="20" />
      </div>
      <div class="swatches">
        {#each colors as c}
          <button class="sw" class:on={intColor(s.color).toLowerCase() === c} style="background:{c}" aria-label={c} onclick={() => saveProfile(c)}></button>
        {/each}
      </div>
    </section>

    <section class="card glass">
      <h2>Lecture</h2>
      <p class="muted">Renforce les graves, avec un limiteur pour éviter la saturation.</p>
      <div class="levels">
        {#each levels as l, i}<button class="chip" class:active={player.bass === i} onclick={() => player.setBass(i)}>{l}</button>{/each}
      </div>
    </section>

    <section class="card glass">
      <h2>Sources audio</h2>
      <p class="muted">Les flux YouTube Music sont résolus avec <code>yt-dlp</code>. Garde-le à jour s'il arrête de fonctionner.</p>
      <div class="kv"><span class="muted">Commande</span><code>{s.ytDlp}</code></div>
    </section>

    <section class="card glass about">
      <h2>À propos</h2>
      <p class="muted">Unison pour Linux · version 0.1 · logiciel libre sous licence GPL-3.0.</p>
    </section>
  {/if}
</div>

<style>
  .narrow { max-width: 760px; margin: 0; }
  .card { padding: 26px; border-radius: 22px; margin-bottom: 18px; } .card h2 { margin-bottom: 4px; } .card p { margin-bottom: 16px; }
  .field { width: 100%; max-width: 360px; background: var(--surface); border: 1px solid var(--line); border-radius: 14px; padding: 12px 16px; font-weight: 650; outline: none; user-select: text; } .field:focus { border-color: var(--c1); }
  .swatches { display: flex; gap: 10px; margin-top: 16px; } .sw { width: 34px; height: 34px; border-radius: 50%; border: 3px solid transparent; transition: transform 0.2s var(--ease); } .sw:hover { transform: scale(1.12); } .sw.on { border-color: #fff; box-shadow: 0 0 0 2px rgba(0,0,0,0.4) inset; }
  .levels { display: flex; flex-wrap: wrap; gap: 8px; }
  code { background: var(--surface-2); padding: 2px 8px; border-radius: 8px; font-size: 13px; user-select: text; }
  .kv { display: flex; gap: 14px; align-items: center; }
</style>
