// Testi, posizioni e persone di ogni foto, tenuti in memoria per ricerca, mappa e ricordi.
import { api, type SearchDoc } from "./api";

export const docs = $state.raw({
  byId: new Map<number, SearchDoc>(),
  /** foto → persone che vi compaiono */
  persons: new Map<number, number[]>(),
});

// `$state.raw` su un oggetto esportato non si riassegna: la versione segnala il cambio
let version = $state(0);
export const docsVersion = () => version;

export async function refreshDocs() {
  const [list, links] = await Promise.all([api.searchDocs(), api.personLinks()]);
  docs.byId = new Map(list.map((d) => [d.id, d]));
  const persons = new Map<number, number[]>();
  for (const [asset, person] of links) {
    const p = persons.get(asset);
    if (p) p.push(person);
    else persons.set(asset, [person]);
  }
  docs.persons = persons;
  version++;
}
