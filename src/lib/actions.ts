// Azioni sulle foto, usate da griglia, menu e visore: aggiornano il catalogo e subito l'interfaccia.
import { api, F, type Album, type Asset, type ImportSource } from "./api";
import { plural } from "./format";
import { app, selected } from "./state.svelte";
import { refreshDocs } from "./docs.svelte";
import { refreshPersons } from "./people";
import { evalRules } from "./search";
import { tr, trError } from "./i18n";

const photos = (n: number) => plural(n, "elemento", "elementi");

export function fail(e: unknown) {
  app.toast = { text: trError(e) };
}

/** Esegue un'azione mostrando l'eventuale errore. Restituisce se è riuscita. */
export async function run(f: () => Promise<unknown>): Promise<boolean> {
  try {
    await f();
    return true;
  } catch (e) {
    fail(e);
    return false;
  }
}

function setFlag(ids: number[], flag: number, on: boolean) {
  const set = new Set(ids);
  for (const a of app.assets) if (set.has(a.id)) a.f = on ? a.f | flag : a.f & ~flag;
}

export function clearSelection() {
  selected.clear();
  app.selecting = false;
}

/** Finita un'azione sulla selezione la si svuota; quella su un'altra foto (clic destro) non la tocca. */
function release(ids: number[]) {
  if (ids.some((id) => selected.has(id))) clearSelection();
}

export async function setFavorites(ids: number[], on: boolean) {
  if (await run(() => api.setFavorites(ids, on))) setFlag(ids, F.FAV, on);
}

export async function setHidden(ids: number[], on: boolean) {
  if (!(await run(() => api.setHidden(ids, on)))) return;
  setFlag(ids, F.HIDDEN, on);
  release(ids);
  refreshPersons();
  app.toast = {
    text: on ? tr("{0} nella sezione Nascoste", photos(ids.length)) : tr("{0} di nuovo in Libreria", photos(ids.length)),
    undo: () => setHidden(ids, !on),
  };
}

export async function trash(ids: number[]) {
  if (!(await run(() => api.trash(ids)))) return;
  setFlag(ids, F.TRASHED, true);
  release(ids);
  refreshPersons();
  refreshDocs();
  app.toast = { text: tr("{0} in Eliminati di recente", photos(ids.length)), undo: () => restore(ids) };
}

export async function restore(ids: number[]) {
  if (!(await run(() => api.restore(ids)))) return;
  setFlag(ids, F.TRASHED, false);
  release(ids);
  refreshPersons();
  refreshDocs();
  app.toast = { text: tr("{0} di nuovo in Libreria", photos(ids.length)) };
}

/** Chiede conferma, poi sposta i file nel Cestino di Windows. */
export function purge(ids: number[]) {
  app.dialog = {
    kind: "confirm",
    title: tr("Eliminare {0}?", photos(ids.length)),
    text: tr("I file originali vengono spostati nel Cestino di Windows. Da lì si possono ancora recuperare finché non lo svuoti, ma preferiti, album e modifiche andranno persi."),
    action: tr("Sposta nel Cestino"),
    danger: true,
    run: async () => {
      const ok = await run(() => api.purge(ids));
      // anche se qualche file non si è spostato, gli altri non ci sono più
      await run(async () => {
        app.assets = await api.listAssets();
        await refreshAlbums();
      });
      release(ids);
      refreshPersons();
      if (ok) app.toast = { text: tr("{0} nel Cestino di Windows", photos(ids.length)) };
    },
  };
}

export async function refreshAlbums() {
  app.albums = await api.listAlbums();
}

export async function addToAlbum(album: number, ids: number[]) {
  if (!(await run(() => api.albumAdd(album, ids)))) return;
  await refreshAlbums();
  const name = app.albums.find((a) => a.id === album)?.name ?? "";
  release(ids);
  app.toast = { text: tr("{0} in “{1}”", photos(ids.length), name) };
}

export async function removeFromAlbum(album: number, ids: number[]) {
  if (!(await run(() => api.albumRemove(album, ids)))) return;
  await refreshAlbums();
  release(ids);
  app.toast = { text: tr("{0} dall'album", plural(ids.length, "elemento tolto", "elementi tolti")), undo: () => addToAlbum(album, ids) };
}

export async function copyFiles(ids: number[]) {
  if (await run(() => api.copyFiles(ids))) app.toast = { text: tr("{0} negli Appunti", photos(ids.length)) };
}

/** Ricarica una foto dopo una modifica: cambiano versione, dimensioni e flag. */
export async function reloadAssets(): Promise<Asset[]> {
  app.assets = await api.listAssets();
  return app.assets;
}

/** Foto di un album in ordine di data; una cartella mostra tutto quello che contiene. */
export function albumAssets(album: Album, assets: Asset[]): Asset[] {
  if (album.kind === 2) {
    try {
      return evalRules(JSON.parse(album.rules ?? ""), assets);
    } catch {
      return [];
    }
  }
  const ids = new Set(album.ids);
  if (album.kind === 1) {
    for (const child of app.albums) {
      if (child.parent === album.id) for (const a of albumAssets(child, assets)) ids.add(a.id);
    }
  }
  return assets.filter((a) => ids.has(a.id));
}

export function deleteAlbum(album: Album) {
  app.dialog = {
    kind: "confirm",
    title: album.kind === 1 ? tr("Eliminare la cartella “{0}”?", album.name) : tr("Eliminare l'album “{0}”?", album.name),
    text:
      album.kind === 1
        ? tr("Gli album che contiene salgono di un livello. Le foto restano in Libreria.")
        : tr("Le foto restano in Libreria."),
    action: tr("Elimina"),
    danger: true,
    run: async () => {
      if (!(await run(() => api.deleteAlbum(album.id)))) return;
      if (app.section === "album" && app.album === album.id) {
        app.section = "library";
        app.album = null;
      }
      await refreshAlbums();
    },
  };
}

/** Importa e restituisce il riepilogo da mostrare. */
export async function importFiles(source: ImportSource | null, paths: string[]): Promise<string> {
  const r = await api.importFiles(source, paths);
  const parts = [plural(r.imported, "elemento importato", "elementi importati")];
  if (r.skipped) parts.push(plural(r.skipped, "già presente", "già presenti"));
  if (r.failed) parts.push(plural(r.failed, "non riuscito", "non riusciti"));
  return parts.join(", ");
}

/** File trascinati nella finestra da Esplora file. */
export function importDropped(paths: string[]) {
  if (app.job) {
    app.toast = { text: tr("Attendi la fine dell'operazione in corso, poi riprova") };
    return;
  }
  app.dialog = {
    kind: "confirm",
    title: tr("Importare {0}?", photos(paths.length)),
    text: tr("Foto e video vengono copiati nella libreria. Gli originali restano dove sono e quelli già presenti si saltano."),
    action: tr("Importa"),
    run: () => {
      // la copia può durare: il dialogo si chiude e l'avanzamento sta nella barra laterale
      run(async () => (app.toast = { text: await importFiles(null, paths) }));
    },
  };
}

export interface MenuEntry {
  label: string;
  icon: string;
  danger?: boolean;
  run: () => void;
}

/** Voci di barra di selezione e menu contestuale, secondo la sezione aperta. */
export function photoActions(ids: number[]): MenuEntry[] {
  if (app.section === "trash") {
    return [
      { label: tr("Recupera"), icon: "restore", run: () => restore(ids) },
      { label: tr("Elimina definitivamente…"), icon: "trash", danger: true, run: () => purge(ids) },
    ];
  }
  const set = new Set(ids);
  const fav = !app.assets.some((a) => set.has(a.id) && !(a.f & F.FAV));
  const album = app.section === "album" ? app.albums.find((a) => a.id === app.album) : undefined;
  const out: MenuEntry[] = [
    {
      label: fav ? tr("Togli dai preferiti") : tr("Aggiungi ai preferiti"),
      icon: "heart",
      run: () => setFavorites(ids, !fav),
    },
    { label: tr("Aggiungi ad album…"), icon: "album", run: () => (app.dialog = { kind: "add-to-album", ids }) },
    { label: tr("Aggiungi parole chiave…"), icon: "tag", run: () => (app.dialog = { kind: "keywords", ids }) },
    { label: tr("Esporta…"), icon: "export", run: () => (app.dialog = { kind: "export", ids }) },
    { label: tr("Copia"), icon: "copy", run: () => copyFiles(ids) },
  ];
  if (album?.kind === 0) {
    out.push({ label: tr("Togli dall'album"), icon: "minus", run: () => removeFromAlbum(album.id, ids) });
  }
  out.push(
    app.section === "hidden"
      ? { label: tr("Mostra in Libreria"), icon: "eye", run: () => setHidden(ids, false) }
      : { label: tr("Nascondi"), icon: "hide", run: () => setHidden(ids, true) },
    { label: tr("Elimina"), icon: "trash", danger: true, run: () => trash(ids) },
  );
  return out;
}

// ------------------------------------------------------------- selezione nelle griglie

/** Con una selezione in corso un clic sceglie invece di aprire. */
export const inSelection = () => app.selecting || selected.size > 0;

/** ultima foto scelta: da qui parte l'intervallo di Maiusc+clic */
let anchor: number | null = null;
/** il clic che chiude un trascinamento non deve aprire né scegliere nulla */
let dragged = false;

/** Clic su una miniatura: sceglie oppure apre. */
export function clickThumb(e: MouseEvent, items: Asset[], index: number, open: (index: number) => void) {
  // detail 0 = clic dalla tastiera, che non segue mai un trascinamento
  if (dragged && e.detail > 0) return;
  const id = items[index].id;
  if (e.shiftKey) {
    const from = selected.size ? items.findIndex((a) => a.id === anchor) : -1;
    if (from >= 0) {
      for (let i = Math.min(from, index); i <= Math.max(from, index); i++) selected.add(items[i].id);
    } else {
      selected.add(id);
      anchor = id;
    }
  } else if (e.ctrlKey || e.metaKey || inSelection()) {
    if (!selected.delete(id)) selected.add(id);
    anchor = id;
  } else {
    open(index);
  }
}

/** Pixel di movimento oltre i quali un clic diventa un trascinamento. */
const THRESHOLD = 6;
/** Fascia vicino ai bordi in cui il rettangolo fa scorrere la griglia. */
const EDGE = 50;

/**
 * Da applicare al contenitore che scorre: rettangolo di selezione, trascinamento dei file fuori
 * dalla finestra e menu contestuale. `hit` restituisce le foto dentro un rettangolo, in coordinate
 * del primo figlio (il contenuto alto quanto tutta la griglia: le celle fuori schermo non esistono).
 */
export function selectable(
  node: HTMLElement,
  hit: (x0: number, y0: number, x1: number, y1: number) => number[],
) {
  const idOf = (e: Event) => {
    const el = (e.target as Element).closest<HTMLElement>("[data-id]");
    return el ? Number(el.dataset.id) : null;
  };
  let stop = () => {};

  function down(e: PointerEvent) {
    stop();
    dragged = false;
    const box = node.getBoundingClientRect();
    if (e.button !== 0 || e.pointerType !== "mouse" || e.clientX >= box.left + node.clientWidth) return;
    const id = idOf(e);
    if (id === null && (e.target as Element).closest("button")) return;
    const content = node.firstElementChild as HTMLElement;
    const origin = content.getBoundingClientRect();
    const clamp = (v: number, max: number) => Math.max(0, Math.min(max, v));
    const x = clamp(e.clientX - origin.left, origin.width), y = clamp(e.clientY - origin.top, origin.height);
    let last = e;
    let band: HTMLElement | null = null;
    let frame = 0;
    let drawn = "";
    let base = new Set<number>();
    let inside = new Set<number>();

    function update() {
      frame = requestAnimationFrame(update);
      const top = box.top + (parseFloat(getComputedStyle(node).paddingTop) || 0);
      const over = last.clientY < top + EDGE ? last.clientY - top - EDGE : Math.max(0, last.clientY - box.bottom + EDGE);
      if (over) node.scrollTop += over / 3;
      const o = content.getBoundingClientRect();
      const px = clamp(last.clientX - o.left, o.width);
      const py = clamp(last.clientY - o.top, o.height);
      const x0 = Math.min(x, px), y0 = Math.min(y, py), x1 = Math.max(x, px), y1 = Math.max(y, py);
      const css = `left:${x0}px;top:${y0}px;width:${x1 - x0}px;height:${y1 - y0}px`;
      if (css === drawn) return;
      band!.style.cssText = drawn = css;
      const now = new Set(hit(x0, y0, x1, y1));
      for (const i of inside) if (!now.has(i) && !base.has(i)) selected.delete(i);
      for (const i of now) if (!inside.has(i)) selected.add(i);
      inside = now;
    }

    function move(ev: PointerEvent) {
      last = ev;
      if (band || Math.hypot(ev.clientX - e.clientX, ev.clientY - e.clientY) < THRESHOLD) return;
      dragged = true;
      // una foto scelta (o qualunque foto fuori dalla selezione) si porta fuori, il resto traccia il rettangolo
      if (id !== null && (selected.has(id) || !inSelection())) {
        stop();
        const ids = selected.has(id) ? [...selected] : [id];
        run(() => api.dragFiles(ids));
        return;
      }
      node.setPointerCapture(ev.pointerId);
      base = new Set(selected);
      band = document.createElement("div");
      band.className = "select-band";
      content.append(band);
      update();
    }

    stop = () => {
      cancelAnimationFrame(frame);
      band?.remove();
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", stop);
      window.removeEventListener("pointercancel", stop);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", stop);
    window.addEventListener("pointercancel", stop);
  }

  function menu(e: MouseEvent) {
    e.preventDefault();
    const id = idOf(e);
    if (id !== null) app.menu = { x: e.clientX, y: e.clientY, ids: selected.has(id) ? [...selected] : [id] };
  }

  node.addEventListener("pointerdown", down);
  node.addEventListener("contextmenu", menu);
  return {
    destroy() {
      stop();
      node.removeEventListener("pointerdown", down);
      node.removeEventListener("contextmenu", menu);
    },
  };
}
