<script lang="ts" module>
  const LEVELS = [3, 5, 8];
  const KEY = "foto.colonne";
  const load = () => {
    try {
      const n = Number(localStorage.getItem(KEY));
      return LEVELS.includes(n) ? n : 3;
    } catch {
      return 3;
    }
  };
  /** colonne, uguali in tutte le griglie */
  const grid = $state({ cols: load() });
</script>

<script lang="ts">
  // Griglia virtualizzata: esistono solo le miniature vicine allo schermo.
  import { onMount, tick, untrack } from "svelte";
  import { F, type Asset } from "../lib/api";
  import { dayLabel, monthYearLabel } from "../lib/format";
  import Thumb from "../components/Thumb.svelte";
  import { nav } from "./nav.svelte";
  import { tr } from "../lib/i18n";

  let {
    items,
    startAt = 0,
    top = 0,
    bottom = 0,
    range = $bindable(""),
    onposition,
  }: {
    items: Asset[];
    /** foto in cima all'apertura; -1 = si parte dal fondo */
    startAt?: number;
    /** spazio libero sopra e sotto, per le barre */
    top?: number;
    bottom?: number;
    /** date delle foto in vista */
    range?: string;
    /** prima foto in vista, -1 se si è in fondo */
    onposition?: (index: number) => void;
  } = $props();

  const GAP = 2;
  let el: HTMLDivElement;
  let width = $state(0);
  let height = $state(0);
  let scroll = $state(0);

  const cols = $derived(grid.cols);
  const tile = $derived(Math.max(1, (width - GAP * (cols - 1)) / cols));
  const step = $derived(tile + GAP);
  const rows = $derived(Math.ceil(items.length / cols));
  const topRow = $derived(Math.max(0, Math.floor((scroll + 1) / step)));
  const first = $derived(Math.max(0, topRow - 3) * cols);
  const last = $derived(Math.min(items.length, (Math.ceil((scroll + height) / step) + 3) * cols));
  const visible = $derived(items.slice(first, last));

  $effect(() => {
    const a = items[Math.min(topRow * cols, items.length - 1)];
    const b = items[Math.min(items.length, Math.ceil((scroll + height - top - bottom) / step) * cols) - 1];
    if (!a || !b) range = "";
    else if (a.f & F.NODATE) range = tr("Senza data");
    else {
      const [x, y] = [dayLabel(a.t), dayLabel(b.t)];
      range = x === y ? x : monthYearLabel(a.t);
    }
  });

  const position = () => (el.scrollTop + el.clientHeight >= el.scrollHeight - 4 ? -1 : topRow * cols);
  function onscroll() {
    if (!el) return; // evento arrivato a griglia già chiusa
    scroll = el.scrollTop;
    onposition?.(position());
  }

  onMount(() => {
    // le misure legate arrivano dopo il primo disegno: qui servono subito
    width = el.clientWidth;
    height = el.clientHeight;
    tick().then(() => {
      el.scrollTop = startAt < 0 ? el.scrollHeight : Math.floor(startAt / cols) * step;
      scroll = el.scrollTop;
    });
  });

  // chiuso il visore, la foto a cui si era arrivati torna in vista
  $effect(() => {
    const v = nav.viewed;
    untrack(() => {
      if (!v || v.list !== items || !el) return;
      const y = Math.floor(v.index / cols) * step;
      const free = height - top - bottom;
      if (y < el.scrollTop || y + tile > el.scrollTop + free) el.scrollTop = y - (free - tile) / 2;
    });
  });

  // ------------------------------------------------------------ pizzico

  let pinch: number | null = null;
  let pinched = 0;
  const spread = (e: TouchEvent) =>
    Math.hypot(e.touches[0].clientX - e.touches[1].clientX, e.touches[0].clientY - e.touches[1].clientY);

  /** Cambia le colonne tenendo fermo quello che sta all'altezza `y` dello schermo. */
  async function change(dir: number, y: number) {
    const next = LEVELS[LEVELS.indexOf(cols) + dir];
    if (!next) return;
    const at = Math.max(0, el.scrollTop + y - top);
    const index = Math.min(items.length - 1, Math.floor(at / step) * cols + (cols >> 1));
    const inside = (at % step) / step;
    grid.cols = next;
    try {
      localStorage.setItem(KEY, String(next));
    } catch {}
    await tick();
    el.scrollTop = Math.floor(index / next) * step + inside * step - (y - top);
    scroll = el.scrollTop;
  }

  function touchstart(e: TouchEvent) {
    pinch = e.touches.length === 2 ? spread(e) : null;
  }
  function touchmove(e: TouchEvent) {
    if (e.touches.length !== 2 || pinch == null) return;
    if (e.cancelable) e.preventDefault();
    pinched = e.timeStamp;
    const ratio = spread(e) / pinch;
    if (ratio < 1.35 && ratio > 0.74) return;
    pinch = spread(e);
    change(ratio > 1 ? -1 : 1, (e.touches[0].clientY + e.touches[1].clientY) / 2);
  }
  const touchend = () => (pinch = null);

  const nonPassive = (node: HTMLElement) => {
    node.addEventListener("touchmove", touchmove, { passive: false });
    return { destroy: () => node.removeEventListener("touchmove", touchmove) };
  };

  function open(e: MouseEvent, i: number) {
    if (e.timeStamp - pinched > 350) nav.openViewer(items, i);
  }

  /** Per chi non può pizzicare. */
  export function cycle() {
    change(cols === LEVELS.at(-1) ? -(LEVELS.length - 1) : 1, top + (height - top - bottom) / 2);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="scroller grid"
  bind:this={el}
  bind:clientWidth={width}
  bind:clientHeight={height}
  use:nonPassive
  {onscroll}
  ontouchstart={touchstart}
  ontouchend={touchend}
  ontouchcancel={touchend}
>
  <div class="content" style:margin-top="{top}px" style:margin-bottom="{bottom}px" style:height="{Math.max(0, rows * step - GAP)}px">
    {#each visible as a, i (a.id)}
      <div
        class="cell"
        style:width="{tile}px"
        style:height="{tile}px"
        style:transform="translate({((first + i) % cols) * step}px, {Math.floor((first + i) / cols) * step}px)"
      >
        <Thumb asset={a} px={tile} badges={cols < 8} onclick={(e) => open(e, first + i)} />
      </div>
    {/each}
  </div>
</div>

<style>
  .grid {
    touch-action: pan-y;
  }
  .content {
    position: relative;
    overflow: hidden;
  }
  /* i margini verticali non devono fondersi con quelli dello scorrimento */
  .grid::after {
    content: "";
    display: block;
    height: 1px;
    margin-top: -1px;
  }
  .cell {
    position: absolute;
    top: 0;
    left: 0;
  }
</style>
