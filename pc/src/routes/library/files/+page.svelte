<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { Play, Shuffle, FolderPlus, FolderMinus, RefreshCw, X, HardDrive } from "@lucide/svelte";
  import { player } from "$lib/player.svelte";
  import TrackRow from "$lib/components/TrackRow.svelte";
  import { plural } from "$lib/format";
  import type { Track } from "$lib/types";

  interface View { folders: string[]; excluded: string[]; tracks: Track[]; hidden: number }

  let view = $state<View | null>(null);
  let busy = $state(false);
  let filter = $state("");

  const shown = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    const all = view?.tracks ?? [];
    return q ? all.filter((t) => `${t.title} ${t.artist} ${t.album}`.toLowerCase().includes(q)) : all;
  });
  const ctx = { key: "local", kind: "local", title: "Mes fichiers", subtitle: "", thumbnail: "" };

  async function call(command: string, args: Record<string, unknown> = {}) {
    busy = true;
    try { view = await invoke<View>(command, args); }
    catch (e) { player.toast(String(e)); }
    busy = false;
  }

  /** La liste connue s'affiche tout de suite, puis les dossiers sont relus. */
  onMount(async () => {
    await call("local_view");
    await call("local_scan");
  });

  async function choose(command: "local_add_folder" | "local_exclude_folder", title: string) {
    const path = await open({ directory: true, title });
    if (typeof path === "string") await call(command, { path });
  }
</script>

<div class="page">
  <div class="page-head">
    <h1>Mes fichiers</h1>
    {#if view?.tracks.length}
      <div class="acts">
        <button class="btn primary" onclick={() => player.play(shown, 0, false, ctx)} disabled={!shown.length}><Play size={18} fill="currentColor" />Lire</button>
        <button class="btn" onclick={() => player.play(shown, 0, true, ctx)} disabled={!shown.length}><Shuffle size={17} />Aléatoire</button>
      </div>
    {/if}
  </div>

  {#if view}
    <div class="folders">
      {#each view.folders as f (f)}
        <span class="chip">{f}<button onclick={() => call("local_remove_folder", { path: f })} aria-label="Retirer le dossier {f}" title="Retirer (les fichiers restent sur le disque)"><X size={14} /></button></span>
      {/each}
      {#each view.excluded as f (f)}
        <span class="chip off">Ignoré : {f}<button onclick={() => call("local_include_folder", { path: f })} aria-label="Ne plus ignorer {f}" title="Ne plus ignorer"><X size={14} /></button></span>
      {/each}
    </div>
    <div class="tools">
      <button class="btn" onclick={() => choose("local_add_folder", "Dossier de musique à ajouter")} disabled={busy}><FolderPlus size={17} />Ajouter un dossier</button>
      {#if view.folders.length}
        <button class="btn ghost" onclick={() => choose("local_exclude_folder", "Sous-dossier à ignorer")} disabled={busy}><FolderMinus size={17} />Ignorer un sous-dossier</button>
        <button class="btn ghost" onclick={() => call("local_scan")} disabled={busy}><RefreshCw size={16} />{busy ? "Analyse…" : "Actualiser"}</button>
      {/if}
      {#if view.hidden}
        <button class="btn ghost" onclick={() => call("local_restore")}>Réafficher {plural(view.hidden, "titre retiré", "titres retirés")}</button>
      {/if}
    </div>

    {#if view.tracks.length}
      <input class="filter" bind:value={filter} placeholder="Filtrer par titre, artiste ou album" />
      <p class="muted">{plural(shown.length, "titre", "titres")}</p>
      {#each shown as t, i (t.id)}
        <TrackRow track={t} index={i} onplay={() => player.play(shown, i, false, ctx)} extra={[{ label: "Retirer de Mes fichiers", danger: true, run: () => call("local_hide", { ids: [t.id] }) }]} />
      {/each}
    {:else}
      <div class="empty">
        <HardDrive size={42} />
        <h2>{busy ? "Analyse des dossiers…" : view.folders.length ? "Aucun fichier audio trouvé" : "Écoute ta propre musique"}</h2>
        <p class="muted">Ajoute un dossier contenant des fichiers MP3, M4A, FLAC, OGG ou WAV. Rien n'est copié ni modifié.</p>
      </div>
    {/if}
  {/if}
</div>

<style>
  .acts { display: flex; gap: 10px; }
  .folders { display: flex; flex-wrap: wrap; gap: 8px; margin-bottom: 12px; }
  .folders .chip { display: inline-flex; align-items: center; gap: 8px; user-select: text; }
  .folders .chip button { display: grid; place-items: center; }
  .off { opacity: 0.6; }
  .tools { display: flex; flex-wrap: wrap; gap: 8px; margin-bottom: 20px; }
  .filter { width: 100%; max-width: 420px; margin-bottom: 12px; background: var(--surface); border: 1px solid var(--line); border-radius: 999px; padding: 10px 18px; outline: none; user-select: text; }
  .filter:focus { border-color: var(--c1); }
  .empty { display: flex; flex-direction: column; align-items: center; text-align: center; gap: 10px; padding: 80px 0; color: var(--faint); } .empty h2 { color: var(--text); }
</style>
