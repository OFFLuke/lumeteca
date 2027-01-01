<script lang="ts">
  // Griglia quadrata virtualizzata: disegna solo le righe visibili, quindi
  // regge decine di migliaia di elementi senza rallentare.
  import { onMount, tick } from "svelte";
  import type { Asset } from "../lib/api";
  import { dayLabel, monthYearLabel } from "../lib/format";
  import { clickThumb, inSelection, selectable } from "../lib/actions";
  import { app, selected, ZOOM_TILES } from "../lib/state.svelte";
  import { tr } from "../lib/i18n";
  import Thumb from "./Thumb.svelte";

  let { items, onopen }: { items: Asset[]; onopen: (index: number) => void } = $props();

  const GAP = 2;
  const OVERSCAN = 3;

  let scroller: HTMLDivElement;
  let width = $state(0);
  let height = $state(0);
  let scrollTop = $state(0);

  const cols = $derived(Math.max(1, Math.round(width / ZOOM_TILES[app.zoom])));
  const tile = $derived(width > 0 ? (width - GAP * (cols - 1)) / cols : 0);
  const rowH = $derived(tile + GAP);
  const rows = $derived(Math.ceil(items.length / cols));
  // righe tenute vive fuori schermo: almeno mezza finestra sopra e sotto, così uno
  // scorrimento normale non distrugge e ricrea di continuo le celle
  const overscan = $derived(Math.max(OVERSCAN, Math.ceil(height / 2 / (rowH || 1))));
  const first = $derived(Math.max(0, Math.floor(scrollTop / rowH) - overscan));
  const last = $derived(Math.min(rows, Math.ceil((scrollTop + height) / rowH) + overscan));
  const visible = $derived.by(() => {
    const out: { a: Asset; i: number }[] = [];
    for (let i = first * cols; i < Math.min(items.length, last * cols); i++) out.push({ a: items[i], i });
    return out;
  });
  // etichetta data in alto
  const topItem = $derived(items[Math.min(items.length - 1, Math.floor(scrollTop / rowH) * cols)]);
  // in "Senza data" il giorno è solo un suggerimento: la data del file
  const suggest = $derived(app.section === "nodate");
  const topDay = $derived(topItem ? (app.zoom <= 1 ? monthYearLabel(topItem.t) : dayLabel(topItem.t)) : "");
  const topLabel = $derived(suggest && topDay ? tr("Data suggerita: {0}", topDay) : topDay);

  // Mantiene la stessa foto in alto quando cambia lo zoom.
  let anchor = 0;
  let lastCols = 0;
  $effect(() => {
    const c = cols;
    if (lastCols && c !== lastCols && scroller) {
      const target = Math.floor(anchor / c) * rowH;
      tick().then(() => scroller.scrollTo({ top: target }));
    }
    lastCols = c;
  });

  const active = $derived(inSelection());

  /** Foto toccate dal rettangolo di selezione. */
  function hit(x0: number, y0: number, x1: number, y1: number) {
    const c0 = Math.max(0, Math.ceil((x0 - tile) / rowH)), c1 = Math.min(cols - 1, Math.floor(x1 / rowH));
    const r0 = Math.max(0, Math.ceil((y0 - tile) / rowH)), r1 = Math.min(rows - 1, Math.floor(y1 / rowH));
    const out: number[] = [];
    for (let r = r0; r <= r1; r++)
      for (let c = c0; c <= c1; c++) if (r * cols + c < items.length) out.push(items[r * cols + c].id);
    return out;
  }

  function onScroll() {
    // un evento può arrivare ancora mentre si cambia vista
    if (!scroller) return;
    scrollTop = scroller.scrollTop;
    anchor = Math.floor(scrollTop / rowH) * cols;
  }

  function scrollToTime(t: number) {
    let i = items.findIndex((a) => a.t >= t);
    if (i < 0) i = items.length - 1;
    scroller.scrollTo({ top: Math.floor(i / cols) * rowH });
  }

  // Ctrl + rotellina = zoom
  function onWheel(e: WheelEvent) {
    if (!e.ctrlKey) return;
    e.preventDefault();
    app.zoom = Math.max(0, Math.min(ZOOM_TILES.length - 1, app.zoom + (e.deltaY > 0 ? -1 : 1)));
  }

  onMount(async () => {
    await tick();
    if (app.scrollTo?.view === "all") {
      scrollToTime(app.scrollTo.t);
      app.scrollTo = null;
    } else {
      // si parte dalle foto più recenti, in fondo
      scroller.scrollTo({ top: scroller.scrollHeight });
    }
  });
</script>

<div
  class="scroller"
  bind:this={scroller}
  bind:clientWidth={width}
  bind:clientHeight={height}
  onscroll={onScroll}
  onwheel={onWheel}
  use:selectable={hit}
>
  <div class="spacer" style:height="{rows * rowH}px">
    {#each visible as { a, i } (a.id)}
      <div
        class="cell"
        style:width="{tile}px"
        style:height="{tile}px"
        style:transform="translate({(i % cols) * (tile + GAP)}px, {Math.floor(i / cols) * rowH}px)"
      >
        <Thumb
          asset={a}
          px={tile}
          badges={tile > 60}
          fit={app.aspect}
          {suggest}
          selecting={active}
          selected={selected.has(a.id)}
          onclick={(e) => clickThumb(e, items, i, onopen)}
        />
      </div>
    {/each}
  </div>
</div>
{#if topLabel && items.length}
  <div class="date-pill">{topLabel}</div>
{/if}

<style>
  .scroller {
    position: absolute;
    inset: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding-top: var(--top, 52px);
  }
  .spacer {
    position: relative;
  }
  .cell {
    position: absolute;
    top: 0;
    left: 0;
    will-change: transform;
  }
  .date-pill {
    position: absolute;
    top: calc(var(--top, 52px) + 8px);
    left: 16px;
    padding: 4px 12px;
    border-radius: 99px;
    background: var(--toolbar);
    backdrop-filter: blur(20px) saturate(1.6);
    font-family: var(--font-display);
    font-weight: 600;
    font-size: 15px;
    box-shadow: 0 1px 6px rgba(0, 0, 0, 0.12);
    pointer-events: none;
  }
</style>
