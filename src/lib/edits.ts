// Geometria dell'editor: riquadro di ritaglio, rotazioni e raddrizzamento. Nessuna dipendenza dal DOM.
// L'ordine delle operazioni è quello di edit.rs: quarti di giro → specchio → raddrizzamento → ritaglio.
import { NO_EDITS, type Edits } from "./api";

/** Rettangolo 0..1 sull'immagine già ruotata e raddrizzata. */
export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Matrice 2×2 nell'ordine di `matrix(a, b, c, d, …)` dei CSS. */
export type Matrix = [number, number, number, number];

export type Geometry = Pick<Edits, "rot" | "flip" | "angle">;

/** Maniglia: combinazione di n/s ed e/w. */
export type Handle = "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw";

export const FULL: Rect = { x: 0, y: 0, w: 1, h: 1 };

/** Lato minimo del riquadro. */
export const MIN_SIDE = 0.05;

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

/** Ordine dei campi fisso (per confrontare come testo) e riquadro intero = nessun ritaglio. */
export function normalize(e: Edits): Edits {
  const out = { ...NO_EDITS, ...e };
  const c = out.crop;
  out.crop = !c || (c.x < 1e-4 && c.y < 1e-4 && c.w > 1 - 1e-4 && c.h > 1 - 1e-4) ? null : { x: c.x, y: c.y, w: c.w, h: c.h };
  return out;
}

export const sameEdits = (a: Edits, b: Edits) => JSON.stringify(normalize(a)) === JSON.stringify(normalize(b));

/** Dimensioni dopo i quarti di giro (il raddrizzamento conserva le proporzioni). */
export function oriented(w: number, h: number, rot: number): [number, number] {
  return rot % 2 ? [h, w] : [w, h];
}

/** Parte di lato che resta dopo il raddrizzamento: il rettangolo più grande con le stesse proporzioni. */
export function straightenScale(w: number, h: number, angle: number): number {
  const a = (Math.abs(angle) * Math.PI) / 180;
  const c = Math.cos(a);
  const s = Math.sin(a);
  return Math.min(w / (w * c + h * s), h / (w * s + h * c));
}

/** Gira di un quarto ciò che si vede, riquadro compreso. */
export function rotateEdits(e: Edits, clockwise: boolean): Edits {
  const c = e.crop;
  // lo specchio viene dopo i quarti di giro: con lo specchio il verso si inverte
  const step = clockwise !== e.flip ? 1 : 3;
  return {
    ...e,
    rot: (e.rot + step) % 4,
    crop: c && (clockwise ? { x: 1 - c.y - c.h, y: c.x, w: c.h, h: c.w } : { x: c.y, y: 1 - c.x - c.w, w: c.h, h: c.w }),
  };
}

/** Specchia in orizzontale ciò che si vede, riquadro compreso. */
export function flipEdits(e: Edits): Edits {
  const c = e.crop;
  return { ...e, flip: !e.flip, angle: e.angle ? -e.angle : 0, crop: c && { ...c, x: 1 - c.x - c.w } };
}

/** Sposta il riquadro senza uscire dall'immagine. */
export function moveRect(r: Rect, dx: number, dy: number): Rect {
  return { ...r, x: clamp(r.x + dx, 0, 1 - r.w), y: clamp(r.y + dy, 0, 1 - r.h) };
}

/**
 * Ridimensiona da una maniglia. `k` = larghezza/altezza in coordinate 0..1 da rispettare, null = libero.
 * Il lato (o l'angolo) opposto resta fermo.
 */
export function resizeRect(r: Rect, handle: Handle, dx: number, dy: number, k: number | null): Rect {
  const west = handle.includes("w");
  const east = handle.includes("e");
  const north = handle.includes("n");
  const south = handle.includes("s");
  const right = r.x + r.w;
  const bottom = r.y + r.h;
  const roomX = west ? right : 1 - r.x;
  const roomY = north ? bottom : 1 - r.y;
  let w = r.w + (east ? dx : west ? -dx : 0);
  let h = r.h + (south ? dy : north ? -dy : 0);

  if (k == null) {
    if (east || west) w = clamp(w, Math.min(MIN_SIDE, roomX), roomX);
    if (north || south) h = clamp(h, Math.min(MIN_SIDE, roomY), roomY);
    return { x: west ? right - w : r.x, y: north ? bottom - h : r.y, w, h };
  }

  const corner = handle.length === 2;
  const horizontal = east || west;
  // sui lati la dimensione che segue può usare tutta l'immagine: il riquadro si ricentra
  const max = corner ? Math.min(roomX, roomY * k) : horizontal ? Math.min(roomX, k) : Math.min(1, roomY * k);
  const min = Math.min(Math.max(MIN_SIDE, MIN_SIDE * k), max);
  w = clamp(corner ? Math.max(w, h * k) : horizontal ? w : h * k, min, max);
  h = w / k;
  const x = west ? right - w : east ? r.x : clamp(r.x + r.w / 2 - w / 2, 0, 1 - w);
  const y = north ? bottom - h : south ? r.y : clamp(r.y + r.h / 2 - h / 2, 0, 1 - h);
  return { x, y, w, h };
}

/** Il riquadro più grande con proporzioni `k`, il più vicino possibile al centro di `r`. */
export function fitRatio(r: Rect, k: number): Rect {
  const w = Math.min(1, k);
  const h = w / k;
  return {
    x: clamp(r.x + r.w / 2 - w / 2, 0, 1 - w),
    y: clamp(r.y + r.h / 2 - h / 2, 0, 1 - h),
    w,
    h,
  };
}

/** Trasformazione attorno al centro dall'originale `w`×`h` all'immagine ruotata, specchiata e raddrizzata. */
function geometryMatrix(g: Geometry, w: number, h: number): Matrix {
  const [ow, oh] = oriented(w, h, g.rot);
  const k = 1 / straightenScale(ow, oh, g.angle);
  // valori esatti per i quarti di giro
  const qc = [1, 0, -1, 0][g.rot % 4];
  const qs = [0, 1, 0, -1][g.rot % 4];
  const m = g.flip ? -1 : 1;
  const a = (g.angle * Math.PI) / 180;
  const c = Math.cos(a) * k;
  const s = Math.sin(a) * k;
  // Rot(angle) · Specchio · Rot(90° × rot)
  return [c * m * qc - s * qs, s * m * qc + c * qs, -c * m * qs - s * qc, -s * m * qs + c * qc];
}

/**
 * Come va trasformata sullo schermo un'anteprima fatta con la geometria `from` per mostrare la geometria `to`:
 * l'anteprima segue subito le dita, in attesa dell'immagine vera. null = già giusta.
 */
export function relativeMatrix(from: Geometry, to: Geometry, w: number, h: number): Matrix | null {
  if (from.rot === to.rot && from.flip === to.flip && from.angle === to.angle) return null;
  const [a, b, c, d] = geometryMatrix(from, w, h);
  const [e, f, g, i] = geometryMatrix(to, w, h);
  const det = a * d - b * c;
  const [ia, ib, ic, id] = [d / det, -b / det, -c / det, a / det];
  return [e * ia + g * ib, f * ia + i * ib, e * ic + g * id, f * ic + i * id];
}
