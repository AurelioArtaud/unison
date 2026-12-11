<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { update } from "$lib/update.svelte";
  import { onMount } from "svelte";
  import * as api from "$lib/api";
  import { player } from "$lib/player.svelte";
  import { colorInt, intColor } from "$lib/format";
  import type { Settings } from "$lib/types";
  import Account from "$lib/components/Account.svelte";

  let s = $state<Settings | null>(null);
  const colors = ["#8b5cf6", "#ec4899", "#f97316", "#eab308", "#22c55e", "#06b6d4", "#3b82f6", "#ef4444"];
  const levels = ["Désactivé", "Léger", "Modéré", "Fort", "Très fort", "Maximum"];
  let name = $state("");
  let importing = $state(false);
  let version = $state("");
  getVersion().then((v) => (version = v)).catch(() => {});
  let report = $state<api.ImportReport | null>(null);
  let target = $state("");
  let srcs = $state<api.SourceCfg[]>([]);
  let srcUrl = $state("");
  let srcBusy = $state(false);
  let browser = $state("");
  const browsers = ["", "firefox", "chrome", "chromium", "brave", "vivaldi", "edge"];
  onMount(async () => { s = await api.getSettings(); name = s.name; srcs = await api.sources(); browser = s.ytCookiesBrowser; });

  async function pick(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0];
    if (!f) return;
    importing = true; report = null;
    try { report = await api.importCsv(await f.text(), target.trim() || null); }
    catch (err) { player.toast(String(err)); }
    importing = false;
  }

  async function sys(tray: boolean) { s = await api.setTrayAndCookies(tray, browser); }

  async function addSrc() {
    if (!srcUrl.trim()) return;
    srcBusy = true;
    try { await api.addSource(srcUrl); srcUrl = ""; srcs = await api.sources(); player.toast("Source ajoutée"); }
    catch (e) { player.toast(String(e)); }
    srcBusy = false;
  }

  async function discord(enabled: boolean) { s = await api.setDiscord(enabled); }

  async function saveProfile(color?: string) {
    if (!s) return;
    s = await api.setName(name || s.name, color ? colorInt(color) : s.color);
  }
</script>

<div class="page narrow">
  <div class="page-head"><h1>Paramètres</h1></div>

  {#if s}
    <Account />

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
      <h2>Discord</h2>
      <p class="muted">Affiche « Écoute Unison » sur ton profil Discord avec le titre, l'artiste, la pochette et la progression. Discord doit être ouvert.</p>
      <label class="toggle"><input type="checkbox" checked={s.discordEnabled} onchange={(e) => discord(e.currentTarget.checked)} /><span class="sw"></span>Activer la présence Discord</label>
    </section>

    <section class="card glass">
      <h2>Importer une liste</h2>
      <p class="muted">Un fichier CSV (titre, artiste) exporté d'un autre service. Chaque ligne est cherchée sur YouTube Music.</p>
      <input class="field" bind:value={target} placeholder="Nom de la playlist (vide = favoris)" maxlength="60" />
      <label class="btn file" class:busy={importing}>{importing ? "Import en cours…" : "Choisir un fichier CSV"}<input type="file" accept=".csv,text/csv,text/plain" onchange={pick} disabled={importing} hidden /></label>
      {#if report}
        <p class="rep"><b>{report.found}</b> / {report.total} titres importés.</p>
        {#if report.missing.length}<details><summary class="muted">{report.missing.length} introuvables</summary><ul>{#each report.missing.slice(0, 50) as m}<li class="muted">{m}</li>{/each}</ul></details>{/if}
      {/if}
    </section>

    <section class="card glass">
      <h2>Source de lecture</h2>
      <p class="muted">Avec JioSaavn (AAC jusqu'à 320 kbps), chaque titre qu'il propose est lu depuis chez lui, et les autres depuis YouTube Music. Le titre met parfois quelques secondes de plus à démarrer. En écoute partagée, tout le monde reste sur YouTube Music.</p>
      <div class="levels">
        <button class="chip" class:active={!s.preferSaavn} onclick={async () => (s = await api.setPreferSaavn(false))}>YouTube Music</button>
        <button class="chip" class:active={s.preferSaavn} onclick={async () => (s = await api.setPreferSaavn(true))}>JioSaavn</button>
      </div>
    </section>

    <section class="card glass">
      <h2>Sources importées</h2>
      <p class="muted">Ajoute un catalogue externe (adresse HTTPS d'un serveur « addon »). Il apparaît dans la recherche. Unison n'exécute aucun code distant. Dans une session partagée, les titres d'une source que les autres n'ont pas sont retrouvés sur YouTube Music.</p>
      <div class="join"><input class="field" bind:value={srcUrl} placeholder="https://exemple.com/addon" onkeydown={(e) => e.key === "Enter" && addSrc()} /><button class="btn primary" onclick={addSrc} disabled={srcBusy || !srcUrl.trim()}>Ajouter</button></div>
      {#each srcs as c (c.id)}
        <div class="src"><div><b>{c.name}</b><div class="muted small">{c.base}</div></div><button class="btn ghost" onclick={async () => { await api.removeSource(c.id); srcs = await api.sources(); }}>Retirer</button></div>
      {/each}
    </section>

    <section class="card glass">
      <h2>Système</h2>
      <label class="toggle"><input type="checkbox" checked={s.tray} onchange={(e) => sys(e.currentTarget.checked)} /><span class="sw"></span>Garder Unison dans la zone de notification à la fermeture</label>
    </section>

    <section class="card glass">
      <h2>Sources audio</h2>
      <p class="muted">Les flux YouTube Music sont résolus avec <code>yt-dlp</code>. Garde-le à jour s'il arrête de fonctionner.</p>
      <p class="muted">Titres réservés aux adultes : yt-dlp peut utiliser les cookies de ton navigateur, uniquement quand un titre l'exige.</p>
      <div class="chips">{#each browsers as b}<button class="chip" class:active={browser === b} onclick={() => { browser = b; sys(s!.tray); }}>{b || "Aucun"}</button>{/each}</div>
      <div class="kv"><span class="muted">Commande</span><code>{s.ytDlp}</code></div>
    </section>

    <section class="card glass about">
      <h2>À propos</h2>
      <p class="muted">Unison pour Linux{#if version} · version {version}{/if} · logiciel libre sous licence GPL-3.0.</p>
      <button class="btn" onclick={() => update.check(true)} disabled={update.checking}>{update.checking ? "Recherche…" : "Rechercher une mise à jour"}</button>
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
  .file { margin-top: 12px; cursor: pointer; } .file.busy { opacity: 0.6; pointer-events: none; } .rep { margin-top: 14px; } details { margin-top: 8px; } details ul { margin: 8px 0 0 18px; font-size: 13px; user-select: text; }
  .toggle { display: flex; align-items: center; gap: 14px; margin-top: 14px; font-weight: 650; cursor: pointer; } .toggle input { display: none; }
  .sw { width: 42px; height: 25px; border-radius: 999px; background: var(--surface-3); position: relative; transition: background 0.25s; } .sw::after { content: ""; position: absolute; top: 3px; left: 3px; width: 19px; height: 19px; border-radius: 50%; background: #fff; transition: transform 0.3s var(--ease); } input:checked + .sw { background: var(--c1); } input:checked + .sw::after { transform: translateX(17px); }
  .chips { display: flex; flex-wrap: wrap; gap: 8px; margin: 4px 0 16px; }
  .join { display: flex; gap: 8px; } .src { display: flex; justify-content: space-between; align-items: center; padding: 12px 0; border-top: 1px solid var(--line); margin-top: 12px; } .small { font-size: 12px; user-select: text; }
  .kv { display: flex; gap: 14px; align-items: center; }
</style>
