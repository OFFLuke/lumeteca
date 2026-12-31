<script lang="ts">
  // Scheda Libreria: anni, mesi e tutte le foto.
  import type { Asset } from "../lib/api";
  import { monthYearLabel, plural, yearOf } from "../lib/format";
  import { byMonth, byYear, keyPhoto, type Group } from "../lib/groups";
  import { SECTIONS } from "../lib/state.svelte";
  import Icon from "../components/Icon.svelte";
  import Cards, { type Card } from "./Cards.svelte";
  import { library } from "./data.svelte";
  import Grid from "./Grid.svelte";
  import { insets } from "./insets.svelte";
  import { tr } from "../lib/i18n";

  type View = "years" | "months" | "all";
  const VIEWS: [View, string][] = [["years", tr("Anni")], ["months", tr("Mesi")], ["all", tr("Tutte")]];

  const items = $derived(library.all.filter(SECTIONS.library.test));
  let view = $state<View>("all");
  /** istante a cui si è arrivati, `null` = in fondo, alle più recenti */
  let at = $state<number | null>(null);
  let grid = $state<Grid>();
  let range = $state("");

  const groups = $derived(view === "years" ? byYear(items) : view === "months" ? byMonth(items) : []);
  const cards = $derived(
    groups.map((g): Card => ({
      key: g.key,
      title: view === "years" ? String(yearOf(g.t)) : monthYearLabel(g.t),
      sub: plural(g.items.length, "elemento", "elementi"),
      cover: keyPhoto(g.items),
    })),
  );

  /** ultimo elemento che inizia entro `t` */
  const indexAt = (list: { t: number }[], t: number) => {
    const next = list.findIndex((x) => x.t > t);
    return Math.max(0, (next < 0 ? list.length : next) - 1);
  };
  const firstFrom = (list: Asset[], t: number) => Math.max(0, list.findIndex((x) => x.t >= t));

  function pick(g: Group) {
    at = g.t;
    view = view === "years" ? "months" : "all";
  }
</script>

{#if !items.length}
  <div class="empty"><Icon name="library" size={44} /><p>{tr("Nessuna foto")}</p><span>{tr("Le foto della libreria sul PC compariranno qui.")}</span></div>
{:else if view === "all"}
  <Grid
    bind:this={grid}
    bind:range
    {items}
    startAt={at == null ? -1 : firstFrom(items, at)}
    top={insets.head}
    bottom={insets.bottom + 62}
    onposition={(i) => (at = i < 0 ? null : (items[i]?.t ?? null))}
  />
{:else}
  {#key view}
    <Cards {cards} startAt={at == null ? -1 : indexAt(groups, at)} top={insets.head + 8} bottom={insets.bottom + 62} onpick={(i) => pick(groups[i])} />
  {/key}
{/if}

<div class="head">
  <h1>{view === "all" && range ? range : tr("Libreria")}</h1>
  {#if view === "all" && items.length}
    <button class="round" aria-label={tr("Cambia numero di colonne")} onclick={() => grid?.cycle()}><Icon name="library" size={20} /></button>
  {/if}
</div>
{#if items.length}
  <div class="views" role="group" aria-label={tr("Vista")}>
    {#each VIEWS as [id, label]}
      <button class:on={view === id} aria-pressed={view === id} onclick={() => (view = id)}>{label}</button>
    {/each}
  </div>
{/if}

<style>
  .head {
    position: absolute;
    z-index: 2;
    inset: 0 0 auto;
    height: calc(var(--head) + 16px);
    padding: var(--safe-t) 12px 16px 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    background: linear-gradient(var(--bg) 45%, transparent);
    pointer-events: none;
  }
  .head button {
    pointer-events: auto;
  }
  h1 {
    margin: 0;
    font-size: 24px;
    font-weight: 700;
    letter-spacing: -0.02em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .views {
    position: absolute;
    z-index: 2;
    left: 50%;
    bottom: calc(var(--bottom) + 9px);
    transform: translateX(-50%);
    display: flex;
    padding: 0 3px;
    border-radius: 23px;
    background: var(--toolbar);
    -webkit-backdrop-filter: blur(24px) saturate(1.8);
    backdrop-filter: blur(24px) saturate(1.8);
    box-shadow: 0 2px 14px rgba(0, 0, 0, 0.18);
  }
  .views button {
    position: relative;
    height: 46px;
    min-width: 78px;
    padding: 0 14px;
    font-size: 14px;
    font-weight: 600;
    color: var(--text-2);
  }
  .views .on {
    color: var(--text);
  }
  .views .on::before {
    content: "";
    position: absolute;
    z-index: -1;
    inset: 4px 0;
    border-radius: 19px;
    background: var(--bg-active);
  }
</style>
