<script lang="ts">
  // Scheda Cerca: suggerimenti e risultati, dai più recenti.
  import { onDestroy } from "svelte";
  import { docsVersion } from "../lib/docs.svelte";
  import { plural } from "../lib/format";
  import { searchAssets, suggest, suggestionCandidates } from "../lib/search";
  import Icon from "../components/Icon.svelte";
  import { library } from "./data.svelte";
  import Grid from "./Grid.svelte";
  import { insets } from "./insets.svelte";
  import { num, tr } from "../lib/i18n";

  const ICONS = { person: "people", place: "map", date: "calendar", type: "album", keyword: "tag" };

  let input: HTMLInputElement;
  let text = $state("");
  /** testo cercato: segue quello scritto con un piccolo ritardo */
  let query = $state("");
  let focused = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => clearTimeout(timer));

  const candidates = $derived.by(() => {
    docsVersion();
    return suggestionCandidates(library.all);
  });
  const results = $derived.by(() => {
    docsVersion();
    return query.trim() ? searchAssets(query, library.all).reverse() : [];
  });
  const hints = $derived(focused && query.trim() ? suggest(query, library.all, candidates, 5) : []);
  /** idee da cui partire: i più frequenti di ogni tipo */
  const ideas = $derived(
    (["person", "place", "date", "type"] as const).flatMap((kind) =>
      candidates.filter((c) => c.kind === kind).sort((a, b) => b.weight - a.weight).slice(0, 4),
    ),
  );

  function oninput() {
    clearTimeout(timer);
    timer = setTimeout(() => (query = text), 180);
  }
  function set(q: string) {
    clearTimeout(timer);
    text = query = q;
    input.blur();
  }
</script>

{#if query.trim()}
  {#if results.length}
    {#key query}<Grid items={results} top={insets.safeTop + 100} bottom={insets.bottom} />{/key}
  {:else}
    <div class="empty"><Icon name="search" size={40} /><p>{tr("Nessun risultato")}</p><span>{tr("Prova con un nome, un luogo, una data o una parola che compare nella foto.")}</span></div>
  {/if}
{:else}
  <div class="scroller ideas">
    <h1>{tr("Cerca")}</h1>
    <div class="chips">
      {#each ideas as c (c.kind + c.text)}
        <button onclick={() => set(c.kind === "date" || c.kind === "type" || !/\s/.test(c.label) ? c.label : `"${c.label}"`)}>
          <Icon name={ICONS[c.kind]} size={17} />{c.label}
        </button>
      {/each}
    </div>
  </div>
{/if}

<div class="head">
  <form
    role="search"
    action="."
    onsubmit={(e) => {
      e.preventDefault();
      set(text);
    }}
  >
    <Icon name="search" size={18} />
    <input
      bind:this={input}
      bind:value={text}
      type="search"
      enterkeyhint="search"
      autocomplete="off"
      autocorrect="off"
      spellcheck="false"
      placeholder={tr("Persone, luoghi, date, testo…")}
      aria-label={tr("Cerca nelle foto")}
      {oninput}
      onfocus={() => (focused = true)}
      onblur={() => (focused = false)}
    />
    {#if text}
      <button type="button" aria-label={tr("Cancella")} onpointerdown={(e) => e.preventDefault()} onclick={() => { text = query = ""; input.focus(); }}>
        <Icon name="close" size={16} />
      </button>
    {/if}
  </form>
  {#if query.trim()}<p role="status">{plural(results.length, "elemento", "elementi")}</p>{/if}
  {#if hints.length}
    <ul>
      {#each hints as h (h.kind + h.query)}
        <li>
          <!-- il fuoco resta nel campo finché il tocco non è finito, altrimenti l'elenco sparisce prima -->
          <button onpointerdown={(e) => e.preventDefault()} onclick={() => set(h.query)}>
            <Icon name={ICONS[h.kind]} size={18} /><span>{h.label}</span><small>{num(h.count)}</small>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .head {
    position: absolute;
    z-index: 2;
    inset: 0 0 auto;
    padding: calc(var(--safe-t) + 10px) 16px 6px;
    background: var(--toolbar);
    -webkit-backdrop-filter: blur(24px) saturate(1.8);
    backdrop-filter: blur(24px) saturate(1.8);
  }
  form {
    display: flex;
    align-items: center;
    height: 46px;
    padding-left: 12px;
    border-radius: 13px;
    background: var(--bg-active);
    color: var(--text-2);
  }
  input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0 8px;
    border: 0;
    outline: none;
    background: none;
    color: var(--text);
    font: 17px var(--font);
    appearance: none;
    -webkit-user-select: text;
    user-select: text;
  }
  form:focus-within {
    outline: 2px solid var(--accent);
  }
  input::-webkit-search-cancel-button {
    display: none;
  }
  form button {
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
  }
  p[role] {
    margin: 6px 2px 0;
    font-size: 13px;
    color: var(--text-2);
  }
  ul {
    list-style: none;
    margin: 6px 0 0;
    padding: 0;
  }
  li button {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 46px;
    text-align: left;
    border-top: 1px solid var(--line);
  }
  li span {
    flex: 1;
  }
  small {
    color: var(--text-2);
  }
  .ideas {
    padding: calc(var(--safe-t) + 76px) 16px calc(var(--bottom) + 20px);
  }
  h1 {
    margin: 0 0 14px;
    font-size: 32px;
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  .chips button {
    display: flex;
    align-items: center;
    gap: 7px;
    min-height: 44px;
    padding: 0 15px;
    border-radius: 22px;
    background: var(--bg-elev);
  }
  .chips button:active {
    background: var(--bg-active);
  }
</style>
