<script lang="ts">
  // Crea o modifica un album, una cartella o un album smart.
  import { untrack } from "svelte";
  import { addToAlbum, refreshAlbums } from "../lib/actions";
  import { api, type Album } from "../lib/api";
  import { plural } from "../lib/format";
  import { evalRules, type Rule, type RuleField, type Rules } from "../lib/search";
  import { app, SECTIONS, shown, type Section } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  let { kind, ids, edit, onclose }: { kind: 0 | 1 | 2; ids: number[]; edit?: Album; onclose: () => void } = $props();

  const NOUN = ["album", "cartella", "album smart"];
  const TEXT_OPS = { contains: "contiene", is: "è", not: "non è" };
  const FIELDS: Record<RuleField, { label: string; ops: Partial<Record<Rule["op"], string>>; value: string }> = {
    person: { label: "Persona", ops: { is: "è", not: "non è" }, value: "" },
    date: { label: "Data", ops: { is: "è", before: "è prima del", after: "è dopo il", between: "è tra" }, value: "" },
    type: { label: "Tipo", ops: { is: "è", not: "non è" }, value: "videos" },
    favorite: { label: "Preferito", ops: { is: "è" }, value: "1" },
    edited: { label: "Modificata", ops: { is: "è" }, value: "1" },
    name: { label: "Nome del file", ops: TEXT_OPS, value: "" },
    title: { label: "Titolo", ops: TEXT_OPS, value: "" },
    caption: { label: "Didascalia", ops: TEXT_OPS, value: "" },
    keyword: { label: "Parola chiave", ops: TEXT_OPS, value: "" },
    camera: { label: "Fotocamera", ops: TEXT_OPS, value: "" },
    place: { label: "Luogo", ops: TEXT_OPS, value: "" },
    text: { label: "Testo nella foto", ops: TEXT_OPS, value: "" },
  };
  const TYPES: Section[] = [
    "videos", "selfies", "screenshots", "panoramas", "portraits", "long-exposure", "timelapse", "slow-motion",
    "cinematic", "bursts", "screen-recordings", "raw", "dual-camera", "nodate",
  ];

  function initialRules(): Rules {
    try {
      if (edit?.rules) return JSON.parse(edit.rules);
    } catch {}
    return { all: true, rules: [{ field: "keyword", op: "contains", value: "" }] };
  }

  // il dialogo viene ricreato a ogni apertura: le props servono solo come valori di partenza
  let name = $state(untrack(() => edit?.name ?? ""));
  let parent = $state<number | null>(untrack(() => edit?.parent ?? openFolder()));
  let rules = $state<Rules>(untrack(initialRules));
  let busy = $state(false);
  let error = $state("");

  /** Un album nuovo nasce nella cartella aperta. */
  function openFolder() {
    if (edit || app.section !== "album") return null;
    return app.albums.find((a) => a.id === app.album && a.kind === 1)?.id ?? null;
  }

  /** Cartelle in cui si può mettere: non sé stessa né una che sta al suo interno. */
  const folders = $derived.by(() => {
    const out: { id: number; label: string }[] = [];
    const walk = (up: number | null, prefix: string) => {
      for (const a of app.albums) {
        if (a.kind !== 1 || a.parent !== up || a.id === edit?.id) continue;
        out.push({ id: a.id, label: prefix + a.name });
        walk(a.id, `${prefix}${a.name} / `);
      }
    };
    walk(null, "");
    return out;
  });

  const persons = $derived(app.persons.filter((p) => p.name));
  const complete = $derived(rules.rules.filter((r) => r.value.trim() && (r.op !== "between" || r.value2)));
  const valid = $derived(!!name.trim() && (kind !== 2 || (complete.length > 0 && complete.length === rules.rules.length)));

  // il conteggio guarda tutta la libreria: aspetta una pausa nella scrittura
  let matches = $state<number | null>(null);
  $effect(() => {
    if (kind !== 2) return;
    const now: Rules = { all: rules.all, rules: $state.snapshot(complete) };
    const timer = setTimeout(() => {
      matches = now.rules.length ? evalRules(now, app.assets.filter(shown)).length : null;
    }, 150);
    return () => clearTimeout(timer);
  });

  function setField(i: number, field: RuleField) {
    rules.rules[i] = { field, op: Object.keys(FIELDS[field].ops)[0] as Rule["op"], value: FIELDS[field].value };
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!valid || busy) return;
    busy = true;
    error = "";
    const photos = $state.snapshot(ids);
    const json = kind === 2 ? JSON.stringify(rules) : null;
    try {
      if (edit) {
        await api.updateAlbum(edit.id, name.trim(), parent, json);
        await refreshAlbums();
      } else {
        const id = await api.createAlbum(name.trim(), kind, parent, json, []);
        if (photos.length && kind === 0) {
          await addToAlbum(id, photos);
        } else {
          await refreshAlbums();
          if (kind !== 1) {
            app.album = id;
            app.section = "album";
          }
        }
      }
      onclose();
    } catch (e) {
      error = String(e);
      busy = false;
    }
  }
</script>

<form onsubmit={save}>
  <h2 id="dialog-title">
    {#if edit}Modifica {NOUN[kind]}{:else}{kind === 1 ? "Nuova" : "Nuovo"} {NOUN[kind]}{/if}
  </h2>
  {#if ids.length}<p>Conterrà {plural(ids.length, "elemento", "elementi")}.</p>{/if}
  <label class="field">
    Nome
    <!-- svelte-ignore a11y_autofocus -->
    <input bind:value={name} autofocus />
  </label>
  {#if folders.length}
    <label class="field">
      Nella cartella
      <select bind:value={parent}>
        <option value={null}>Nessuna</option>
        {#each folders as f (f.id)}<option value={f.id}>{f.label}</option>{/each}
      </select>
    </label>
  {/if}

  {#if kind === 2}
    <div class="match">
      Mostra le foto che rispettano
      <select bind:value={rules.all} aria-label="Quante condizioni">
        <option value={true}>tutte le condizioni</option>
        <option value={false}>almeno una condizione</option>
      </select>
    </div>
    {#each rules.rules as r, i}
      <div class="rule" role="group" aria-label="Condizione {i + 1}">
        <select
          value={r.field}
          aria-label="Campo"
          onchange={(e) => setField(i, e.currentTarget.value as RuleField)}
        >
          {#each Object.entries(FIELDS) as [id, f]}<option value={id}>{f.label}</option>{/each}
        </select>
        <select bind:value={r.op} aria-label="Confronto" disabled={Object.keys(FIELDS[r.field].ops).length === 1}>
          {#each Object.entries(FIELDS[r.field].ops) as [id, label]}<option value={id}>{label}</option>{/each}
        </select>
        <div class="value">
          {#if r.field === "person"}
            <select bind:value={r.value} aria-label="Persona">
              <option value="" disabled>{persons.length ? "Scegli…" : "Nessuna persona con un nome"}</option>
              {#each persons as p (p.id)}<option value={String(p.id)}>{p.name}</option>{/each}
            </select>
          {:else if r.field === "type"}
            <select bind:value={r.value} aria-label="Tipo">
              {#each TYPES as t}<option value={t}>{SECTIONS[t].label}</option>{/each}
            </select>
          {:else if r.field === "favorite" || r.field === "edited"}
            <select bind:value={r.value} aria-label="Valore">
              <option value="1">sì</option>
              <option value="0">no</option>
            </select>
          {:else if r.field === "date"}
            <input type="date" bind:value={r.value} aria-label="Data" />
            {#if r.op === "between"}<input type="date" bind:value={r.value2} aria-label="Data finale" />{/if}
          {:else}
            <input bind:value={r.value} aria-label="Testo" />
          {/if}
        </div>
        <button
          type="button"
          class="icon-btn"
          title="Togli condizione"
          aria-label="Togli condizione"
          disabled={rules.rules.length === 1}
          onclick={() => rules.rules.splice(i, 1)}><Icon name="minus" size={15} /></button
        >
      </div>
    {/each}
    <div class="foot">
      <button type="button" class="btn" onclick={() => rules.rules.push({ field: "keyword", op: "contains", value: "" })}>
        <Icon name="plus" size={14} /> Condizione
      </button>
      <span role="status">
        {matches === null ? "Completa le condizioni" : plural(matches, "elemento corrisponde", "elementi corrispondono")}
      </span>
    </div>
  {/if}

  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <div class="actions">
    <button type="button" class="btn" onclick={onclose}>Annulla</button>
    <button class="btn primary" disabled={!valid || busy}>{edit ? "Salva" : "Crea"}</button>
  </div>
</form>

<style>
  .match {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin: 18px 0 10px;
    font-size: 13px;
  }
  .rule {
    display: grid;
    grid-template-columns: 140px 115px minmax(0, 1fr) 32px;
    gap: 8px;
    margin-bottom: 8px;
  }
  .value {
    display: flex;
    gap: 6px;
  }
  .value > * {
    flex: 1;
    width: 0;
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-size: 13px;
    color: var(--text-2);
  }
</style>
