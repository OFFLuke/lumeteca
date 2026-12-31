// Ricerca e regole degli album smart. Lavora sui dati di `docs`.
import { F, type Asset, type SearchDoc } from "./api";
import { docs, docsVersion } from "./docs.svelte";
import { placeOf } from "./places";
import { app, SECTIONS, type Section } from "./state.svelte";

export type RuleField =
  | "person" | "date" | "type" | "favorite" | "name" | "title" | "caption" | "keyword" | "camera" | "place" | "text" | "edited";
export interface Rule {
  field: RuleField;
  op: "is" | "not" | "contains" | "before" | "after" | "between";
  /** persona: id; data: AAAA-MM-GG; tipo: `Section`; altrimenti testo o "1"/"0" */
  value: string;
  value2?: string;
}
export interface Rules {
  /** true = tutte le condizioni, false = almeno una */
  all: boolean;
  rules: Rule[];
}

// ------------------------------------------------------------------ indice testuale

/** Minuscolo, senza accenti, parole separate da uno spazio e con uno spazio ai lati:
 *  " parola" trova un inizio di parola, " parola " una parola intera. */
export const norm = (s: string) =>
  ` ${s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ").trim()} `;

interface Entry {
  doc: SearchDoc;
  name: string;
  title: string;
  caption: string;
  keywords: string[];
  cam: string;
  city: string;
  country: string;
  ocr: string;
  /** testi scritti o scelti dall'utente, più il luogo */
  own: string;
  /** tutto quello che si può cercare */
  all: string;
  /** nomi del luogo e parole chiave come vanno mostrati nei suggerimenti */
  labels: { places: string[]; keywords: string[] };
}

function entryOf(d: SearchDoc): Entry {
  const place = d.lat != null && d.lon != null ? placeOf(d.lat, d.lon) : null;
  const labels = {
    places: place ? [...new Set([place.city, place.country].filter(Boolean))] : [],
    keywords: (d.keywords ?? "").split(",").map((k) => k.trim()).filter(Boolean),
  };
  const e = {
    doc: d,
    name: norm(d.n),
    title: norm(d.title ?? ""),
    caption: norm(d.caption ?? ""),
    keywords: labels.keywords.map(norm),
    cam: norm(d.cam ?? ""),
    city: norm(place?.city ?? ""),
    country: norm(place?.country ?? ""),
    ocr: norm(d.ocr ?? ""),
  };
  // l'a capo separa i campi: una frase non può stare a cavallo di due
  const own = [e.title, e.caption, ...e.keywords, e.city, e.country].join("\n");
  return { ...e, own, all: [own, e.name, e.cam, e.ocr].join("\n"), labels };
}

const sameTexts = (a: SearchDoc, b: SearchDoc) =>
  a.n === b.n && a.title === b.title && a.caption === b.caption && a.keywords === b.keywords &&
  a.cam === b.cam && a.lat === b.lat && a.lon === b.lon && a.ocr === b.ocr;

let index = new Map<number, Entry>();
let indexVersion = -1;

/** Indice dei testi, ricostruito solo quando cambiano i dati. */
function textIndex() {
  const v = docsVersion();
  if (v !== indexVersion) {
    const old = index;
    index = new Map();
    for (const d of docs.byId.values()) {
      // di solito cambiano poche foto: le altre voci si riusano
      const e = old.get(d.id);
      index.set(d.id, e && sameTexts(e.doc, d) ? e : entryOf(d));
    }
    indexVersion = v;
  }
  return index;
}

// --------------------------------------------------------------------------- date

export const MONTHS = [
  "gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno",
  "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre",
];
/** mesi interi (0 = gennaio) */
const SEASONS: Record<string, number[]> = { primavera: [2, 3, 4], estate: [5, 6, 7], autunno: [8, 9, 10], inverno: [11, 0, 1] };
/** [mese, giorno] */
const FEASTS: Record<string, [number, number][]> = {
  natale: [[11, 24], [11, 25], [11, 26]],
  capodanno: [[11, 31], [0, 1]],
  ferragosto: [[7, 15]],
  halloween: [[9, 31]],
  "san valentino": [[1, 14]],
};

const DAY = 86400;
const dayOf = (t: number) => Math.floor(t / DAY);
const dayNumber = (y: number, m: number, d: number) => Date.UTC(y, m, d) / 1000 / DAY;

/** Oggi nella stessa codifica di `Asset.t`: ora locale scritta come UTC. */
export function today() {
  const n = new Date();
  return dayNumber(n.getFullYear(), n.getMonth(), n.getDate());
}

/** Primo e ultimo giorno (compresi) delle espressioni relative a oggi. */
function relativeDays(phrase: string): [number, number] | null {
  const now = today();
  const d = new Date(now * DAY * 1000);
  const [y, m] = [d.getUTCFullYear(), d.getUTCMonth()];
  const monday = now - ((d.getUTCDay() + 6) % 7);
  switch (phrase) {
    case "oggi": return [now, now];
    case "ieri": return [now - 1, now - 1];
    case "altro ieri": return [now - 2, now - 2];
    case "questa settimana": return [monday, now];
    case "settimana scorsa":
    case "scorsa settimana": return [monday - 7, monday - 1];
    case "ultima settimana": return [now - 6, now];
    case "questo mese": return [dayNumber(y, m, 1), now];
    case "mese scorso":
    case "scorso mese": return [dayNumber(y, m - 1, 1), dayNumber(y, m, 1) - 1];
    case "quest anno":
    case "questo anno": return [dayNumber(y, 0, 1), now];
    case "anno scorso":
    case "scorso anno": return [dayNumber(y - 1, 0, 1), dayNumber(y, 0, 1) - 1];
  }
  return null;
}

// ------------------------------------------------------------------------- ricerca

type Item = Pick<Asset, "id" | "t" | "k" | "f">;
type Test = (a: Item) => boolean;
type Term = (a: Item, e: Entry | undefined) => boolean;

const inSection = (s: Section): Test => (a) => SECTIONS[s].test(a as Asset);
const hasDate = (a: Item) => !(a.f & F.NODATE);
const inDays = (from: number, to: number): Test => (a) => {
  const d = dayOf(a.t);
  return d >= from && d <= to && hasDate(a);
};
const inYear = (y: number) => inDays(dayNumber(y, 0, 1), dayNumber(y + 1, 0, 1) - 1);
const inMonths = (months: number[]): Test => (a) => months.includes(new Date(a.t * 1000).getUTCMonth()) && hasDate(a);
const onDates = (dates: [number, number][]): Test => (a) => {
  const d = new Date(a.t * 1000);
  const [m, day] = [d.getUTCMonth(), d.getUTCDate()];
  return dates.some((x) => x[0] === m && x[1] === day) && hasDate(a);
};

const TYPE_WORDS: Partial<Record<Section, string[]>> = {
  favorites: ["preferito", "preferita", "preferite"],
  videos: ["filmato", "filmati"],
  selfies: ["autoscatto", "autoscatti"],
  screenshots: ["schermata", "schermate", "screenshot", "istantanea", "istantanee", "istantanea schermo"],
  panoramas: ["panoramica", "panorama", "panorami"],
  portraits: ["ritratto"],
  "long-exposure": ["lunghe esposizioni"],
  timelapse: ["timelapse"],
  "slow-motion": ["rallentatore", "slowmotion"],
  cinematic: ["cinematografico", "cinematografici"],
  bursts: ["sequenza", "raffica", "raffiche"],
  "screen-recordings": ["registrazione schermo", "registrazione dello schermo", "registrazioni dello schermo"],
  raw: [],
  "dual-camera": ["acquisizioni doppie"],
  nodate: [],
};
const TYPES = Object.keys(TYPE_WORDS) as Section[];

/** Espressioni con un significato proprio (tipi, mesi, stagioni, feste) → filtro. */
const VOCABULARY = new Map<string, Test>();
for (const s of TYPES)
  for (const w of [norm(SECTIONS[s].label).trim(), ...TYPE_WORDS[s]!]) VOCABULARY.set(w, inSection(s));
for (const w of ["foto", "fotografia", "fotografie"]) VOCABULARY.set(w, (a) => a.k === 0);
for (const w of ["modificata", "modificate", "modificato", "modificati"]) VOCABULARY.set(w, (a) => !!(a.f & F.EDITED));
MONTHS.forEach((name, m) => VOCABULARY.set(name, inMonths([m])));
for (const [name, months] of Object.entries(SEASONS)) VOCABULARY.set(name, inMonths(months));
for (const [name, dates] of Object.entries(FEASTS)) VOCABULARY.set(name, onDates(dates));

const STOPWORDS = new Set(
  "a ad al allo alla ai agli alle con da dal dallo dalla dai dalle di del dello della dei degli delle e ed i il in la le lo gli nel nello nella nei negli nelle per su sul sullo sulla sui sulle un uno una".split(" "),
);

const isYear = (w: string | undefined) => !!w && /^(19|20)\d\d$/.test(w);
const isDay = (w: string | undefined) => !!w && /^\d{1,2}$/.test(w) && +w >= 1 && +w <= 31;

/** Mese per esteso, o le prime tre lettere quando il contesto (giorno o anno) toglie ogni dubbio. */
function monthOf(w: string | undefined, short: boolean) {
  if (!w) return -1;
  return MONTHS.findIndex((m) => m === w || (short && w.length === 3 && m.startsWith(w)));
}

/** Data numerica: 15/8/2023, 15-08-2023, 2023-08-15, 8/2023. */
function numericDate(raw: string): Test | null {
  let m = /^(\d{1,2})[/.-](\d{1,2})[/.-](\d{4})$/.exec(raw);
  if (m) return inDays(dayNumber(+m[3], +m[2] - 1, +m[1]), dayNumber(+m[3], +m[2] - 1, +m[1]));
  m = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(raw);
  if (m) return inDays(dayNumber(+m[1], +m[2] - 1, +m[3]), dayNumber(+m[1], +m[2] - 1, +m[3]));
  m = /^(\d{1,2})[/-](\d{4})$/.exec(raw);
  if (m && isYear(m[2])) return inDays(dayNumber(+m[2], +m[1] - 1, 1), dayNumber(+m[2], +m[1], 1) - 1);
  return null;
}

/** Data, tipo o festa che comincia alla parola `i`: filtro e numero di parole usate. */
function meaningAt(raw: string[], words: string[], i: number): { test: Test; len: number } | null {
  const numeric = numericDate(raw[i]);
  if (numeric) return { test: numeric, len: 1 };
  if (isDay(words[i])) {
    const m = monthOf(words[i + 1], true);
    if (m >= 0) return { test: onDates([[m, +words[i]]]), len: 2 };
  }
  for (let len = Math.min(3, words.length - i); len > 0; len--) {
    const phrase = words.slice(i, i + len).join(" ");
    const test = VOCABULARY.get(phrase);
    if (test) return { test, len };
    const days = relativeDays(phrase);
    if (days) return { test: inDays(...days), len };
  }
  if (isYear(words[i])) return { test: inYear(+words[i]), len: 1 };
  // "ago 2023"
  if (isYear(words[i + 1])) {
    const m = monthOf(words[i], true);
    if (m >= 0) return { test: inMonths([m]), len: 1 };
  }
  return null;
}

function personsNamed(needle: string) {
  return new Set(app.persons.filter((p) => p.name && norm(p.name).includes(needle)).map((p) => p.id));
}

/** Foto il cui testo (o il nome di una persona) contiene `needle`. */
function textTerm(needle: string, field: "own" | "all", digits = ""): Term {
  const people = personsNamed(needle);
  return (a, e) =>
    (!!e && (e[field].includes(needle) || (!!digits && e.name.includes(digits)))) ||
    (people.size > 0 && !!docs.persons.get(a.id)?.some((p) => people.has(p)));
}

function wordTerm(w: string): Term {
  // un numero di una o due cifre vale solo da solo ("iPhone 13"); dalle tre in su anche
  // dentro il nome del file ("0815" in IMG_20230815)
  const number = /^\d+$/.test(w);
  if (number && w.length < 3) return textTerm(` ${w} `, "all");
  return textTerm(` ${w}`, "all", number ? w : "");
}

function parse(query: string): Term[] {
  const meanings: Term[] = [];
  const texts: Term[] = [];
  const parts = query.replace(/[“”«»]/g, '"').split('"');
  parts.forEach((part, p) => {
    if (p % 2) {
      const phrase = norm(part);
      // virgolette non ancora chiuse: l'ultima parola può essere a metà
      if (phrase.trim()) texts.push(textTerm(p === parts.length - 1 ? phrase.trimEnd() : phrase, "all"));
      return;
    }
    const raw = part
      .split(/\s+/)
      .map((w) => w.replace(/^(?:l|d|un|al|dal|del|nel|sul|all|dall|dell|nell|sull)['’](?=.)/i, ""))
      .filter((w) => norm(w).trim());
    const words = raw.map((w) => norm(w).trim());
    // l'ultima parola si sta ancora scrivendo: può essere l'inizio di un mese o di un tipo
    const typing = p === parts.length - 1 && !/\s$/.test(part);
    for (let i = 0; i < words.length; ) {
      const found = meaningAt(raw, words, i);
      if (found) {
        // la stessa espressione può stare in un titolo o essere il nome di una persona
        const own = textTerm(` ${words.slice(i, i + found.len).join(" ")} `, "own");
        meanings.push((a, e) => found.test(a) || own(a, e));
        i += found.len;
        continue;
      }
      const rest = words.slice(i).join(" ");
      const starts =
        typing && rest.length >= 3 && words.length - i <= 3
          ? [...VOCABULARY].filter(([k]) => k.startsWith(rest)).map(([, test]) => test)
          : [];
      if (starts.length) {
        const all = words.slice(i).map(wordTerm);
        texts.push((a, e) => all.every((t) => t(a, e)) || starts.some((t) => t(a)));
        break;
      }
      if (!STOPWORDS.has(words[i])) texts.push(wordTerm(words[i]));
      i++;
    }
    // solo parole vuote ("la"): si cerca comunque l'ultima
    if (parts.length === 1 && words.length && !meanings.length && !texts.length) texts.push(wordTerm(words[words.length - 1]));
  });
  // prima i filtri veloci, così il testo si guarda solo dove serve
  return [...meanings, ...texts];
}

/** Copie semplici degli elenchi già visti: leggere 10.000 `Asset` reattivi a ogni lettera
 *  costa più della ricerca. Un elenco filtrato (`app.assets.filter(shown)`) viene ricreato
 *  quando cambia un flag e la copia vale fino al prossimo `refreshDocs` (per esempio dopo
 *  una data corretta); `app.assets` resta sempre lo stesso oggetto e si rilegge ogni volta. */
let copies = new WeakMap<Asset[], Item[]>();
let copiesVersion = -1;

function plain(assets: Asset[]): Item[] {
  const v = docsVersion();
  if (v !== copiesVersion) {
    copies = new WeakMap();
    copiesVersion = v;
  }
  let items = copies.get(assets);
  if (!items) {
    items = assets.map(({ id, t, k, f }) => ({ id, t, k, f }));
    if (assets !== app.assets) copies.set(assets, items);
  }
  return items;
}

function filter(assets: Asset[], test: Term): Asset[] {
  const idx = textIndex();
  const items = plain(assets);
  return assets.filter((_, i) => test(items[i], idx.get(items[i].id)));
}

/** Foto che corrispondono al testo cercato, in ordine di data. */
export function searchAssets(query: string, assets: Asset[]): Asset[] {
  const terms = parse(query);
  if (!terms.length) return [];
  return filter(assets, (a, e) => terms.every((t) => t(a, e)));
}

// ------------------------------------------------------------------- album smart

const isoDay = (s: string | undefined) => {
  const m = /^(\d{4})-(\d\d)-(\d\d)$/.exec(s ?? "");
  return m ? dayNumber(+m[1], +m[2] - 1, +m[3]) : null;
};

/** `null` = regola incompleta o senza senso, da ignorare. */
function ruleTerm({ field, op, value, value2 }: Rule): Term | null {
  const v = (value ?? "").trim();
  if (!v) return null;

  if (field === "date") {
    const from = isoDay(v);
    if (from == null) return null;
    const dayTerm = (test: (d: number) => boolean): Term => (a) => test(dayOf(a.t)) && hasDate(a);
    switch (op) {
      case "is":
      case "contains": return dayTerm((d) => d === from);
      case "not": return dayTerm((d) => d !== from);
      case "before": return dayTerm((d) => d < from);
      case "after": return dayTerm((d) => d > from);
      case "between": {
        const to = isoDay(value2);
        return to == null ? null : dayTerm((d) => d >= Math.min(from, to) && d <= Math.max(from, to));
      }
    }
  }
  // le altre regole non hanno un prima e un dopo
  if (op === "before" || op === "after" || op === "between") return null;

  let is: Term;
  switch (field) {
    case "person": {
      const id = Number(v);
      is = (a) => !!docs.persons.get(a.id)?.includes(id);
      break;
    }
    case "type": {
      if (!Object.hasOwn(SECTIONS, v)) return null;
      is = inSection(v as Section);
      break;
    }
    case "favorite":
    case "edited": {
      const flag = field === "favorite" ? F.FAV : F.EDITED;
      const want = v === "1";
      is = (a) => !!(a.f & flag) === want;
      break;
    }
    default: {
      const text = norm(v);
      const needle = text.trim();
      if (!needle) return null;
      const fields = (e: Entry) => {
        switch (field) {
          case "name": return [e.name];
          case "title": return [e.title];
          case "caption": return [e.caption];
          case "keyword": return e.keywords;
          case "camera": return [e.cam];
          case "place": return [e.city, e.country];
          case "text": return [e.ocr];
        }
      };
      const same = (s: string) => (op === "contains" ? s.includes(needle) : s === text);
      is = (_, e) => !!e && fields(e).some(same);
    }
  }
  return op === "not" ? (a, e) => !is(a, e) : is;
}

export function evalRules({ all, rules }: Rules, assets: Asset[]): Asset[] {
  const terms = rules.map(ruleTerm).filter((t) => t !== null);
  if (!terms.length) return [];
  return filter(assets, (a, e) => (all ? terms.every((t) => t(a, e)) : terms.some((t) => t(a, e))));
}

// ------------------------------------------------------------------- suggerimenti

export interface Suggestion {
  kind: "person" | "place" | "date" | "type" | "keyword";
  label: string;
  /** ricerca completa se si sceglie il suggerimento */
  query: string;
  count: number;
}

interface Candidate {
  kind: Suggestion["kind"];
  label: string;
  text: string;
  /** quante foto ha da solo: i più frequenti stanno prima */
  weight: number;
}

/** Tutto quello che si può suggerire per queste foto: da calcolare una volta, non a ogni lettera. */
export function suggestionCandidates(assets: Asset[]): Candidate[] {
  const idx = textIndex();
  const tally = { place: new Map<string, number>(), keyword: new Map<string, number>(), date: new Map<string, number>() };
  const add = (m: Map<string, number>, k: string) => m.set(k, (m.get(k) ?? 0) + 1);
  const persons = new Map<number, number>();
  const types = new Map<Section, number>();
  for (const a of assets) {
    if (hasDate(a)) {
      const d = new Date(a.t * 1000);
      const [y, m] = [d.getUTCFullYear(), MONTHS[d.getUTCMonth()]];
      add(tally.date, String(y));
      add(tally.date, m);
      add(tally.date, `${m} ${y}`);
    }
    for (const s of TYPES) if (SECTIONS[s].test(a)) types.set(s, (types.get(s) ?? 0) + 1);
    for (const p of docs.persons.get(a.id) ?? []) persons.set(p, (persons.get(p) ?? 0) + 1);
    const labels = idx.get(a.id)?.labels;
    labels?.places.forEach((p) => add(tally.place, p));
    labels?.keywords.forEach((k) => add(tally.keyword, k));
  }
  const out: Candidate[] = [];
  const push = (kind: Candidate["kind"], label: string, weight: number) =>
    out.push({ kind, label: label[0].toUpperCase() + label.slice(1), text: norm(label), weight });
  for (const p of app.persons) if (p.name?.trim()) push("person", p.name.trim(), persons.get(p.id) ?? 0);
  for (const [k, n] of tally.place) push("place", k, n);
  for (const [k, n] of tally.date) push("date", k, n);
  for (const [s, n] of types) push("type", SECTIONS[s].label, n);
  for (const [k, n] of tally.keyword) push("keyword", k, n);
  return out.filter((c) => c.weight > 0);
}

/** Completamenti per le ultime parole di `query`, con il numero di foto che darebbero. */
export function suggest(query: string, assets: Asset[], candidates: Candidate[], max = 8): Suggestion[] {
  // con una frase tra virgolette già chiusa si completa solo quello che viene dopo
  const q0 = query.replace(/[“”«»]/g, '"');
  if (q0.split('"').length % 2 === 0) return [];
  const closed = q0.lastIndexOf('"') + 1;
  const tail = q0.slice(closed).trim().split(/\s+/).filter(Boolean);

  const out: Suggestion[] = [];
  const taken = new Set<string>();
  for (let n = Math.min(3, tail.length); n > 0; n--) {
    const needle = norm(tail.slice(-n).join(" ")).trimEnd();
    if (!needle || (n === 1 && STOPWORDS.has(needle.trim()))) continue;
    const before = [q0.slice(0, closed).trim(), ...tail.slice(0, -n)].filter(Boolean).join(" ");
    const hits = candidates
      .filter((c) => c.text.includes(needle))
      .map((c) => ({ c, first: c.text.startsWith(needle) ? 1 : 0 }))
      .sort((a, b) => b.first - a.first || b.c.weight - a.c.weight);
    for (const { c } of hits) {
      if (out.length >= max) return out;
      const key = `${c.kind}|${c.text}`;
      if (taken.has(key)) continue;
      taken.add(key);
      const free = c.kind === "date" || c.kind === "type" || !/\s/.test(c.label);
      const q = [before, free ? c.label : `"${c.label}"`].filter(Boolean).join(" ");
      const count = searchAssets(q, assets).length;
      if (count) out.push({ kind: c.kind, label: c.label, query: q, count });
    }
  }
  return out;
}
