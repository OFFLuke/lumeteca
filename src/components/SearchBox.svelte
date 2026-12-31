<script lang="ts">
  // Campo di ricerca della barra in alto, con suggerimenti (combobox ARIA).
  import { onDestroy, untrack } from "svelte";
  import { docsVersion } from "../lib/docs.svelte";
  import { suggest, suggestionCandidates, type Suggestion } from "../lib/search";
  import { app, shown, type Section } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import { num, tr } from "../lib/i18n";

  const DELAY = 150;
  const ICONS = { person: "people", place: "map", date: "calendar", type: "album", keyword: "tag" };
  const KINDS = { person: tr("Persona"), place: tr("Luogo"), date: tr("Data"), type: tr("Tipo"), keyword: tr("Parola chiave") };
  const listId = "search-suggestions";

  let input: HTMLInputElement;
  let text = $state(app.section === "search" ? app.query : "");
  /** testo per cui calcolare i suggerimenti: segue `text` con lo stesso ritardo della ricerca */
  let settled = $state("");
  let open = $state(false);
  let active = $state(-1);
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** sezione a cui tornare quando si svuota */
  let before: Section = "library";

  // copie semplici delle foto: i suggerimenti le scorrono molte volte. Si calcola solo a elenco aperto.
  const pool = $derived(open ? app.assets.filter(shown).map((a) => ({ ...a })) : []);
  const candidates = $derived.by(() => {
    docsVersion();
    return pool.length ? suggestionCandidates(pool) : [];
  });
  const items = $derived<Suggestion[]>(open && settled.trim() ? suggest(settled, pool, candidates) : []);
  const expanded = $derived(open && items.length > 0);

  // si è passati a un'altra sezione (barra laterale): la ricerca finisce lì
  $effect(() => {
    if (app.section !== "search") untrack(reset);
  });
  $effect(() => {
    items;
    active = -1;
  });
  onDestroy(() => clearTimeout(timer));

  function reset() {
    clearTimeout(timer);
    text = settled = app.query = "";
    open = false;
  }

  function apply() {
    clearTimeout(timer);
    if (!text.trim()) return clear();
    settled = text;
    if (app.section !== "search") before = app.section;
    app.query = text;
    app.section = "search";
  }

  function clear() {
    if (app.section === "search") app.section = before;
    reset();
  }

  function oninput() {
    open = true;
    clearTimeout(timer);
    if (text.trim()) timer = setTimeout(apply, DELAY);
    else clear();
  }

  function choose(s: Suggestion) {
    text = s.query;
    apply();
    open = false;
    input.focus();
  }

  function onkeydown(e: KeyboardEvent) {
    // le scorciatoie della griglia (Canc, Ctrl+A, frecce…) non devono scattare mentre si scrive
    e.stopPropagation();
    if (isFind(e)) {
      e.preventDefault();
      input.select();
    } else if (e.key === "Escape") {
      e.preventDefault();
      if (expanded) open = false;
      else if (text) clear();
      else input.blur();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (!expanded) {
        settled = text;
        open = true;
        return;
      }
      // -1 = il testo scritto, prima della prima voce e dopo l'ultima
      const n = items.length + 1;
      active = ((active + 1 + (e.key === "ArrowDown" ? 1 : -1) + n) % n) - 1;
    } else if (e.key === "Enter") {
      if (expanded && active >= 0) choose(items[active]);
      else {
        apply();
        open = false;
      }
    }
  }

  const isFind = (e: KeyboardEvent) => (e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "f";

  function onglobalkey(e: KeyboardEvent) {
    if (!isFind(e)) return;
    e.preventDefault();
    if (app.viewer || app.editing || app.slideshow || app.dialog) return;
    input.focus();
    input.select();
  }
</script>

<svelte:window onkeydown={onglobalkey} />

<div class="search" class:filled={!!text}>
  <span class="glass"><Icon name="search" size={14} /></span>
  <input
    bind:this={input}
    bind:value={text}
    type="text"
    role="combobox"
    placeholder={tr("Cerca")}
    title={tr("Cerca persone, luoghi, date, testi (Ctrl+F)")}
    aria-label={tr("Cerca nella libreria")}
    aria-autocomplete="list"
    aria-expanded={expanded}
    aria-controls={listId}
    aria-activedescendant={expanded && active >= 0 ? `${listId}-${active}` : undefined}
    autocomplete="off"
    spellcheck="false"
    {oninput}
    {onkeydown}
    onblur={() => (open = false)}
  />
  {#if text}
    <button
      class="clear"
      title={tr("Svuota la ricerca")}
      aria-label={tr("Svuota la ricerca")}
      onclick={() => {
        clear();
        input.focus();
      }}
    >
      <Icon name="close" size={11} />
    </button>
  {/if}
  <!-- il pulsante del mouse premuto non deve togliere il fuoco al campo -->
  <div class="list" id={listId} role="listbox" aria-label={tr("Suggerimenti")} tabindex="-1" hidden={!expanded} onmousedown={(e) => e.preventDefault()}>
    {#each items as s, i (s.kind + s.query)}
      <!-- svelte-ignore a11y_click_events_have_key_events (la tastiera è gestita dal campo) -->
      <div
        class="option"
        class:active={i === active}
        id="{listId}-{i}"
        role="option"
        tabindex="-1"
        aria-selected={i === active}
        title={KINDS[s.kind]}
        onclick={() => choose(s)}
        onmousemove={() => (active = i)}
      >
        <Icon name={ICONS[s.kind]} size={15} />
        <span class="label">{s.label}</span>
        <span class="count">{num(s.count)}</span>
      </div>
    {/each}
  </div>
</div>

<style>
  .search {
    position: relative;
    flex: 0 1 180px;
    width: 180px;
    min-width: 110px;
    transition: flex-basis 0.15s ease;
  }
  .search:focus-within,
  .search.filled {
    flex-basis: 260px;
  }
  input {
    width: 100%;
    height: 28px;
    padding: 0 26px 0 28px;
    border: 1px solid transparent;
    border-radius: 7px;
    background: var(--bg-active);
    color: var(--text);
    font: inherit;
    font-size: 13px;
    outline: none;
  }
  input::placeholder {
    color: var(--text-2);
  }
  input:focus {
    border-color: var(--accent);
    background: var(--bg);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 30%, transparent);
  }
  .glass {
    position: absolute;
    left: 8px;
    top: 7px;
    line-height: 0;
    color: var(--text-2);
    pointer-events: none;
  }
  .clear {
    position: absolute;
    right: 5px;
    top: 5px;
    width: 18px;
    height: 18px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    color: var(--text-2);
  }
  .clear:hover {
    background: var(--bg-hover);
    color: var(--text);
  }
  .list {
    position: absolute;
    top: 34px;
    right: 0;
    width: max(100%, 260px);
    padding: 5px;
    border-radius: 10px;
    background: var(--bg);
    border: 1px solid var(--line);
    box-shadow: var(--shadow);
  }
  .option {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 5px 8px;
    border-radius: 6px;
    font-size: 13px;
    cursor: default;
  }
  .option.active {
    background: var(--accent);
    color: #fff;
  }
  .label {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    color: var(--text-2);
    font-size: 12px;
  }
  .option.active .count {
    color: inherit;
  }
</style>
