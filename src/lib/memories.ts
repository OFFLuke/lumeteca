// Ricordi calcolati in locale: anniversari, viaggi, giornate, anni e persone.
import { F, type Asset, type Person, type SearchDoc } from "./api";
import { dayLabel, dayLongLabel, monthYearLabel, plural, yearOf } from "./format";
import { placeOf, type Place } from "./places";

export type MemoryKind = "today" | "trip" | "event" | "year" | "person";

export interface Memory {
  id: string;
  kind: MemoryKind;
  title: string;
  /** date del ricordo */
  dates: string;
  items: Asset[];
  cover: Asset;
}

export interface MemoryInput {
  /** in ordine di data */
  assets: Asset[];
  docs: Map<number, SearchDoc>;
  /** foto → persone */
  links: Map<number, number[]>;
  persons: Person[];
  /** giorno di oggi, in giorni dal 1970 (ora locale) */
  today: number;
}

const DAY = 86400;
/** oltre questa distanza dalla zona abituale si è in viaggio */
const AWAY_KM = 50;
const MIN_TRIP_PHOTOS = 8;
const MIN_PERSON_PHOTOS = 10;
const MIN_YEAR_PHOTOS = 20;
const BEST_OF_YEAR = 60;
const EXCLUDED = F.SCREENSHOT | F.SCREEN_RECORDING | F.HIDDEN | F.TRASHED | F.NODATE;

/** Copia dei campi usati: leggere `Asset` (reattivo) una volta sola costa meno. */
interface Shot {
  a: Asset;
  id: number;
  day: number;
  score: number;
  lat: number | null;
  lon: number | null;
}

function km(lat1: number, lon1: number, lat2: number, lon2: number) {
  const r = Math.PI / 180;
  const s = Math.sin(((lat2 - lat1) * r) / 2) ** 2 + Math.cos(lat1 * r) * Math.cos(lat2 * r) * Math.sin(((lon2 - lon1) * r) / 2) ** 2;
  return 12742 * Math.asin(Math.min(1, Math.sqrt(s)));
}

/** Quanto una foto è adatta come copertina: scaricata, foto e non video, preferita, orizzontale. */
function coverScore(a: Asset) {
  const [f, k, w, h] = [a.f, a.k, a.w, a.h];
  return (f & F.CLOUD ? 0 : 16) + (k === 0 ? 8 : 0) + (f & F.FAV ? 4 : 0) + (w > h ? 2 : 0) + (f & (F.PANO | F.BURST) ? 0 : 1);
}

/** La migliore; a parità, quella più vicina alla metà del ricordo. */
function coverOf(shots: Shot[]): Asset {
  const mid = shots.length / 2;
  let best = 0;
  shots.forEach((s, i) => {
    const d = s.score - shots[best].score;
    if (d > 0 || (d === 0 && Math.abs(i - mid) < Math.abs(best - mid))) best = i;
  });
  return shots[best].a;
}

function groupBy<K>(shots: Shot[], key: (s: Shot) => K): Map<K, Shot[]> {
  const out = new Map<K, Shot[]>();
  for (const s of shots) {
    const k = key(s);
    const g = out.get(k);
    if (g) g.push(s);
    else out.set(k, [s]);
  }
  return out;
}

/** "3 – 9 agosto 2023", "28 luglio – 4 agosto 2023", "30 dicembre 2022 – 2 gennaio 2023" */
export function rangeLabel(from: number, to: number) {
  const [a, b] = [dayLabel(from), dayLabel(to)];
  if (a === b) return a;
  const [pa, pb] = [a.split(" "), b.split(" ")];
  while (pa.length > 1 && pa[pa.length - 1] === pb[pa.length - 1]) pa.pop();
  return `${pa.join(" ")} – ${b}`;
}

function memory(kind: MemoryKind, key: string | number, title: string, dates: string, shots: Shot[]): Memory {
  return { id: `${kind}-${key}`, kind, title, dates, items: shots.map((s) => s.a), cover: coverOf(shots) };
}

/** Zona in cui si è fotografato in più giorni diversi (i giorni pesano più di una gita con mille scatti). */
function homeOf(gps: Shot[]): { lat: number; lon: number } | null {
  const cells = new Map<string, { days: Set<number>; lat: number; lon: number; n: number }>();
  for (const s of gps) {
    const k = `${Math.round(s.lat! * 4)}|${Math.round(s.lon! * 4)}`;
    let c = cells.get(k);
    if (!c) cells.set(k, (c = { days: new Set(), lat: 0, lon: 0, n: 0 }));
    c.days.add(s.day);
    c.lat += s.lat!;
    c.lon += s.lon!;
    c.n++;
  }
  let best: { days: Set<number>; lat: number; lon: number; n: number } | null = null;
  for (const c of cells.values()) if (!best || c.days.size > best.days.size) best = c;
  return best && { lat: best.lat / best.n, lon: best.lon / best.n };
}

type Home = { lat: number; lon: number };
const awayFrom = (s: Shot, home: Home) => km(s.lat!, s.lon!, home.lat, home.lon) > AWAY_KM;

function placeName(shots: Shot[], homeCountry: string | undefined): string | null {
  const places = shots.filter((s) => s.lat != null).map((s) => placeOf(s.lat!, s.lon!)).filter((p): p is Place => !!p);
  if (!places.length) return null;
  const count = (key: "city" | "country") => {
    const m = new Map<string, number>();
    for (const p of places) if (p[key]) m.set(p[key], (m.get(p[key]) ?? 0) + 1);
    return [...m].sort((a, b) => b[1] - a[1]);
  };
  const cities = count("city");
  const country = count("country")[0]?.[0];
  if (cities.length && cities[0][1] >= places.length / 2) return cities[0][0];
  // viaggio in più città: all'estero il nome della nazione dice di più
  if (country && country !== homeCountry) return country;
  return cities.slice(0, 2).map((c) => c[0]).join(" e ") || country || null;
}

function trips(shots: Shot[]): Memory[] {
  const gps = shots.filter((s) => s.lat != null);
  const home = homeOf(gps);
  if (!home) return [];
  const homeCountry = placeOf(home.lat, home.lon)?.country;

  // un giorno è "lontano" se lo sono la maggior parte delle sue foto con posizione
  const known = new Map<number, boolean>();
  for (const [day, list] of groupBy(gps, (s) => s.day)) {
    known.set(day, list.filter((s) => awayFrom(s, home)).length * 2 > list.length);
  }
  const spans: { from: number; to: number }[] = [];
  let cur: { from: number; to: number } | null = null;
  for (const day of [...known.keys()].sort((a, b) => a - b)) {
    if (!known.get(day)) cur = null;
    // un solo giorno senza posizioni in mezzo non interrompe il viaggio
    else if (cur && day - cur.to <= 2) cur.to = day;
    else spans.push((cur = { from: day, to: day }));
  }

  const byDay = groupBy(shots, (s) => s.day);
  const out: Memory[] = [];
  for (const { from, to } of spans) {
    if (to === from) continue;
    const list: Shot[] = [];
    // anche le foto senza posizione dell'intervallo, ma non quelle scattate a casa prima di partire
    for (let d = from; d <= to; d++) for (const s of byDay.get(d) ?? []) if (s.lat == null || awayFrom(s, home)) list.push(s);
    if (list.length < MIN_TRIP_PHOTOS) continue;
    const dates = rangeLabel(from * DAY, to * DAY);
    out.push(memory("trip", from, placeName(list, homeCountry) ?? dates, dates, list));
  }
  return out;
}

function events(shots: Shot[], taken: Set<Asset>): Memory[] {
  const days = [...groupBy(shots, (s) => s.day)];
  const sizes = days.map((d) => d[1].length).sort((a, b) => a - b);
  // "molte foto" dipende dalle abitudini: più del 95% delle altre giornate, e almeno 20
  const min = Math.max(20, sizes[Math.floor(sizes.length * 0.95)] ?? 0);
  return days
    .filter(([, list]) => list.length >= min && !list.some((s) => taken.has(s.a)))
    .map(([day, list]) => {
      const place = placeName(list, undefined);
      const date = dayLongLabel(day * DAY);
      return place ? memory("event", day, `Giornata a ${place}`, date, list) : memory("event", day, date, "", list);
    });
}

function years(shots: Shot[], named: Set<number>): Memory[] {
  const out: Memory[] = [];
  for (const [year, list] of groupBy(shots, (s) => yearOf(s.day * DAY))) {
    if (list.length < MIN_YEAR_PHOTOS) continue;
    const value = (s: Shot) => s.score * 2 + (named.has(s.id) ? 5 : 0);
    // pochi scatti per giorno, altrimenti una sola festa riempirebbe l'anno
    const picks: { s: Shot; v: number }[] = [];
    for (const day of groupBy(list, (s) => s.day).values()) {
      day
        .map((s) => ({ s, v: value(s) }))
        .sort((a, b) => b.v - a.v)
        .slice(0, 3)
        // la seconda e la terza del giorno cedono il posto ad altri giorni
        .forEach((p, i) => picks.push({ s: p.s, v: p.v - i * 3 }));
    }
    const best = new Set(picks.sort((a, b) => b.v - a.v).slice(0, BEST_OF_YEAR).map((p) => p.s));
    const chosen = list.filter((s) => best.has(s));
    out.push(memory("year", year, `Il meglio del ${year}`, String(year), chosen));
  }
  return out;
}

function people(shots: Shot[], links: Map<number, number[]>, persons: Person[]): Memory[] {
  const byPerson = new Map<number, Shot[]>();
  for (const s of shots) {
    for (const p of links.get(s.id) ?? []) {
      const g = byPerson.get(p);
      if (g) g.push(s);
      else byPerson.set(p, [s]);
    }
  }
  const out: Memory[] = [];
  for (const { id, name } of persons) {
    const list = byPerson.get(id);
    if (!name?.trim() || !list || list.length < MIN_PERSON_PHOTOS) continue;
    const [a, b] = [monthYearLabel(list[0].day * DAY), monthYearLabel(list[list.length - 1].day * DAY)];
    out.push(memory("person", id, name.trim(), a === b ? a : `${a} – ${b}`, list));
  }
  return out.sort((a, b) => b.items.length - a.items.length);
}

function onThisDay(shots: Shot[], today: number): Memory[] {
  const now = new Date(today * DAY * 1000);
  const year = now.getUTCFullYear();
  const same = (day: number) => {
    const d = new Date(day * DAY * 1000);
    return d.getUTCMonth() === now.getUTCMonth() && d.getUTCDate() === now.getUTCDate() && d.getUTCFullYear() < year;
  };
  return [...groupBy(shots, (s) => s.day)]
    .filter(([day]) => same(day))
    .map(([day, list]) => memory("today", day, `${plural(year - yearOf(day * DAY), "anno", "anni")} fa`, dayLabel(day * DAY), list));
}

/** Tutti i ricordi, i più recenti per primi dentro ogni tipo. */
export function buildMemories({ assets, docs, links, persons, today }: MemoryInput): Memory[] {
  const shots: Shot[] = [];
  for (const a of assets) {
    if (a.f & EXCLUDED) continue;
    const id = a.id;
    const d = docs.get(id);
    const located = d?.lat != null && d.lon != null;
    shots.push({ a, id, day: Math.floor(a.t / DAY), score: coverScore(a), lat: located ? d.lat : null, lon: located ? d.lon : null });
  }
  if (!shots.length) return [];
  const named = new Set(persons.filter((p) => p.name).map((p) => p.id));
  const withNamed = new Set(shots.filter((s) => links.get(s.id)?.some((p) => named.has(p))).map((s) => s.id));
  const travel = trips(shots);
  return [
    ...onThisDay(shots, today).reverse(),
    ...travel.reverse(),
    ...events(shots, new Set(travel.flatMap((m) => m.items))).reverse(),
    ...years(shots, withNamed).reverse(),
    ...people(shots, links, persons),
  ];
}
