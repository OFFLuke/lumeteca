<script lang="ts">
  // Crea o modifica un album, una cartella o un album smart.
  import { untrack } from "svelte";
  import { addToAlbum, refreshAlbums } from "../lib/actions";
  import { api, type Album } from "../lib/api";
  import { plural } from "../lib/format";
  import { evalRules, type Rule, type RuleField, type Rules } from "../lib/search";
  import { app, SECTIONS, shown, type Section } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import { tr, trError } from "../lib/i18n";

  let { kind, ids, edit, onclose }: { kind: 0 | 1 | 2; ids: number[]; edit?: Album; onclose: () => void } = $props();

  const TITLES = edit
    ? ([tr("Modifica album"), tr("Modifica cartella"), tr("Modifica album smart")] as const)
    : ([tr("Nuovo album"), tr("Nuova cartella"), tr("Nuovo album smart")] as const);
  const TEXT_OPS = { contains: tr("contiene"), is: tr("è"), not: tr("non è") };
  const FIELDS: Record<RuleField, { label: string; ops: Partial<Record<Rule["op"], string>>; value: string }> = {
    person: { label: tr("Persona"), ops: { is: tr("è"), not: tr("non è") }, value: "" },
    date: { label: tr("Data"), ops: { is: tr("è"), before: tr("è prima del"), after: tr("è dopo il"), between: tr("è tra") }, value: "" },
    type: { label: tr("Tipo"), ops: { is: tr("è"), not: tr("non è") }, value: "videos" },
    favorite: { label: tr("Preferito"), ops: { is: tr("è") }, value: "1" },
    edited: { label: tr("Modificata|foto"), ops: { is: tr("è") }, value: "1" },
    name: { label: tr("Nome del file"), ops: TEXT_OPS, value: "" },
    title: { label: tr("Titolo"), ops: TEXT_OPS, value: "" },
    caption: { label: tr("Didascalia"), ops: TEXT_OPS, value: "" },
    keyword: { label: tr("Parola chiave"), ops: TEXT_OPS, value: "" },
    camera: { label: tr("Fotocamera"), ops: TEXT_OPS, value: "" },
    place: { label: tr("Luogo"), ops: TEXT_OPS, value: "" },
    text: { label: tr("Testo nella foto"), ops: TEXT_OPS, value: "" },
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
      error = trError(e);
      busy = false;
    }
  }
</script>

<form onsubmit={save}>
  <h2 id="dialog-title">
    {TITLES[kind]}
  </h2>
  {#if ids.length}<p>{tr("Conterrà {0}.", plural(ids.length, "elemento", "elementi"))}</p>{/if}
  <label class="field">
    {tr("Nome")}
    <!-- svelte-ignore a11y_autofocus -->
    <input bind:value={name} autofocus />
  </label>
  {#if folders.length}
    <label class="field">
      {tr("Nella cartella")}
      <select bind:value={parent}>
        <option value={null}>{tr("Nessuna")}</option>
        {#each folders as f (f.id)}<option value={f.id}>{f.label}</option>{/each}
      </select>
    </label>
  {/if}

  {#if kind === 2}
    <div class="match">
      {tr("Mostra le foto che rispettano")}
      <select bind:value={rules.all} aria-label={tr("Quante condizioni")}>
        <option value={true}>{tr("tutte le condizioni")}</option>
        <option value={false}>{tr("almeno una condizione")}</option>
      </select>
    </div>
    {#each rules.rules as r, i}
      <div class="rule" role="group" aria-label={tr("Condizione {0}", i + 1)}>
        <select
          value={r.field}
          aria-label={tr("Campo")}
          onchange={(e) => setField(i, e.currentTarget.value as RuleField)}
        >
          {#each Object.entries(FIELDS) as [id, f]}<option value={id}>{f.label}</option>{/each}
        </select>
        <select bind:value={r.op} aria-label={tr("Confronto")} disabled={Object.keys(FIELDS[r.field].ops).length === 1}>
          {#each Object.entries(FIELDS[r.field].ops) as [id, label]}<option value={id}>{label}</option>{/each}
        </select>
        <div class="value">
          {#if r.field === "person"}
            <select bind:value={r.value} aria-label={tr("Persona")}>
              <option value="" disabled>{persons.length ? tr("Scegli…") : tr("Nessuna persona con un nome")}</option>
              {#each persons as p (p.id)}<option value={String(p.id)}>{p.name}</option>{/each}
            </select>
          {:else if r.field === "type"}
            <select bind:value={r.value} aria-label={tr("Tipo")}>
              {#each TYPES as t}<option value={t}>{SECTIONS[t].label}</option>{/each}
            </select>
          {:else if r.field === "favorite" || r.field === "edited"}
            <select bind:value={r.value} aria-label={tr("Valore")}>
              <option value="1">{tr("sì")}</option>
              <option value="0">{tr("no")}</option>
            </select>
          {:else if r.field === "date"}
            <input type="date" bind:value={r.value} aria-label={tr("Data")} />
            {#if r.op === "between"}<input type="date" bind:value={r.value2} aria-label={tr("Data finale")} />{/if}
          {:else}
            <input bind:value={r.value} aria-label={tr("Testo")} />
          {/if}
        </div>
        <button
          type="button"
          class="icon-btn"
          title={tr("Togli condizione")}
          aria-label={tr("Togli condizione")}
          disabled={rules.rules.length === 1}
          onclick={() => rules.rules.splice(i, 1)}><Icon name="minus" size={15} /></button
        >
      </div>
    {/each}
    <div class="foot">
      <button type="button" class="btn" onclick={() => rules.rules.push({ field: "keyword", op: "contains", value: "" })}>
        <Icon name="plus" size={14} /> {tr("Condizione")}
      </button>
      <span role="status">
        {matches === null ? tr("Completa le condizioni") : plural(matches, "elemento corrisponde", "elementi corrispondono")}
      </span>
    </div>
  {/if}

  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <div class="actions">
    <button type="button" class="btn" onclick={onclose}>{tr("Annulla")}</button>
    <button class="btn primary" disabled={!valid || busy}>{edit ? tr("Salva") : tr("Crea")}</button>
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
