import type { Track } from "./types";

/** Retrait de la liste affichée. `run` reçoit d'un coup tous les éléments choisis qui la partagent. */
export interface Removal<T = any> {
  label: string;
  item: T;
  run: (items: T[]) => Promise<void> | void;
}

export interface Row {
  el: HTMLElement;
  track: () => Track;
  removal: () => Removal | undefined;
}

/** Sélection multiple de titres : Ctrl + clic pour ajouter, Maj + clic pour une plage. */
class SelectionStore {
  keys = $state<ReadonlySet<number>>(new Set());
  count = $derived(this.keys.size);
  private rows = new Map<number, Row>();
  private anchor: number | null = null;
  private next = 0;

  register(row: Row): { key: number; remove: () => void } {
    const key = ++this.next;
    this.rows.set(key, row);
    return {
      key,
      remove: () => {
        this.rows.delete(key);
        if (this.anchor === key) this.anchor = null;
        if (this.keys.has(key)) this.keys = new Set([...this.keys].filter((k) => k !== key));
      },
    };
  }

  /** Lignes dans l'ordre où elles sont affichées. */
  private ordered(): [number, Row][] {
    return [...this.rows].sort(([, a], [, b]) => (a.el.compareDocumentPosition(b.el) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1));
  }

  toggle(key: number) {
    const next = new Set(this.keys);
    if (!next.delete(key)) next.add(key);
    this.keys = next;
    this.anchor = key;
  }

  /** Ajoute tout ce qui se trouve entre le dernier titre cliqué et celui-ci. */
  extend(key: number) {
    const order = this.ordered().map(([k]) => k);
    const from = this.anchor === null ? -1 : order.indexOf(this.anchor);
    const to = order.indexOf(key);
    if (from < 0 || to < 0) return this.toggle(key);
    this.keys = new Set([...this.keys, ...order.slice(Math.min(from, to), Math.max(from, to) + 1)]);
  }

  all() {
    this.keys = new Set(this.rows.keys());
  }

  clear() {
    this.keys = new Set();
    this.anchor = null;
  }

  private chosen(): Row[] {
    return this.ordered().filter(([k]) => this.keys.has(k)).map(([, r]) => r);
  }

  /** Titres choisis, dans l'ordre de la liste, sans doublon. */
  tracks(): Track[] {
    return [...new Map(this.chosen().map((r) => [r.track().id, r.track()])).values()];
  }

  /** Retrait possible seulement si tous les titres choisis viennent de la même liste. */
  removal(): { label: string; run: () => Promise<void> } | null {
    const all = this.chosen().map((r) => r.removal());
    const first = all[0];
    if (!first || !all.every((r) => r?.run === first.run)) return null;
    return { label: first.label, run: async () => await first.run(all.map((r) => r!.item)) };
  }
}

export const selection = new SelectionStore();
