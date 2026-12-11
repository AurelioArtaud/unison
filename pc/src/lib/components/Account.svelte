<script lang="ts">
  import { onMount } from "svelte";
  import * as api from "$lib/api";
  import { openUrl } from "@tauri-apps/plugin-opener";

  const PRIVACY_URL = "https://unison.lthb.fr/confidentialite/";

  let connected = $state<string | null>(null);
  let email = $state("");
  let password = $state("");
  let busy = $state(false);
  let message = $state("");
  let confirmDelete = $state(false);
  const ready = $derived(!busy && email.includes("@") && password.length >= 6);

  let syncing = $state(false);
  let syncMessage = $state("");

  onMount(async () => { connected = await api.accountEmail(); });

  async function sync() {
    syncing = true; syncMessage = "";
    try { await api.syncNow(); syncMessage = "Bibliothèque à jour"; }
    catch (e) { syncMessage = String(e); }
    syncing = false;
  }

  async function submit(create: boolean) {
    if (!ready) return;
    busy = true; message = "";
    try {
      const signedIn = create ? await api.accountSignUp(email, password) : await api.accountSignIn(email, password);
      if (signedIn) { password = ""; connected = await api.accountEmail(); sync(); }
      else message = "Regarde tes e-mails : clique sur le lien reçu, puis reviens te connecter.";
    } catch (e) { message = String(e); }
    busy = false;
  }

  async function signOut() { await api.accountSignOut(); connected = null; }

  async function remove() {
    busy = true; message = "";
    try { await api.accountDelete(); connected = null; message = "Compte supprimé."; }
    catch (e) { message = String(e); }
    busy = false; confirmDelete = false;
  }
</script>

<section class="card glass">
  <h2>Compte Unison</h2>
  {#if connected}
    <p class="muted">Connecté avec <b>{connected}</b></p>
    <p class="muted">Ton historique, tes favoris et tes playlists se synchronisent avec tes autres appareils.</p>
    {#if syncMessage}<p class="muted">{syncMessage}</p>{/if}
    <div class="actions">
      <button class="btn primary" onclick={sync} disabled={syncing}>{syncing ? "Synchronisation…" : "Synchroniser maintenant"}</button>
      <button class="btn ghost" onclick={signOut}>Se déconnecter</button>
      {#if !confirmDelete}
        <button class="btn danger" disabled={busy} onclick={() => (confirmDelete = true)}>Supprimer mon compte</button>
      {/if}
    </div>
    {#if confirmDelete}
      <p class="muted warn">Ton compte et tout ce qui a été synchronisé (historique, favoris, playlists) seront effacés du serveur, définitivement. Ce qui est sur cet ordinateur reste.</p>
      <div class="actions">
        <button class="btn danger" disabled={busy} onclick={remove}>{busy ? "Suppression…" : "Supprimer définitivement"}</button>
        <button class="btn ghost" disabled={busy} onclick={() => (confirmDelete = false)}>Annuler</button>
      </div>
    {/if}
    {#if message}<p class="muted">{message}</p>{/if}
    <button class="link" type="button" onclick={() => openUrl(PRIVACY_URL)}>Politique de confidentialité</button>
  {:else}
    <p class="muted">Le même compte que sur le téléphone, pour retrouver ta bibliothèque d'un appareil à l'autre.</p>
    <form onsubmit={(e) => { e.preventDefault(); submit(false); }}>
      <input class="field" type="email" bind:value={email} placeholder="E-mail" maxlength="120" autocomplete="username" />
      <input class="field" type="password" bind:value={password} placeholder="Mot de passe (6 caractères minimum)" maxlength="120" autocomplete="current-password" />
      {#if message}<p class="muted">{message}</p>{/if}
      <div class="actions">
        <button class="btn primary" type="submit" disabled={!ready}>{busy ? "Connexion…" : "Se connecter"}</button>
        <button class="btn" type="button" disabled={!ready} onclick={() => submit(true)}>Créer un compte</button>
      </div>
      <p class="muted small">En créant un compte, tu acceptes la politique de confidentialité. Sans compte, rien ne quitte ton ordinateur.</p>
      <button class="link" type="button" onclick={() => openUrl(PRIVACY_URL)}>Politique de confidentialité</button>
    </form>
  {/if}
</section>

<style>
  .card { padding: 26px; border-radius: 22px; margin-bottom: 18px; } h2 { margin-bottom: 4px; } p { margin-bottom: 16px; }
  form { display: flex; flex-direction: column; align-items: flex-start; gap: 10px; }
  form p { margin-bottom: 0; }
  .field { width: 100%; max-width: 360px; background: var(--surface); border: 1px solid var(--line); border-radius: 14px; padding: 12px 16px; font-weight: 650; outline: none; user-select: text; } .field:focus { border-color: var(--c1); }
  .actions { display: flex; gap: 8px; margin-top: 6px; margin-bottom: 12px; }
  .danger { color: #ff6b6b; }
  .warn { max-width: 520px; }
  .small { font-size: 0.85em; }
  .link { background: none; border: 0; padding: 0; color: var(--c1); text-decoration: underline; cursor: pointer; }
</style>
