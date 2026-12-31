// Dati della libreria, letti dal PC in una volta sola.
import { api, type Album, type Asset, type Person, type SearchDoc } from "../lib/api";
import { refreshDocs } from "../lib/docs.svelte";
import { app } from "../lib/state.svelte";
import { tr } from "../lib/i18n";

interface Payload {
  name: string;
  assets: Asset[];
  docs: SearchDoc[];
  links: [number, number][];
  persons: Person[];
  albums: Album[];
}

export const data = $state({
  /** "locked": il PC non riconosce più questo telefono */
  status: "loading" as "loading" | "ready" | "locked" | "offline",
  /** qualcosa è già stato caricato: resta visibile anche se il PC non risponde */
  loaded: false,
  busy: false,
});

class Library {
  /** in ordine di data; copie semplici, non reattive: sono migliaia e si scorrono spesso */
  all = $state.raw<Asset[]>([]);
}
export const library = new Library();

let etag: string | null = null;
let last = 0;

export async function load() {
  if (data.busy) return;
  data.busy = true;
  try {
    const r = await fetch("/api/libreria", { cache: "no-cache", signal: AbortSignal.timeout(60_000) });
    if (r.status === 401) {
      data.status = "locked";
      return;
    }
    if (!r.ok) throw new Error(String(r.status));
    const tag = r.headers.get("ETag");
    if (!data.loaded || !tag || tag !== etag) {
      const p: Payload = await r.json();
      // i moduli condivisi col PC leggono testi e persone da `api`: qui arrivano già insieme al resto
      api.searchDocs = async () => p.docs;
      api.personLinks = async () => p.links;
      app.persons = p.persons;
      app.albums = p.albums;
      app.assets = p.assets;
      library.all = p.assets;
      await refreshDocs();
      etag = tag;
    }
    last = Date.now();
    data.loaded = true;
    data.status = "ready";
  } catch {
    data.status = "offline";
  } finally {
    data.busy = false;
  }
}

/** Tornando sulla pagina dopo un po' si controlla se sul PC è cambiato qualcosa. */
export function refreshOnReturn() {
  const check = () => {
    if (document.visibilityState === "visible" && (data.status !== "ready" || Date.now() - last > 60_000)) load();
  };
  document.addEventListener("visibilitychange", check);
  window.addEventListener("online", check);
  return () => {
    document.removeEventListener("visibilitychange", check);
    window.removeEventListener("online", check);
  };
}
