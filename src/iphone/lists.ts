// Contenuto delle raccolte, sempre a partire dalle foto visibili.
import { albumAssets } from "../lib/actions";
import type { Album, Asset, Person } from "../lib/api";
import { docs, docsVersion } from "../lib/docs.svelte";
import { app, SECTIONS, type Section } from "../lib/state.svelte";
import { library } from "./data.svelte";
import { nav } from "./nav.svelte";
import { tr } from "../lib/i18n";

export const ofSection = (id: Section) => library.all.filter(SECTIONS[id].test);
export const ofPerson = (id: number): Asset[] => {
  docsVersion();
  return library.all.filter((a) => docs.persons.get(a.id)?.includes(id));
};
export const ofAlbum = (a: Album): Asset[] => {
  docsVersion();
  return albumAssets(a, library.all);
};

/** Album contenuti in una cartella; `null` = primo livello, compresi quelli rimasti senza cartella. */
export function childrenOf(parent: number | null) {
  const ids = new Set(app.albums.map((a) => a.id));
  return app.albums.filter((a) => (parent === null ? a.parent === null || !ids.has(a.parent) : a.parent === parent));
}

export const openSection = (id: Section) =>
  nav.push({ kind: "grid", title: SECTIONS[id].label, items: () => ofSection(id), start: "end" });

export const openPerson = (p: Person) =>
  nav.push({ kind: "grid", title: p.name ?? tr("Persona senza nome"), items: () => ofPerson(p.id), start: "end" });

export function openAlbum(a: Album) {
  if (a.kind === 1) nav.push({ kind: "folder", id: a.id });
  else
    nav.push({
      kind: "grid",
      title: a.name,
      // riletto dall'elenco: l'album può essere cambiato sul PC
      items: () => {
        const now = app.albums.find((x) => x.id === a.id);
        return now ? ofAlbum(now) : [];
      },
    });
}
