import { api } from "./api";
import { app } from "./state.svelte";

/** Ricarica l'elenco delle persone (dopo l'analisi, un nome o un'unione). */
export async function refreshPersons() {
  if (!app.lib) return;
  try {
    app.persons = await api.listPersons();
  } catch {
    return;
  }
  // la persona aperta può essere sparita (unita a un'altra): torna all'elenco
  if (app.person != null) {
    if (!app.persons.some((p) => p.id === app.person)) closePerson();
    else app.personIds = new Set(await api.personAssets(app.person));
  }
}

export async function openPerson(id: number) {
  const ids = await api.personAssets(id);
  app.personIds = new Set(ids);
  app.person = id;
}

export function closePerson() {
  app.person = null;
  app.personIds = null;
}

export async function renamePerson(id: number, name: string) {
  const p = app.persons.find((x) => x.id === id);
  const clean = name.trim();
  if (p && (p.name ?? "") === clean) return;
  const kept = await api.renamePerson(id, clean);
  // stesso nome di un'altra persona: unite, si resta sulla persona risultante
  if (kept !== id && app.person === id) await openPerson(kept);
  await refreshPersons();
}

/** "Non è questa persona" (person = null) o assegna il volto a una persona. */
export async function setFacePerson(face: number, person: number | null) {
  await api.setFacePerson(face, person);
  await refreshPersons();
}

/** Assegna il volto a una persona con questo nome (esistente o nuova). */
export async function setFaceName(face: number, name: string) {
  const clean = name.trim();
  if (!clean) return;
  const existing = app.persons.find((p) => (p.name ?? "").trim().toLowerCase() === clean.toLowerCase());
  const id = existing ? existing.id : await api.createPerson(clean);
  await setFacePerson(face, id);
}

export async function mergePersons(ids: number[]) {
  const kept = await api.mergePersons(ids);
  await refreshPersons();
  return kept;
}
