<script lang="ts">
  import { onMount } from "svelte";
  import * as api from "$lib/api";
  import { player } from "$lib/player.svelte";
  import Cover from "$lib/components/Cover.svelte";

  let offer = $state<api.ResumeOffer | null>(null);
  /** Le titre dont on a fermé la proposition. */
  let dismissed = $state("");
  const shown = $derived(offer && offer.track.id !== dismissed && !player.playing && !player.shared ? offer : null);

  async function check() {
    // Hors ligne ou pas connecté : on ne propose rien.
    try { offer = await api.resumeOffer(); } catch { offer = null; }
  }

  onMount(() => {
    check();
    const timer = setInterval(check, 10_000);
    return () => clearInterval(timer);
  });

  async function resume() {
    // La position a pu avancer depuis l'affichage.
    await check();
    if (!offer) return;
    await api.resumePlay(offer.track, offer.positionMs);
    offer = null;
  }

  const clock = (ms: number) => `${Math.floor(ms / 60000)}:${String(Math.floor(ms / 1000) % 60).padStart(2, "0")}`;
</script>

<svelte:window onfocus={check} />

{#if shown}
  <div class="resume glass">
    <Cover src={shown.track.cover} size="46px" radius={12} />
    <div class="text">
      <div class="muted small">{shown.live ? "En cours" : "Écouté"} sur ton {shown.deviceName} · {clock(shown.positionMs)}</div>
      <div class="title">{shown.track.title} <span class="muted">· {shown.track.artist}</span></div>
    </div>
    <button class="btn primary" onclick={resume}>Reprendre ici</button>
    <button class="btn ghost" aria-label="Ignorer" onclick={() => (dismissed = shown.track.id)}>✕</button>
  </div>
{/if}

<style>
  .resume { position: fixed; z-index: 31; right: 16px; bottom: calc(var(--player-h) + 28px); display: flex; align-items: center; gap: 14px; padding: 10px 12px; border-radius: 20px; max-width: min(560px, calc(100vw - var(--sidebar) - 40px)); }
  .text { min-width: 0; flex: 1; }
  .small { font-size: 12px; }
  .title { font-weight: 650; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
</style>
