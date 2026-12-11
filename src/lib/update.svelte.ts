import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { player } from "./player.svelte";

export interface Available { version: string; notes: string; page: string; installable: boolean }

class UpdateStore {
  available = $state<Available | null>(null);
  checking = $state(false);
  /** Avancement de l'installation, de 0 à 1 ; null quand rien n'est en cours. */
  progress = $state<number | null>(null);
  /** Bandeau fermé : on n'insiste plus jusqu'au prochain lancement. */
  dismissed = $state(false);

  /** `manual` : annonce aussi « à jour » et les erreurs réseau. */
  async check(manual = false) {
    if (this.checking || this.progress !== null) return;
    this.checking = true;
    try {
      this.available = await invoke<Available | null>("check_update");
      if (manual) {
        this.dismissed = false;
        if (!this.available) player.toast("Unison est à jour");
      }
    } catch (e) {
      if (manual) player.toast(String(e));
    }
    this.checking = false;
  }

  async install() {
    const a = this.available;
    if (!a || this.progress !== null) return;
    if (!a.installable) return openUrl(a.page);
    this.progress = 0;
    const stop = await listen<number>("update-progress", (e) => (this.progress = e.payload));
    try {
      // En cas de succès, Unison redémarre.
      await invoke("install_update");
    } catch (e) {
      player.toast("Mise à jour impossible : " + e);
    }
    stop();
    this.progress = null;
  }
}

export const update = new UpdateStore();
