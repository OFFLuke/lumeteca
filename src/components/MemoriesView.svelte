<script lang="ts">
  // Ricordi: schede grandi per tipo; aprendone una, la griglia delle sue foto.
  import type { Asset } from "../lib/api";
  import { docs, docsVersion } from "../lib/docs.svelte";
  import { plural } from "../lib/format";
  import { buildMemories, type Memory, type MemoryKind } from "../lib/memories";
  import { today } from "../lib/search";
  import { app } from "../lib/state.svelte";
  import GridAll from "./GridAll.svelte";
  import Icon from "./Icon.svelte";
  import Thumb from "./Thumb.svelte";
  import { tr } from "../lib/i18n";

  let { onopen }: { onopen: (list: Asset[], index: number) => void } = $props();

  const SECTIONS: { kind: MemoryKind; title: string }[] = [
    { kind: "today", title: tr("In questo giorno") },
    { kind: "trip", title: tr("Viaggi") },
    { kind: "event", title: tr("Giornate") },
    { kind: "year", title: tr("Il meglio di ogni anno") },
    { kind: "person", title: tr("Persone") },
  ];
  const FIRST = 6;
  const MORE = 24;

  const memories = $derived.by(() => {
    docsVersion();
    return buildMemories({ assets: app.assets, docs: docs.byId, links: docs.persons, persons: app.persons, today: today() });
  });
  const groups = $derived(
    SECTIONS.map((s) => ({ ...s, list: memories.filter((m) => m.kind === s.kind) })).filter((s) => s.list.length),
  );
  /** schede mostrate per tipo: le altre si caricano a richiesta */
  let limits = $state<Partial<Record<MemoryKind, number>>>({});
  let openId = $state<string | null>(null);
  const current = $derived(memories.find((m) => m.id === openId));

  let scroller = $state<HTMLDivElement>();
  let scrollTop = 0;

  function show(m: Memory) {
    scrollTop = scroller?.scrollTop ?? 0;
    // la griglia parte dalle foto più recenti: un ricordo si guarda dall'inizio
    app.scrollTo = { view: "all", t: m.items[0].t };
    openId = m.id;
  }

  // tornando all'elenco si ritrova il punto di prima
  const restoreScroll = (el: HTMLDivElement) => {
    el.scrollTop = scrollTop;
  };
</script>

{#if current}
  <div class="detail">
    {#key current.id}
      <GridAll items={current.items} onopen={(i) => onopen(current.items, i)} />
    {/key}
    <div class="head">
      <button class="icon-btn" title={tr("Tutti i ricordi")} aria-label={tr("Tutti i ricordi")} onclick={() => (openId = null)}>
        <Icon name="back" size={17} />
      </button>
      <h2>{current.title}</h2>
      <span class="sub">
        {#if current.dates && current.dates !== current.title}{current.dates} ·{/if}
        {plural(current.items.length, "elemento", "elementi")}
      </span>
      <button class="btn primary" onclick={() => (app.slideshow = { list: current.items, index: 0 })}>
        <Icon name="play" size={13} fill /> {tr("Riproduci")}
      </button>
    </div>
  </div>
{:else if groups.length}
  <div class="scroller" bind:this={scroller} use:restoreScroll>
    {#each groups as g (g.kind)}
      {@const limit = limits[g.kind] ?? FIRST}
      <section aria-label={g.title}>
        <h2>{g.title}</h2>
        <div class="cards">
          {#each g.list.slice(0, limit) as m (m.id)}
            <div class="card">
              <!-- inert: l'unico pulsante della scheda è quello sopra, con il nome del ricordo -->
              <div class="cover" inert><Thumb asset={m.cover} px={480} badges={false} /></div>
              <button class="open" onclick={() => show(m)}>
                <strong>{m.title}</strong>
                <span>
                  {#if m.dates && m.dates !== m.title}{m.dates} ·{/if}
                  {plural(m.items.length, "elemento", "elementi")}
                </span>
              </button>
            </div>
          {/each}
        </div>
        {#if g.list.length > limit}
          <button class="btn more" onclick={() => (limits[g.kind] = limit + MORE)}>
            {tr("Mostra altri {0}", Math.min(MORE, g.list.length - limit))}
          </button>
        {/if}
      </section>
    {/each}
  </div>
{:else}
  <div class="empty">
    <Icon name="memories" size={44} />
    <p>{tr("Nessun ricordo")}</p>
    <span>{tr("I ricordi nascono dalle foto con una data: viaggi, giornate con molti scatti, anniversari e persone con un nome.")}</span>
  </div>
{/if}

<style>
  .scroller {
    position: absolute;
    inset: 0;
    overflow-y: auto;
    padding: 72px 28px 40px;
  }
  section {
    margin-bottom: 34px;
  }
  h2 {
    margin: 0 0 12px;
    font: 700 17px var(--font-display);
    letter-spacing: -0.01em;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(290px, 1fr));
    gap: 16px;
  }
  .card {
    position: relative;
    aspect-ratio: 3 / 2;
    border-radius: 14px;
    overflow: hidden;
    box-shadow: 0 1px 6px rgba(0, 0, 0, 0.14);
  }
  .cover {
    height: 100%;
  }
  .open {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 14px 16px;
    border-radius: inherit;
    text-align: left;
    color: #fff;
    background: linear-gradient(transparent 45%, rgba(0, 0, 0, 0.7));
  }
  .open:hover {
    background-color: rgba(255, 255, 255, 0.08);
  }
  .open:focus-visible {
    outline: 3px solid var(--accent);
    outline-offset: -3px;
  }
  .open strong {
    font: 700 21px/1.2 var(--font-display);
    letter-spacing: -0.01em;
    overflow-wrap: anywhere;
  }
  .open span {
    margin-top: 2px;
    font-size: 13px;
  }
  .more {
    margin-top: 14px;
  }
  .detail {
    position: absolute;
    inset: 0;
    /* la griglia lascia libero lo spazio della barra in alto e dell'intestazione */
    --top: 104px;
  }
  .head {
    position: absolute;
    top: 52px;
    left: 0;
    right: 10px;
    height: 52px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 14px;
    background: var(--toolbar);
    backdrop-filter: blur(24px) saturate(1.8);
    border-bottom: 1px solid var(--line);
    z-index: 4;
  }
  .head h2 {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sub {
    flex: 1;
    font-size: 13px;
    color: var(--text-2);
    white-space: nowrap;
  }
  .empty {
    position: absolute;
    inset: 0;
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
    max-width: 340px;
  }
</style>
