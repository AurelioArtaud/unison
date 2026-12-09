<script lang="ts">
  import QRCode from "qrcode";
  import { Users, Copy, LogOut, Wifi, Link2, Crown } from "@lucide/svelte";
  import * as api from "$lib/api";
  import { player } from "$lib/player.svelte";
  import { intColor } from "$lib/format";

  let link = $state("");
  let qr = $state("");
  let busy = $state(false);
  const st = $derived(player.together as any);
  const members = $derived(player.snap.members);

  $effect(() => {
    const uri: string | undefined = st.state === "hosting" ? st.joinUri : undefined;
    if (!uri) { qr = ""; return; }
    QRCode.toDataURL(uri, { margin: 1, width: 280, color: { dark: "#0b0b10", light: "#ffffff" } }).then((u) => (qr = u));
  });

  async function host() {
    busy = true;
    try { await api.togetherHost(); } catch (e) { player.toast(String(e)); }
    busy = false;
  }
  async function join() {
    if (!link.trim()) return;
    busy = true;
    try { await api.togetherJoin(link.trim()); link = ""; } catch (e) { player.toast(String(e)); }
    busy = false;
  }
  async function paste() { try { link = await navigator.clipboard.readText(); } catch {} }
  function copy() { navigator.clipboard?.writeText(st.joinUri); player.toast("Lien copié"); }
</script>

<div class="page">
  <div class="page-head">
    <div><h1>Ensemble</h1><p class="muted lead">Écoutez la même musique, au même instant, sur plusieurs appareils du même réseau.</p></div>
  </div>

  {#if st.state === "hosting"}
    <div class="grid">
      <section class="card glass host">
        <div class="tag"><Wifi size={14} />Session ouverte</div>
        <h2>Invite tes amis</h2>
        <p class="muted">Scanne le code avec Unison sur Android, ou envoie le lien à une autre machine.</p>
        {#if qr}<img class="qr" src={qr} alt="QR code de la session" />{/if}
        <div class="linkbox"><code>{st.joinUri}</code><button class="icon-btn" onclick={copy} aria-label="Copier"><Copy size={17} /></button></div>
        <button class="btn" onclick={() => api.togetherLeave()}><LogOut size={17} />Fermer la session</button>
      </section>
      <section class="card glass">
        <h2>Auditeurs · {members.length}</h2>
        <ul class="members">
          {#each members as m (m.id)}
            <li><span class="dot" style="background:{intColor(m.color)}">{m.name.slice(0, 1).toUpperCase()}</span><span class="n">{m.name}</span>{#if m.isHost}<span class="host-tag"><Crown size={13} />Hôte</span>{/if}</li>
          {/each}
        </ul>
      </section>
    </div>
  {:else if st.state === "guest"}
    <section class="card glass wide">
      <div class="tag"><Users size={14} />Connecté</div>
      <h2>Tu écoutes avec {st.hostName}</h2>
      <p class="muted">La lecture reste calée sur l'hôte. Tu peux ajouter des titres à la file commune.</p>
      <ul class="members row">
        {#each members as m (m.id)}<li><span class="dot" style="background:{intColor(m.color)}">{m.name.slice(0, 1).toUpperCase()}</span><span class="n">{m.name}</span></li>{/each}
      </ul>
      <button class="btn" onclick={() => api.togetherLeave()}><LogOut size={17} />Quitter la session</button>
    </section>
  {:else}
    <div class="grid">
      <section class="card glass">
        <div class="ic"><Wifi size={26} /></div>
        <h2>Créer une session</h2>
        <p class="muted">Tu deviens l'hôte : ta musique joue sur tous les appareils connectés, au même instant.</p>
        <button class="btn primary" onclick={host} disabled={busy}>Démarrer</button>
      </section>
      <section class="card glass">
        <div class="ic"><Link2 size={26} /></div>
        <h2>Rejoindre</h2>
        <p class="muted">Colle le lien <code>unison://join?…</code> reçu de l'hôte.</p>
        <div class="join"><input bind:value={link} placeholder="unison://join?…" onkeydown={(e) => e.key === "Enter" && join()} /><button class="btn ghost" onclick={paste}>Coller</button></div>
        <button class="btn primary" onclick={join} disabled={busy || !link.trim()}>Rejoindre</button>
        {#if st.state === "joining"}<p class="muted">Connexion…</p>{/if}
        {#if st.state === "rejected"}<p class="bad">{st.reason}</p>{/if}
        {#if st.state === "lost"}<p class="bad">Connexion perdue avec l'hôte.</p>{/if}
      </section>
    </div>
  {/if}
</div>

<style>
  .lead { margin-top: 6px; max-width: 560px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(340px, 1fr)); gap: 18px; max-width: 980px; }
  .card { padding: 28px; border-radius: 26px; display: flex; flex-direction: column; gap: 12px; align-items: flex-start; } .card.wide { max-width: 640px; }
  .ic { width: 52px; height: 52px; border-radius: 16px; display: grid; place-items: center; background: linear-gradient(135deg, var(--c1), var(--c2)); color: #fff; }
  .tag { display: inline-flex; gap: 7px; align-items: center; padding: 5px 12px; border-radius: 999px; background: color-mix(in srgb, var(--c1) 22%, transparent); color: var(--c1); font-size: 12px; font-weight: 750; }
  .qr { width: 220px; height: 220px; border-radius: 18px; align-self: center; margin: 6px 0; }
  .linkbox { display: flex; align-items: center; gap: 6px; width: 100%; background: var(--surface); border: 1px solid var(--line); border-radius: 14px; padding: 6px 6px 6px 14px; } .linkbox code { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; user-select: text; }
  .members { list-style: none; display: flex; flex-direction: column; gap: 10px; width: 100%; margin-top: 6px; } .members.row { flex-direction: row; flex-wrap: wrap; }
  .members li { display: flex; align-items: center; gap: 12px; } .dot { width: 38px; height: 38px; border-radius: 50%; display: grid; place-items: center; font-weight: 800; color: #fff; text-shadow: 0 1px 4px rgba(0,0,0,0.4); }
  .n { font-weight: 650; } .host-tag { display: inline-flex; gap: 5px; align-items: center; margin-left: auto; font-size: 12px; color: var(--muted); font-weight: 650; }
  .join { display: flex; gap: 6px; width: 100%; } .join input { flex: 1; background: var(--surface); border: 1px solid var(--line); border-radius: 14px; padding: 11px 14px; outline: none; user-select: text; min-width: 0; } .join input:focus { border-color: var(--c1); }
  .bad { color: #ff7a8a; font-weight: 650; } code { background: var(--surface-2); padding: 1px 7px; border-radius: 7px; }
  .btn:disabled { opacity: 0.45; pointer-events: none; }
</style>
