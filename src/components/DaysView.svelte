<script lang="ts">
  // Vista "Giorni": un mosaico per ogni giornata, con una foto grande in evidenza.
  import { onMount, tick } from "svelte";
  import type { Asset } from "../lib/api";
  import { dayLongLabel, plural } from "../lib/format";
  import { byDay, keyPhoto } from "../lib/groups";
  import { clickThumb, inSelection, selectable } from "../lib/actions";
  import { app, goTo, selected } from "../lib/state.svelte";
  import Thumb from "./Thumb.svelte";

  let { items, onopen }: { items: Asset[]; onopen: (index: number) => void } = $props();

  const PAD = 20;
  const GAP = 3;
  const HEADER = 62;
  const BOTTOM = 26;

  let scroller: HTMLDivElement;
  let width = $state(0);
  let height = $state(0);
  let scrollTop = $state(0);

  interface Cell { a: Asset; i: number; x: number; y: number; s: number; more: number }
  interface Section { key: string; t: number; count: number; top: number; h: number; cells: Cell[] }

  const days = $derived(byDay(items));

  const layout = $derived.by(() => {
    if (!width) return { sections: [] as Section[], total: 0 };
    const cols = width < 900 ? 4 : width < 1400 ? 5 : 6;
    const inner = width - PAD * 2;
    const tile = (inner - GAP * (cols - 1)) / cols;
    const step = tile + GAP;
    const sections: Section[] = [];
    let y = 0;
    for (const g of days) {
      // in evidenza la foto "migliore" del giorno, poi le altre in ordine
      const hero = g.items.length >= 5 ? keyPhoto(g.items) : null;
      const ordered = hero ? [hero, ...g.items.filter((a) => a !== hero)] : g.items;
      const cap = 3 * cols - (hero ? 3 : 0);
      const shown = Math.min(ordered.length, cap);
      const used: boolean[][] = [];
      const take = (r: number, c: number) => ((used[r] ??= [])[c] = true);
      const cells: Cell[] = [];
      let maxRow = 0;
      for (let k = 0; k < shown; k++) {
        const a = ordered[k];
        const i = g.start + g.items.indexOf(a);
        if (k === 0 && hero) {
          take(0, 0); take(0, 1); take(1, 0); take(1, 1);
          cells.push({ a, i, x: PAD, y: 0, s: tile * 2 + GAP, more: 0 });
          maxRow = 1;
          continue;
        }
        let r = 0, c = 0;
        while (used[r]?.[c]) {
          if (++c >= cols) { c = 0; r++; }
        }
        take(r, c);
        maxRow = Math.max(maxRow, r);
        cells.push({ a, i, x: PAD + c * step, y: r * step, s: tile, more: 0 });
      }
      if (ordered.length > shown) cells[cells.length - 1].more = ordered.length - shown;
      const h = HEADER + (maxRow + 1) * step + BOTTOM;
      sections.push({ key: g.key, t: g.t, count: g.items.length, top: y, h, cells });
      y += h;
    }
    return { sections, total: y };
  });

  const visible = $derived(
    layout.sections.filter((s) => s.top + s.h > scrollTop - 800 && s.top < scrollTop + height + 800),
  );

  const active = $derived(inSelection());

  /** Foto toccate dal rettangolo di selezione. */
  function hit(x0: number, y0: number, x1: number, y1: number) {
    const out: number[] = [];
    for (const s of layout.sections) {
      if (s.top > y1 || s.top + s.h < y0) continue;
      for (const c of s.cells) {
        const y = s.top + HEADER + c.y;
        if (c.x <= x1 && c.x + c.s >= x0 && y <= y1 && y + c.s >= y0) out.push(c.a.id);
      }
    }
    return out;
  }

  onMount(async () => {
    await tick();
    const target = app.scrollTo?.view === "days" ? app.scrollTo.t : null;
    app.scrollTo = null;
    if (target !== null) {
      const s = layout.sections.find((s) => s.t >= target) ?? layout.sections.at(-1);
      scroller.scrollTo({ top: s ? s.top : 0 });
    } else {
      scroller.scrollTo({ top: scroller.scrollHeight });
    }
  });
</script>

<div
  class="scroller"
  bind:this={scroller}
  bind:clientWidth={width}
  bind:clientHeight={height}
  onscroll={(e) => (scrollTop = e.currentTarget.scrollTop)}
  use:selectable={hit}
>
  <div class="spacer" style:height="{layout.total}px">
    {#each visible as s (s.key)}
      <section style:top="{s.top}px" style:height="{s.h}px">
        <header>
          <h2>{dayLongLabel(s.t)}</h2>
          <span>{plural(s.count, "elemento", "elementi")}</span>
        </header>
        <div class="mosaic">
          {#each s.cells as c (c.a.id)}
            <div class="cell" style:left="{c.x}px" style:top="{c.y}px" style:width="{c.s}px" style:height="{c.s}px">
              <Thumb
                asset={c.a}
                px={c.s}
                selecting={active}
                selected={selected.has(c.a.id)}
                onclick={(e) => clickThumb(e, items, c.i, onopen)}
              />
              {#if c.more}
                <button class="more" onclick={() => goTo("all", s.t)}>+{c.more}</button>
              {/if}
            </div>
          {/each}
        </div>
      </section>
    {/each}
  </div>
</div>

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
  section {
    position: absolute;
    left: 0;
    right: 0;
  }
  header {
    height: 62px;
    padding: 18px 20px 0;
    display: flex;
    align-items: baseline;
    gap: 12px;
  }
  h2 {
    margin: 0;
    font: 600 21px/1.2 var(--font-display);
    letter-spacing: -0.01em;
  }
  header span {
    color: var(--text-2);
    font-size: 13px;
  }
  .mosaic {
    position: relative;
  }
  .cell {
    position: absolute;
    border-radius: 4px;
    overflow: hidden;
  }
  .more {
    position: absolute;
    inset: 0;
    background: rgba(0, 0, 0, 0.45);
    color: #fff;
    font: 600 22px var(--font-display);
  }
  .more:hover {
    background: rgba(0, 0, 0, 0.55);
  }
</style>
