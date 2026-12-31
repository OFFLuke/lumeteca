import { F, type Asset } from "./api";

export interface Group {
  key: string;
  /** primo istante del gruppo */
  t: number;
  /** indice del primo elemento nella lista completa */
  start: number;
  items: Asset[];
}

function groupBy(items: Asset[], keyOf: (date: Date) => string): Group[] {
  const out: Group[] = [];
  let cur: Group | null = null;
  items.forEach((a, i) => {
    const k = keyOf(new Date(a.t * 1000));
    if (!cur || cur.key !== k) {
      cur = { key: k, t: a.t, start: i, items: [] };
      out.push(cur);
    }
    cur.items.push(a);
  });
  return out;
}

export const byDay = (items: Asset[]) =>
  groupBy(items, (d) => `${d.getUTCFullYear()}-${d.getUTCMonth()}-${d.getUTCDate()}`);
export const byMonth = (items: Asset[]) =>
  groupBy(items, (d) => `${d.getUTCFullYear()}-${d.getUTCMonth()}`);
export const byYear = (items: Asset[]) => groupBy(items, (d) => `${d.getUTCFullYear()}`);

/** Foto "copertina" di un gruppo: un preferito, altrimenti una foto vera a metà del gruppo. */
export function keyPhoto(items: Asset[]): Asset {
  const fav = items.find((a) => a.f & F.FAV && !(a.f & F.CLOUD));
  if (fav) return fav;
  const good = items.filter((a) => a.k === 0 && !(a.f & (F.SCREENSHOT | F.CLOUD)));
  const pool = good.length ? good : items;
  return pool[Math.floor(pool.length / 2)];
}
