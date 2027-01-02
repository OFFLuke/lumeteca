import { SvelteSet } from "svelte/reactivity";
import { F, type Album, type Asset, type FaceProgress, type JobProgress, type LibraryInfo, type Person, type Progress } from "./api";
import { tr } from "./i18n";

export type Section =
  | "library" | "favorites" | "people" | "videos" | "selfies" | "screenshots" | "panoramas" | "portraits" | "long-exposure" | "timelapse" | "slow-motion" | "cinematic" | "bursts" | "screen-recordings" | "raw" | "dual-camera" | "nodate"
  | "places" | "memories" | "album" | "search" | "duplicates" | "hidden" | "trash";
export type View = "years" | "months" | "days" | "all";

/** Gli elementi senza data di scatto stanno solo in "Senza data", finché non gliene dai una. */
const dated = (a: Asset) => !(a.f & (F.NODATE | F.HIDDEN | F.TRASHED));
/** Né nascosta né eliminata: si può mostrare fuori dalle sezioni apposite. */
export const shown = (a: Asset) => !(a.f & (F.HIDDEN | F.TRASHED));

export const SECTIONS: Record<Section, { label: string; test: (a: Asset) => boolean }> = {
  library: { label: tr("Libreria"), test: dated },
  favorites: { label: tr("Preferiti"), test: (a) => dated(a) && !!(a.f & F.FAV) },
  // le foto di una persona arrivano da `app.personIds`, non da un flag
  people: { label: tr("Persone"), test: () => false },
  videos: { label: tr("Video"), test: (a) => dated(a) && a.k === 1 },
  selfies: { label: tr("Selfie"), test: (a) => dated(a) && !!(a.f & F.SELFIE) },
  screenshots: { label: tr("Istantanee schermo"), test: (a) => dated(a) && !!(a.f & F.SCREENSHOT) },
  panoramas: { label: tr("Panoramiche"), test: (a) => dated(a) && !!(a.f & F.PANO) },
  portraits: { label: tr("Ritratti"), test: (a) => dated(a) && !!(a.f & F.PORTRAIT) },
  "long-exposure": { label: tr("Lunga Esposizione"), test: (a) => dated(a) && !!(a.f & F.LONG_EXPOSURE) },
  timelapse: { label: tr("Time-lapse"), test: (a) => dated(a) && !!(a.f & F.TIMELAPSE) },
  "slow-motion": { label: tr("Slow Motion"), test: (a) => dated(a) && !!(a.f & F.SLOW_MOTION) },
  cinematic: { label: tr("Cinema"), test: (a) => dated(a) && !!(a.f & F.CINEMATIC) },
  bursts: { label: tr("Sequenze"), test: (a) => dated(a) && !!(a.f & F.BURST) },
  "screen-recordings": { label: tr("Registrazioni schermo"), test: (a) => dated(a) && !!(a.f & F.SCREEN_RECORDING) },
  raw: { label: "RAW", test: (a) => dated(a) && !!(a.f & F.RAW) },
  "dual-camera": { label: tr("Acquisizione doppia"), test: (a) => dated(a) && !!(a.f & F.DUAL_CAMERA) },
  nodate: { label: tr("Senza data"), test: (a) => shown(a) && !!(a.f & F.NODATE) },
  places: { label: tr("Luoghi"), test: () => false },
  memories: { label: tr("Ricordi"), test: () => false },
  // contenuto calcolato: vedi `app.album` e `app.query`
  album: { label: tr("Album"), test: () => false },
  search: { label: tr("Ricerca"), test: () => false },
  duplicates: { label: tr("Duplicati"), test: () => false },
  hidden: { label: tr("Nascoste"), test: (a) => !!(a.f & F.HIDDEN) && !(a.f & F.TRASHED) },
  trash: { label: tr("Eliminati di recente"), test: (a) => !!(a.f & F.TRASHED) },
};

/** Lato delle miniature per i livelli di zoom di "Tutte le foto". */
export const ZOOM_TILES = [56, 84, 120, 170, 240, 340];

export function loadFlag(key: string, fallback = false) {
  try {
    const v = localStorage.getItem(key);
    return v === null ? fallback : v === "1";
  } catch {
    return fallback;
  }
}

export function saveFlag(key: string, on: boolean) {
  try {
    localStorage.setItem(key, on ? "1" : "0");
  } catch {}
}

const VIEW = "foto.view";

/** Vista con cui si apre la Libreria. */
export function savedView(): View {
  try {
    const v = localStorage.getItem(VIEW);
    return v === "years" || v === "months" || v === "days" ? v : "all";
  } catch {
    return "all";
  }
}

export function saveView(v: View) {
  try {
    localStorage.setItem(VIEW, v);
  } catch {}
}

export type Dialog =
  | { kind: "export"; ids: number[] }
  | { kind: "import" }
  | { kind: "phone" }
  | { kind: "about" }
  | { kind: "settings" }
  /** crea un album (con le foto `ids`), una cartella o un album smart; `edit` = modifica quello esistente */
  | { kind: "album"; albumKind: 0 | 1 | 2; ids: number[]; edit?: Album }
  | { kind: "add-to-album"; ids: number[] }
  | { kind: "keywords"; ids: number[] }
  | { kind: "confirm"; title: string; text: string; action: string; danger?: boolean; run: () => void | Promise<void> };

/** Foto selezionate nella griglia. */
export const selected = new SvelteSet<number>();

export const app = $state({
  lib: null as LibraryInfo | null,
  ready: false,
  assets: [] as Asset[],
  section: "library" as Section,
  view: savedView(),
  zoom: 2,
  /** griglia con le proporzioni originali invece dei quadrati ritagliati */
  aspect: loadFlag("foto.aspect"),
  /** striscia di miniature sotto la foto aperta */
  filmstrip: loadFlag("foto.filmstrip", true),
  progress: null as Progress | null,
  /** analisi dei volti in sottofondo */
  faceProgress: null as FaceProgress | null,
  persons: [] as Person[],
  /** persona aperta nella sezione Persone */
  person: null as number | null,
  /** id delle foto in cui compare la persona aperta */
  personIds: null as Set<number> | null,
  error: null as string | null,
  /** visualizzatore aperto: lista corrente + indice */
  viewer: null as { list: Asset[]; index: number } | null,
  /** modalità selezione: un clic sceglie invece di aprire */
  selecting: false,
  albums: [] as Album[],
  /** album aperto (sezione "album") */
  album: null as number | null,
  /** testo cercato (sezione "search") */
  query: "",
  dialog: null as Dialog | null,
  /** menu contestuale aperto su queste foto */
  menu: null as { x: number; y: number; ids: number[] } | null,
  /** foto aperta nell'editor, sopra il visore */
  editing: null as Asset | null,
  slideshow: null as { list: Asset[]; index: number } | null,
  toast: null as { text: string; undo?: () => void | Promise<void> } | null,
  job: null as JobProgress | null,
  analysis: null as { done: number; total: number } | null,
  /** richiesta di scorrere una vista fino a un istante */
  scrollTo: null as { view: View; t: number } | null,
});

export function goTo(view: View, t: number) {
  app.scrollTo = { view, t };
  app.view = view;
}
