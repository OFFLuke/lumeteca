// Nomi dei luoghi senza Internet: la città nota più vicina.
import { cityName, countryName } from "./i18n/places";
import { PLACES } from "./places-data";

export interface Place {
  city: string;
  country: string;
  /** i nomi italiani dei dati, quando la lingua ne usa altri: la ricerca li trova lo stesso */
  aka?: string[];
}

export interface City extends Place {
  lat: number;
  lon: number;
  /** abitanti in migliaia (approssimativi) */
  pop: number;
}

/** Foto da mostrare all'apertura della mappa: chi apre la sezione la imposta, MapView la azzera. */
export const focusPhoto: { id: number | null } = { id: null };

/** Tutte le località, dalla più popolosa. */
export const CITIES: City[] = Object.entries(PLACES)
  .flatMap(([italian, list]) => {
    const country = countryName(italian);
    return list
      .split(";")
      .filter((row) => row.trim())
      .map((row) => {
        const [name, lat, lon, pop] = row.trim().split(",");
        const city = cityName(name, italian);
        const aka = [city !== name && name, country !== italian && italian].filter((x) => x !== false);
        return { city, country, ...(aka.length && { aka }), lat: +lat, lon: +lon, pop: +pop };
      });
  })
  .sort((a, b) => b.pop - a.pop);

const MAX_KM = 40;
const KM_PER_DEG = 111.2;

// celle di un grado, raggruppate per latitudine
const grid = new Map<number, City[]>();
const cell = (lat: number, lon: number) => Math.floor(lat) * 360 + ((Math.floor(lon) % 360) + 360) % 360;
for (const c of CITIES) {
  const k = cell(c.lat, c.lon);
  const list = grid.get(k);
  if (list) list.push(c);
  else grid.set(k, [c]);
}

const known = new Map<number, City | null>();

/** Luogo più vicino, `null` se non c'è nulla di abbastanza vicino. */
export function placeOf(lat: number, lon: number): Place | null {
  if (!Number.isFinite(lat) || !Number.isFinite(lon) || (lat === 0 && lon === 0)) return null;
  // memoria a circa 100 m: molte foto sono scattate nello stesso posto
  const key = Math.round((lat + 90) * 1000) * 400000 + Math.round((lon + 180) * 1000);
  let found = known.get(key);
  if (found === undefined) {
    found = nearest(lat, lon);
    if (known.size > 50000) known.clear();
    known.set(key, found);
  }
  return found;
}

function nearest(lat: number, lon: number): City | null {
  const kx = KM_PER_DEG * Math.max(0.05, Math.cos((lat * Math.PI) / 180));
  // verso i poli un grado di longitudine è corto: servono più celle
  const span = Math.ceil(MAX_KM / kx);
  let best: City | null = null;
  let bestScore = Infinity;
  for (let i = -1; i <= 1; i++) {
    for (let j = -span; j <= span; j++) {
      for (const c of grid.get(cell(lat + i, lon + j)) ?? []) {
        const dLon = Math.abs(c.lon - lon);
        const km = Math.hypot((c.lat - lat) * KM_PER_DEG, Math.min(dLon, 360 - dLon) * kx);
        if (km > MAX_KM) continue;
        // a distanze simili vince la più grande: 10 mila abitanti valgono il 13% in meno, un milione il 31%
        const score = km / (1 + 0.15 * Math.log10(1 + c.pop));
        if (score < bestScore) {
          bestScore = score;
          best = c;
        }
      }
    }
  }
  return best;
}
