<script lang="ts">
  import { onMount } from "svelte";
  import * as api from "$lib/api";

  let connected = $state<string | null>(null);
  let email = $state("");
  let password = $state("");
  let busy = $state(false);
  let message = $state("");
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
    </div>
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
    </form>
  {/if}
</section>

<style>
  .card { padding: 26px; border-radius: 22px; margin-bottom: 18px; } h2 { margin-bottom: 4px; } p { margin-bottom: 16px; }
  form { display: flex; flex-direction: column; align-items: flex-start; gap: 10px; }
  form p { margin-bottom: 0; }
  .field { width: 100%; max-width: 360px; background: var(--surface); border: 1px solid var(--line); border-radius: 14px; padding: 12px 16px; font-weight: 650; outline: none; user-select: text; } .field:focus { border-color: var(--c1); }
  .actions { display: flex; gap: 8px; margin-top: 6px; }
</style>
