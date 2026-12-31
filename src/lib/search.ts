// Ricerca e regole degli album smart. Lavora sui dati di `docs`.
import { F, type Asset, type SearchDoc } from "./api";
import { docs, docsVersion } from "./docs.svelte";
import { placeOf } from "./places";
import { locale } from "./i18n";
import { list, words, type RelativeDay, type SearchWords } from "./i18n/search-words";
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
  /** nomi italiani del luogo, se diversi */
  aka: string[];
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
    aka: (place?.aka ?? []).map(norm),
    ocr: norm(d.ocr ?? ""),
  };
  // l'a capo separa i campi: una frase non può stare a cavallo di due
  const own = [e.title, e.caption, ...e.keywords, e.city, e.country, ...e.aka].join("\n");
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

const monthName = new Intl.DateTimeFormat(locale, { month: "long", timeZone: "UTC" });
const monthYear = new Intl.DateTimeFormat(locale, { month: "long", year: "numeric", timeZone: "UTC" });
const MONTHS = Array.from({ length: 12 }, (_, m) => monthName.format(Date.UTC(2023, m, 1)));
const MONTH_WORDS = MONTHS.map((m) => norm(m).trim());

/** mesi interi (0 = gennaio) */
const SEASONS = { spring: [2, 3, 4], summer: [5, 6, 7], autumn: [8, 9, 10], winter: [11, 0, 1] };
/** paesi dell'emisfero sud: lì l'estate comincia a dicembre */
const SOUTH = /-(AR|AU|BO|BR|CL|MZ|NZ|PE|PY|UY|ZA)$/i.test(locale) ? 6 : 0;
/** [mese, giorno] */
const FEASTS: Record<keyof SearchWords["feasts"], [number, number][]> = {
  christmas: [[11, 24], [11, 25], [11, 26]],
  newYear: [[11, 31], [0, 1]],
  valentine: [[1, 14]],
  halloween: [[9, 31]],
  august15: [[7, 15]],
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
function relativeDays(day: RelativeDay): [number, number] {
  const now = today();
  const d = new Date(now * DAY * 1000);
  const [y, m] = [d.getUTCFullYear(), d.getUTCMonth()];
  const monday = now - ((d.getUTCDay() + 6) % 7);
  switch (day) {
    case "today": return [now, now];
    case "yesterday": return [now - 1, now - 1];
    case "beforeYesterday": return [now - 2, now - 2];
    case "thisWeek": return [monday, now];
    case "lastWeek": return [monday - 7, monday - 1];
    case "last7Days": return [now - 6, now];
    case "thisMonth": return [dayNumber(y, m, 1), now];
    case "lastMonth": return [dayNumber(y, m - 1, 1), dayNumber(y, m, 1) - 1];
    case "thisYear": return [dayNumber(y, 0, 1), now];
    case "lastYear": return [dayNumber(y - 1, 0, 1), dayNumber(y, 0, 1) - 1];
  }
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

const TYPES: Section[] = [
  "favorites", "videos", "selfies", "screenshots", "panoramas", "portraits", "long-exposure", "timelapse", "slow-motion",
  "cinematic", "bursts", "screen-recordings", "raw", "dual-camera", "nodate",
];

/** Parole come sono scritte, senza gli articoli attaccati con l'apostrofo. */
const splitWords = (s: string) =>
  s
    .split(/\s+/)
    .map((w) => (words.elision ? w.replace(words.elision, "") : w))
    .filter((w) => norm(w).trim());
const canonical = (s: string) => splitWords(s).map((w) => norm(w).trim()).join(" ");

/** Espressioni con un significato proprio (tipi, mesi, stagioni, feste) → filtro. */
const VOCABULARY = new Map<string, Test>();
const RELATIVE = new Map<string, RelativeDay>();
/** parole dell'espressione più lunga */
let longest = 3;
function phrases(texts: string[], put: (phrase: string) => void) {
  for (const text of texts) {
    const phrase = canonical(text);
    longest = Math.max(longest, phrase.split(" ").length);
    put(phrase);
  }
}
const means = (texts: string[], test: Test) => phrases(texts, (p) => VOCABULARY.set(p, test));

for (const s of TYPES) means([SECTIONS[s].label, ...list(words.types[s])], inSection(s));
means(list(words.photo), (a) => a.k === 0);
means(list(words.edited), (a) => !!(a.f & F.EDITED));
MONTHS.forEach((name, m) => means([name], inMonths([m])));
for (const [k, months] of Object.entries(SEASONS))
  means(list(words.seasons[k as keyof typeof SEASONS]), inMonths(months.map((m) => (m + SOUTH) % 12)));
for (const [k, dates] of Object.entries(FEASTS)) means(list(words.feasts[k as keyof typeof FEASTS]), onDates(dates));
for (const [k, texts] of Object.entries(words.relative)) phrases(list(texts), (p) => RELATIVE.set(p, k as RelativeDay));

const STOPWORDS = new Set(words.stopwords.split(" ").map((w) => norm(w).trim()));

const isYear = (w: string | undefined) => !!w && /^(19|20)\d\d$/.test(w);
/** Giorno del mese, anche come ordinale ("1º", "15th", "1er"); 0 se non lo è. */
function dayIn(w: string | undefined) {
  const n = +(/^(\d{1,2})(?:st|nd|rd|th|er|e|º|ª)?$/.exec(w ?? "")?.[1] ?? 0);
  return n <= 31 ? n : 0;
}

/** Mese per esteso, o le prime lettere quando il contesto (giorno o anno) toglie ogni dubbio. */
function monthOf(w: string | undefined, short: boolean) {
  if (!w) return -1;
  const m = MONTH_WORDS.indexOf(w);
  if (m >= 0 || !short || w.length < 3) return m;
  const starts = MONTH_WORDS.filter((x) => x.startsWith(w));
  return starts.length === 1 ? MONTH_WORDS.indexOf(starts[0]) : -1;
}

/** Negli Stati Uniti il mese sta prima del giorno. */
const MONTH_FIRST = (() => {
  const parts = new Intl.DateTimeFormat(locale, { day: "numeric", month: "numeric" }).formatToParts(0).map((p) => p.type);
  return parts.indexOf("month") < parts.indexOf("day");
})();

/** Data numerica: 15/8/2023, 15-08-2023, 2023-08-15, 8/2023. */
function numericDate(raw: string): Test | null {
  let m = /^(\d{1,2})[/.-](\d{1,2})[/.-](\d{4})$/.exec(raw);
  if (m) {
    let [day, month] = MONTH_FIRST ? [+m[2], +m[1]] : [+m[1], +m[2]];
    if (month > 12) [day, month] = [month, day];
    const n = dayNumber(+m[3], month - 1, day);
    return inDays(n, n);
  }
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
  const day = dayIn(words[i]);
  if (day) {
    // "15 agosto", "15 de agosto", "15th of August"
    const next = STOPWORDS.has(words[i + 1]) ? 2 : 1;
    const m = monthOf(words[i + next], next === 1);
    if (m >= 0) return { test: onDates([[m, day]]), len: next + 1 };
  }
  // "August 15"
  const month = monthOf(words[i], true);
  const after = dayIn(words[i + 1]);
  if (month >= 0 && after) return { test: onDates([[month, after]]), len: 2 };
  for (let len = Math.min(longest, words.length - i); len > 0; len--) {
    const phrase = words.slice(i, i + len).join(" ");
    const test = VOCABULARY.get(phrase);
    if (test) return { test, len };
    const relative = RELATIVE.get(phrase);
    if (relative) return { test: inDays(...relativeDays(relative)), len };
  }
  if (isYear(words[i])) return { test: inYear(+words[i]), len: 1 };
  // "ago 2023"
  if (month >= 0 && isYear(words[i + 1])) return { test: inMonths([month]), len: 1 };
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
    const raw = splitWords(part);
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
        typing && rest.length >= 3 && words.length - i <= longest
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
          case "place": return [e.city, e.country, ...e.aka];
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
  const byMonth = new Map<number, number>();
  const tally = { place: new Map<string, number>(), keyword: new Map<string, number>(), date: new Map<string, number>() };
  const add = (m: Map<string, number>, k: string) => m.set(k, (m.get(k) ?? 0) + 1);
  const persons = new Map<number, number>();
  const types = new Map<Section, number>();
  for (const a of assets) {
    if (hasDate(a)) {
      const d = new Date(a.t * 1000);
      const [y, m] = [d.getUTCFullYear(), d.getUTCMonth()];
      add(tally.date, String(y));
      add(tally.date, MONTHS[m]);
      byMonth.set(y * 12 + m, (byMonth.get(y * 12 + m) ?? 0) + 1);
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
  for (const [k, n] of byMonth) push("date", monthYear.format(Date.UTC(Math.floor(k / 12), k % 12, 1)), n);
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
  for (let n = Math.min(longest, tail.length); n > 0; n--) {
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
      // "agosto 2025" si trova sia intero sia completando "2025": basta una volta
      const same = `${c.kind}=${norm(q)}`;
      if (taken.has(same)) continue;
      taken.add(same);
      const count = searchAssets(q, assets).length;
      if (count) out.push({ kind: c.kind, label: c.label, query: q, count });
    }
  }
  return out;
}
