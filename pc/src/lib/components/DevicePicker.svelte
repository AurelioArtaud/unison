<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { MonitorSpeaker, Monitor, Smartphone, Check } from "@lucide/svelte";
  import * as api from "../api";

  let status = $state<api.RemoteStatus>({ target: null, devices: [] });
  let open = $state(false);
  const target = $derived(status.devices.find((d) => d.id === status.target));

  async function choose(id: string | null) {
    open = false;
    await api.remoteChoose(id);
  }

  onMount(() => {
    api.remoteStatus().then((s) => (status = s), () => {});
    const unlisten = listen<api.RemoteStatus>("remote-status", (e) => (status = e.payload));
    return () => { unlisten.then((f) => f()); };
  });
</script>

<svelte:window onclick={() => (open = false)} onkeydown={(e) => e.key === "Escape" && (open = false)} />

<div class="picker">
  {#if open}
    <div class="menu glass" role="menu" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={() => {}}>
      <div class="head muted">Écouter sur</div>
      <button class:on={!status.target} onclick={() => choose(null)}>
        <Monitor size={17} /><span>Ce PC</span>{#if !status.target}<Check size={16} />{/if}
      </button>
      {#each status.devices as d (d.id)}
        <button class:on={status.target === d.id} disabled={!d.pickable} onclick={() => choose(d.id)}>
          <Smartphone size={17} /><span>{d.name}{#if !d.pickable}<small class="muted">À mettre à jour</small>{/if}</span>
          {#if status.target === d.id}<Check size={16} />{/if}
        </button>
      {/each}
      {#if !status.devices.length}
        <div class="empty muted">Ouvre Unison sur ton téléphone, avec le même compte.</div>
      {/if}
    </div>
  {/if}
  {#if status.target}<span class="where">Sur {target?.name ?? "un autre appareil"}</span>{/if}
  <button class="icon-btn" class:on={!!status.target} aria-label="Appareils" onclick={(e) => { e.stopPropagation(); open = !open; }}>
    <MonitorSpeaker size={18} />
  </button>
</div>

<style>
  .picker { position: relative; display: flex; align-items: center; gap: 4px; }
  .where { font-size: 12px; font-weight: 650; color: var(--c1); white-space: nowrap; max-width: 120px; overflow: hidden; text-overflow: ellipsis; }
  .menu { position: absolute; right: 0; bottom: calc(100% + 14px); z-index: 100; width: 260px; padding: 6px; border-radius: 16px; box-shadow: 0 24px 60px -10px rgba(0,0,0,0.8); background: rgba(24,24,34,0.95); }
  .head, .empty { padding: 8px 12px; font-size: 12px; }
  .menu button { display: flex; align-items: center; gap: 11px; width: 100%; padding: 10px 12px; border-radius: 10px; font-weight: 600; text-align: left; }
  .menu button span { flex: 1; min-width: 0; }
  .menu button small { display: block; font-weight: 500; }
  .menu button:hover:enabled { background: var(--surface-3); }
  .menu button:disabled { opacity: 0.5; }
  .menu button.on { color: var(--c1); }
</style>
