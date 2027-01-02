import { invoke } from "@tauri-apps/api/core";
import { locale, tr } from "./i18n";

/** Elemento compatto della libreria (vedi `AssetLite` in Rust). */
export interface Asset {
  id: number;
  /** ora locale dello scatto in secondi (codificata come UTC) */
  t: number;
  /** 0 foto, 1 video */
  k: number;
  w: number;
  h: number;
  /** flag, vedi F */
  f: number;
  /** durata video in secondi */
  d: number;
  /** versione file, per invalidare la cache */
  v: number;
}

export const F = {
  FAV: 1,
  HIDDEN: 2,
  CLOUD: 4,
  SCREENSHOT: 8,
  SELFIE: 16,
  PANO: 32,
  /** nessuna data di scatto nei metadati: sta in "Senza data", non nel feed */
  NODATE: 64,
  PORTRAIT: 128,
  LONG_EXPOSURE: 256,
  TIMELAPSE: 512,
  SLOW_MOTION: 1024,
  CINEMATIC: 2048,
  BURST: 4096,
  SCREEN_RECORDING: 8192,
  RAW: 16384,
  DUAL_CAMERA: 32768,
  /** in "Eliminati di recente" */
  TRASHED: 65536,
  /** ha modifiche non distruttive */
  EDITED: 131072,
} as const;

export interface LibraryInfo {
  root: string;
  count: number;
  scanning: boolean;
}

/** Volto in una foto (vedi `faces::AssetFace` in Rust); riquadro normalizzato 0..1. */
export interface AssetFace {
  id: number;
  person: number | null;
  name: string | null;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Persona riconosciuta dai volti (vedi `faces::Person` in Rust). */
export interface Person {
  id: number;
  name: string | null;
  /** foto in cui compare */
  count: number;
  /** id del volto da usare come copertina */
  cover: number | null;
}

export interface FaceProgress {
  done: number;
  total: number;
}

export interface Progress {
  phase: "files" | "meta" | "done";
  done: number;
  total: number;
}

export interface AssetDetail {
  id: number;
  path: string;
  name: string;
  ext: string;
  size: number;
  kind: number;
  taken: number;
  width: number;
  height: number;
  duration: number;
  make: string | null;
  model: string | null;
  lens: string | null;
  focal: number | null;
  focal35: number | null;
  fnumber: number | null;
  exposure: string | null;
  iso: number | null;
  lat: number | null;
  lon: number | null;
  cloud: boolean;
  favorite: boolean;
  /** fonte della data: 0 file, 1 EXIF, 2 video, 3 XMP, 4 nome file, 5 EXIF DateTime */
  taken_src: number;
  // Nuovi tipi multimediali
  portrait: boolean;
  long_exposure: boolean;
  timelapse: boolean;
  slow_motion: boolean;
  cinematic: boolean;
  burst: boolean;
  screen_recording: boolean;
  raw: boolean;
  dual_camera: boolean;
  title: string | null;
  caption: string | null;
  /** separate da virgola */
  keywords: string | null;
  /** testo riconosciuto nella foto */
  ocr: string | null;
}

/** Album (vedi `commands::Album` in Rust). kind: 0 album, 1 cartella, 2 album smart */
export interface Album {
  id: number;
  name: string;
  kind: 0 | 1 | 2;
  parent: number | null;
  /** JSON di `Rules` per gli album smart */
  rules: string | null;
  ids: number[];
}

/** Testi e posizione di ogni foto, per ricerca e mappa (vedi `commands::SearchDoc`). */
export interface SearchDoc {
  id: number;
  /** nome del file */
  n: string;
  title: string | null;
  caption: string | null;
  keywords: string | null;
  cam: string | null;
  lat: number | null;
  lon: number | null;
  ocr: string | null;
  /** istante UNIX di eliminazione */
  trashed: number | null;
}

/** Modifiche non distruttive (vedi `edit::Edits` in Rust). Luce e colore da -1 a 1. */
export interface Edits {
  /** quarti di giro in senso orario */
  rot: number;
  flip: boolean;
  /** gradi, -45..45 */
  angle: number;
  /** 0..1 sull'immagine già ruotata e raddrizzata */
  crop: { x: number; y: number; w: number; h: number } | null;
  exposure: number;
  brightness: number;
  contrast: number;
  highlights: number;
  shadows: number;
  black: number;
  saturation: number;
  vibrance: number;
  warmth: number;
  tint: number;
  sharpness: number;
  vignette: number;
  filter: string;
}

export const NO_EDITS: Edits = {
  rot: 0, flip: false, angle: 0, crop: null, exposure: 0, brightness: 0, contrast: 0, highlights: 0, shadows: 0,
  black: 0, saturation: 0, vibrance: 0, warmth: 0, tint: 0, sharpness: 0, vignette: 0, filter: "",
};

export interface ImportSource {
  id: string;
  name: string;
  kind: "drive" | "device";
}

export interface JobProgress {
  /** "import-read" = lettura delle cartelle del telefono, prima della copia */
  job: "export" | "import" | "import-read";
  done: number;
  /** 0 = finito */
  total: number;
  /** file trovati finora, solo in "import-read" */
  found: number;
}

// Su Windows WebView2 espone i protocolli personalizzati come http://<schema>.localhost
/** Accesso alle foto dall'iPhone. */
export interface PhoneStatus {
  enabled: boolean;
  /** contiene la chiave segreta: solo per il codice QR e "Copia link" */
  url: string | null;
  /** indirizzo senza chiave */
  address: string | null;
  error: string | null;
  /** istante UNIX dell'ultimo accesso */
  last_seen: number | null;
}

// (senza Tauri siamo nella pagina per iPhone, servita dal PC)
const BASE = !("__TAURI_INTERNALS__" in window)
  ? "/foto"
  : navigator.userAgent.includes("Windows")
    ? "http://foto.localhost"
    : "foto://localhost";

// `r`: versione del generatore di miniature; cambiarla scavalca la cache della WebView
const R = 3;
export const thumbUrl = (a: Asset, px: number) =>
  `${BASE}/thumb/${a.id}?s=${px <= 256 ? 256 : 512}&v=${a.v}&r=${R}`;
export const previewUrl = (a: Asset) => `${BASE}/preview/${a.id}?v=${a.v}&r=${R}`;
export const originalUrl = (id: number) => `${BASE}/original/${id}`;
/** anteprima (JPEG) dell'originale con queste modifiche applicate; `px` = lato massimo di partenza */
export const editUrl = (id: number, e: Edits, px = 1600) =>
  `${BASE}/edit/${id}?s=${px}&e=${encodeURIComponent(JSON.stringify(e))}`;
export const faceUrl = (faceId: number) => `${BASE}/face/${faceId}`;

export const api = {
  libraryInfo: () => invoke<LibraryInfo | null>("library_info"),
  openLibrary: (path: string) => invoke<void>("open_library", { path }),
  rescan: () => invoke<void>("rescan"),
  listAssets: () => invoke<Asset[]>("list_assets"),
  assetDetail: (id: number) => invoke<AssetDetail>("asset_detail", { id }),
  setFavorite: (id: number, value: boolean) => invoke<void>("set_favorite", { id, value }),
  reveal: (id: number) => invoke<void>("reveal", { id }),
  /** `taken`: ora locale dello scatto codificata come UTC (secondi) */
  setDate: (id: number, taken: number) => invoke<void>("set_date", { id, taken }),
  listPersons: () => invoke<Person[]>("list_persons"),
  personAssets: (id: number) => invoke<number[]>("person_assets", { id }),
  /** restituisce l'id della persona risultante (stesso nome di un'altra = unite) */
  renamePerson: (id: number, name: string) => invoke<number>("rename_person", { id, name }),
  assetFaces: (id: number) => invoke<AssetFace[]>("asset_faces", { id }),
  /** person = null: "non è questa persona" */
  setFacePerson: (face: number, person: number | null) => invoke<void>("set_face_person", { face, person }),
  createPerson: (name: string) => invoke<number>("create_person", { name }),
  /** unisce le persone in una sola e ne restituisce l'id */
  mergePersons: (ids: number[]) => invoke<number>("merge_persons", { ids }),
  listAlbums: () => invoke<Album[]>("list_albums"),
  createAlbum: (name: string, kind: 0 | 1 | 2, parent: number | null, rules: string | null, ids: number[]) =>
    invoke<number>("create_album", { name, kind, parent, rules, ids }),
  updateAlbum: (id: number, name: string, parent: number | null, rules: string | null) =>
    invoke<void>("update_album", { id, name, parent, rules }),
  deleteAlbum: (id: number) => invoke<void>("delete_album", { id }),
  albumAdd: (id: number, ids: number[]) => invoke<void>("album_add", { id, ids }),
  albumRemove: (id: number, ids: number[]) => invoke<void>("album_remove", { id, ids }),
  setFavorites: (ids: number[], value: boolean) => invoke<void>("set_favorites", { ids, value }),
  setHidden: (ids: number[], value: boolean) => invoke<void>("set_hidden", { ids, value }),
  trash: (ids: number[]) => invoke<void>("trash", { ids }),
  restore: (ids: number[]) => invoke<void>("restore", { ids }),
  /** sposta i file (già eliminati) nel Cestino di Windows */
  purge: (ids: number[]) => invoke<number>("purge", { ids }),
  setText: (id: number, title: string, caption: string, keywords: string[]) =>
    invoke<void>("set_text", { id, title, caption, keywords }),
  addKeywords: (ids: number[], words: string[]) => invoke<void>("add_keywords", { ids, words }),
  searchDocs: () => invoke<SearchDoc[]>("search_docs"),
  /** coppie [foto, persona] */
  personLinks: () => invoke<[number, number][]>("person_links"),
  /** gruppi di duplicati, per prima la foto da tenere */
  duplicateGroups: () => invoke<number[][]>("duplicate_groups"),
  mergeDuplicates: (keep: number, others: number[]) => invoke<void>("merge_duplicates", { keep, others }),
  getEdits: (id: number) => invoke<Edits>("get_edits", { id }),
  /** NO_EDITS = torna all'originale */
  saveEdits: (id: number, edits: Edits) => invoke<void>("save_edits", { id, edits }),
  autoEdits: (id: number) => invoke<Edits>("auto_edits", { id }),
  copyFiles: (ids: number[]) => invoke<void>("copy_files", { ids }),
  /** da chiamare col pulsante del mouse premuto: parte il trascinamento di Windows */
  dragFiles: (ids: number[]) => invoke<void>("drag_files", { ids }),
  exportFiles: (ids: number[], dir: string, options: { format: "original" | "jpeg"; quality: number; max: number }) =>
    invoke<{ done: number; errors: string[] }>("export_files", { ids, dir, options }),
  importSources: () => invoke<ImportSource[]>("import_sources"),
  importFiles: (source: ImportSource | null, paths: string[]) =>
    invoke<{ imported: number; skipped: number; failed: number }>("import_files", { source, paths }),
  mediaExtensions: () => invoke<string[]>("media_extensions"),
  openLink: (what: "project" | "releases" | "issues" | "sponsors" | "kofi" | "licenses") => invoke<void>("open_link", { what }),
  /** versione più nuova di questa, se c'è */
  updateCheck: () => invoke<string | null>("update_check"),
  updateDownload: () => invoke<void>("update_download"),
  /** avvia l'installer scaricato e chiude l'app */
  updateInstall: () => invoke<void>("update_install"),
  phoneStatus: () => invoke<PhoneStatus>("phone_status"),
  phoneSet: (enabled: boolean) => invoke<PhoneStatus>("phone_set", { enabled }),
  /** cambia la chiave: tutti i telefoni devono inquadrare il nuovo codice */
  phoneRevoke: () => invoke<PhoneStatus>("phone_revoke"),
};
