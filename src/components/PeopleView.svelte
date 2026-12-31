<script lang="ts">
  // Elenco delle persone riconosciute: volto, nome e numero di foto.
  // Clic apre la persona; Ctrl/⌘/Maiusc + clic seleziona più persone da unire.
  import { faceUrl, type Person } from "../lib/api";
  import { plural } from "../lib/format";
  import { mergePersons, openPerson, renamePerson } from "../lib/people";
  import { app } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import { tr } from "../lib/i18n";

  let selected = $state<number[]>([]);
  let editing = $state<number | null>(null);
  let draft = $state("");
  let busy = $state(false);
  // modalità selezione: un clic seleziona invece di aprire (per unire senza Ctrl)
  let selecting = $state(false);

  const running = $derived(!!app.faceProgress && app.faceProgress.total > 0);
  // le persone che non ci sono più (unite) escono dalla selezione
  $effect(() => {
    const ids = new Set(app.persons.map((p) => p.id));
    if (selected.some((id) => !ids.has(id))) selected = selected.filter((id) => ids.has(id));
  });

  function click(e: MouseEvent, p: Person) {
    if (selecting || e.ctrlKey || e.metaKey || e.shiftKey) {
      selected = selected.includes(p.id) ? selected.filter((x) => x !== p.id) : [...selected, p.id];
    } else if (selected.length) {
      selected = [];
    } else {
      openPerson(p.id);
    }
  }

  function startEdit(e: Event, p: Person) {
    e.stopPropagation();
    editing = p.id;
    draft = p.name ?? "";
  }

  async function commit() {
    if (editing == null) return;
    const id = editing;
    editing = null;
    await renamePerson(id, draft);
  }

  function onkey(e: KeyboardEvent) {
    if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur();
    else if (e.key === "Escape") editing = null;
  }

  async function merge() {
    if (selected.length < 2 || busy) return;
    busy = true;
    try {
      await mergePersons(selected);
      selected = [];
      selecting = false;
    } finally {
      busy = false;
    }
  }

  function focus(el: HTMLInputElement) {
    el.focus();
    el.select();
  }
</script>

<div class="scroller">
  {#if app.persons.length === 0}
    <div class="empty">
      <Icon name="people" size={44} />
      {#if running}
        <p>{tr("Riconoscimento dei volti in corso…")}</p>
        <span>{tr("{0} di {1} foto analizzate", app.faceProgress?.done ?? 0, app.faceProgress?.total ?? 0)}</span>
      {:else}
        <p>{tr("Nessuna persona trovata")}</p>
        <span>{tr("Le persone compaiono qui quando il loro volto è presente in almeno tre foto.")}</span>
      {/if}
    </div>
  {:else}
    <div class="top">
      <button
        class="select-btn"
        class:on={selecting}
        onclick={() => {
          selecting = !selecting;
          selected = [];
        }}>{selecting ? tr("Fine") : tr("Seleziona")}</button
      >
    </div>
    {#if selecting && !selected.length}
      <p class="hint">{tr("Scegli due o più persone che sono la stessa, poi premi Unisci.")}</p>
    {/if}
    <div class="grid">
      {#each app.persons as p (p.id)}
        <div
          class="person"
          class:sel={selected.includes(p.id)}
          role="button"
          tabindex="0"
          onclick={(e) => click(e, p)}
          onkeydown={(e) => e.key === "Enter" && openPerson(p.id)}
        >
          <div class="face">
            {#if p.cover != null}<img src={faceUrl(p.cover)} alt="" loading="lazy" draggable="false" />{/if}
            {#if selected.includes(p.id)}<span class="check">✓</span>{/if}
          </div>
          {#if editing === p.id}
            <input
              class="name-input"
              bind:value={draft}
              placeholder={tr("Aggiungi nome")}
              onclick={(e) => e.stopPropagation()}
              onkeydown={onkey}
              onblur={commit}
              use:focus
            />
          {:else}
            <button class="name" class:unnamed={!p.name} onclick={(e) => startEdit(e, p)}>
              {p.name ?? tr("Aggiungi nome")}
            </button>
          {/if}
          <span class="count">{plural(p.count, "foto|una", "foto|più")}</span>
        </div>
      {/each}
    </div>
    {#if running}
      <p class="note">{tr("Analisi dei volti: {0} di {1} foto", app.faceProgress?.done ?? 0, app.faceProgress?.total ?? 0)}</p>
    {:else if !selected.length && !selecting}
      <p class="note">{tr("Due persone uguali? Premi Seleziona, sceglile e uniscile. Dare lo stesso nome a due persone le unisce.")}</p>
    {/if}
  {/if}
</div>

{#if selected.length}
  <div class="bar">
    <span>{plural(selected.length, "persona selezionata", "persone selezionate")}</span>
    <button
      class="ghost"
      onclick={() => {
        selected = [];
        selecting = false;
      }}>{tr("Annulla")}</button
    >
    <button class="primary" disabled={selected.length < 2 || busy} onclick={merge}>{tr("Unisci")}</button>
  </div>
{/if}

<style>
  .scroller {
    position: absolute;
    inset: 0;
    overflow-y: auto;
    padding: 76px 28px 90px;
  }
  .top {
    display: flex;
    justify-content: flex-end;
    margin: -8px 0 10px;
  }
  .select-btn {
    padding: 4px 14px;
    border-radius: 7px;
    font-size: 13px;
    font-weight: 500;
    background: var(--bg-hover);
  }
  .select-btn.on {
    background: var(--accent);
    color: white;
  }
  .hint {
    margin: 0 0 14px;
    text-align: center;
    font-size: 13px;
    color: var(--text-2);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(136px, 1fr));
    gap: 26px 18px;
  }
  .person {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 8px 4px;
    border-radius: 12px;
    cursor: default;
    outline: none;
  }
  .person:focus-visible {
    box-shadow: 0 0 0 2px var(--accent);
  }
  .face {
    position: relative;
    width: 112px;
    height: 112px;
    border-radius: 50%;
    overflow: hidden;
    background: var(--bg-active);
    transition: transform 0.15s ease, box-shadow 0.15s ease;
  }
  .person:hover .face {
    transform: scale(1.03);
  }
  .person.sel .face {
    box-shadow: 0 0 0 3px var(--bg), 0 0 0 6px var(--accent);
  }
  .face img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .check {
    position: absolute;
    right: 6px;
    bottom: 6px;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--accent);
    color: white;
    font-size: 14px;
    font-weight: 700;
    border: 2px solid var(--bg);
  }
  .name {
    max-width: 100%;
    padding: 1px 6px;
    border-radius: 5px;
    font-weight: 600;
    font-size: 13.5px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .name:hover {
    background: var(--bg-hover);
  }
  .name.unnamed {
    color: var(--accent);
    font-weight: 500;
  }
  .name-input {
    width: 100%;
    max-width: 150px;
    padding: 2px 6px;
    border: 1px solid var(--accent);
    border-radius: 5px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: 13.5px;
    text-align: center;
    outline: none;
  }
  .count {
    font-size: 12px;
    color: var(--text-3);
  }
  .note {
    margin: 34px 0 0;
    text-align: center;
    font-size: 12px;
    color: var(--text-3);
  }
  .empty {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    color: var(--text-3);
    text-align: center;
  }
  .empty p {
    margin: 10px 0 0;
    font-size: 15px;
    color: var(--text-2);
  }
  .empty span {
    font-size: 12.5px;
    max-width: 320px;
  }
  .bar {
    position: absolute;
    left: 50%;
    bottom: 22px;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 8px 8px 16px;
    border-radius: 12px;
    background: var(--toolbar);
    backdrop-filter: blur(24px) saturate(1.8);
    box-shadow: 0 4px 22px rgba(0, 0, 0, 0.2);
    border: 1px solid var(--line);
    font-size: 13px;
    z-index: 6;
  }
  .bar span {
    margin-right: 6px;
    color: var(--text-2);
  }
  .bar button {
    padding: 5px 14px;
    border-radius: 7px;
    font-size: 13px;
    font-weight: 500;
  }
  .ghost:hover {
    background: var(--bg-hover);
  }
  .primary {
    background: var(--accent);
    color: white;
  }
  .primary:disabled {
    opacity: 0.45;
  }
</style>
