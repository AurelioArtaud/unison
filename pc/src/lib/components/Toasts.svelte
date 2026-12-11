<script lang="ts">
  import { player } from "../player.svelte";
</script>

<div class="toasts">
  {#each player.errors as e (e.id)}
    <div class="toast glass">{e.message}</div>
  {/each}
</div>

<style>
  .toasts { position: fixed; z-index: 200; left: 50%; bottom: calc(var(--player-h) + 36px); transform: translateX(-50%); display: flex; flex-direction: column; gap: 8px; align-items: center; pointer-events: none; }
  .toast { padding: 11px 20px; border-radius: 999px; font-weight: 650; background: rgba(28,28,40,0.9); box-shadow: 0 14px 40px -8px rgba(0,0,0,0.7); animation: up 0.35s var(--ease); }
  @keyframes up { from { opacity: 0; transform: translateY(12px) scale(0.96); } }
</style>
