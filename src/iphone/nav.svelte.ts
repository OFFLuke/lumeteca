// Schermate aperte una sull'altra. Ognuna è una voce della cronologia, così il gesto
// "indietro" di Safari chiude quella in cima.
import type { Asset } from "../lib/api";
import { app } from "../lib/state.svelte";

export type Tab = "library" | "collections" | "map" | "search";
export type Screen =
  /** `items` è una funzione: se i dati cambiano, la griglia aperta li segue */
  | { kind: "grid"; title: string; items: () => Asset[]; start?: "end" }
  | { kind: "people" }
  | { kind: "memories" }
  | { kind: "folder"; id: number }
  | { kind: "viewer"; list: Asset[]; index: number };

class Nav {
  tab = $state<Tab>("library");
  stack = $state.raw<Screen[]>([]);
  /** ultima foto guardata: la griglia da cui veniva la riporta in vista */
  viewed = $state.raw<{ list: Asset[]; index: number } | null>(null);

  #set(stack: Screen[]) {
    this.stack = stack;
    // la mappa condivisa col PC guarda questo campo per sapere se è coperta dal visore
    app.viewer = stack.at(-1)?.kind === "viewer" ? { list: [], index: 0 } : null;
  }

  start() {
    history.replaceState({ depth: 0 }, "");
    const onpop = (e: PopStateEvent) => {
      const depth: number = e.state?.depth ?? 0;
      // "avanti", o voci rimaste da prima di un ricaricamento: quelle schermate non ci sono più
      if (depth > this.stack.length) history.go(this.stack.length - depth);
      else this.#set(this.stack.slice(0, depth));
    };
    window.addEventListener("popstate", onpop);
    return () => window.removeEventListener("popstate", onpop);
  }

  push(s: Screen) {
    this.#set([...this.stack, s]);
    history.pushState({ depth: this.stack.length }, "");
  }

  openViewer = (list: Asset[], index: number) => this.push({ kind: "viewer", list, index });

  back = () => {
    if (this.stack.length) history.back();
  };

  goTab(tab: Tab) {
    this.tab = tab;
    const n = this.stack.length;
    if (!n) return;
    this.#set([]);
    history.go(-n);
  }
}

export const nav = new Nav();
