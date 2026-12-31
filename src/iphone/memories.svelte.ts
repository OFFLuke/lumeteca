import { docs, docsVersion } from "../lib/docs.svelte";
import { buildMemories, type Memory } from "../lib/memories";
import { today } from "../lib/search";
import { app } from "../lib/state.svelte";
import { library } from "./data.svelte";
import { nav } from "./nav.svelte";

let cache: { key: string; list: Memory[] } | null = null;
let from: unknown;

/** Ricordi calcolati una volta sola finché non cambiano dati o giorno. */
export function memories() {
  const all = library.all;
  const day = today();
  const key = `${docsVersion()}|${day}`;
  if (!cache || cache.key !== key || from !== all) {
    cache = { key, list: buildMemories({ assets: all, docs: docs.byId, links: docs.persons, persons: app.persons, today: day }) };
    from = all;
  }
  return cache.list;
}

export const openMemory = (m: Memory) =>
  nav.push({ kind: "grid", title: m.title, items: () => memories().find((x) => x.id === m.id)?.items ?? m.items });

export const memorySub = (m: Memory) =>
  [m.dates !== m.title && m.dates, `${m.items.length.toLocaleString("it-IT")} ${m.items.length === 1 ? "elemento" : "elementi"}`]
    .filter(Boolean)
    .join(" · ");
