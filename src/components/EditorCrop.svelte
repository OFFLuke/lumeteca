<script lang="ts">
  // Riquadro di ritaglio sopra l'immagine intera: maniglie, spostamento, griglia dei terzi.
  import { moveRect, resizeRect, type Handle, type Rect } from "../lib/edits";
  import { tr } from "../lib/i18n";

  let {
    rect,
    k,
    width,
    height,
    grid,
    onchange,
    oncommit,
  }: {
    rect: Rect;
    /** proporzioni bloccate in coordinate 0..1, null = libero */
    k: number | null;
    /** dimensioni sullo schermo dell'immagine intera */
    width: number;
    height: number;
    /** griglia fitta, mentre si raddrizza */
    grid: boolean;
    onchange: (r: Rect) => void;
    oncommit: () => void;
  } = $props();

  const HANDLES: Handle[] = ["n", "s", "e", "w", "nw", "ne", "sw", "se"];
  let drag = $state.raw<{ x: number; y: number; rect: Rect; handle: Handle | null } | null>(null);

  function down(e: PointerEvent, handle: Handle | null) {
    if (e.button !== 0) return;
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    drag = { x: e.clientX, y: e.clientY, rect, handle };
  }
  function move(e: PointerEvent) {
    if (!drag) return;
    const dx = (e.clientX - drag.x) / width;
    const dy = (e.clientY - drag.y) / height;
    onchange(drag.handle ? resizeRect(drag.rect, drag.handle, dx, dy, k) : moveRect(drag.rect, dx, dy));
  }
  function up() {
    if (!drag) return;
    drag = null;
    oncommit();
  }
</script>

<div
  class="box"
  style:left="{rect.x * 100}%"
  style:top="{rect.y * 100}%"
  style:width="{rect.w * 100}%"
  style:height="{rect.h * 100}%"
>
  <button
    class="area"
    data-crop
    aria-label={tr("Riquadro di ritaglio: frecce per spostare, Maiusc e frecce per ridimensionare")}
    onpointerdown={(e) => down(e, null)}
    onpointermove={move}
    onpointerup={up}
    onlostpointercapture={up}
  ></button>
  <div class="grid thirds"></div>
  {#if grid}<div class="grid fine"></div>{/if}
  {#each HANDLES as h (h)}
    <div
      class="handle {h}"
      role="presentation"
      onpointerdown={(e) => down(e, h)}
      onpointermove={move}
      onpointerup={up}
      onlostpointercapture={up}
    ></div>
  {/each}
</div>

<style>
  .box {
    position: absolute;
    /* oscura ciò che resta fuori: lo stage taglia l'eccedenza */
    box-shadow: 0 0 0 9999px rgba(20, 20, 20, 0.62);
    outline: 1px solid rgba(255, 255, 255, 0.9);
    touch-action: none;
  }
  .area {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    cursor: move;
  }
  .area:focus-visible { outline: 2px solid var(--accent); }
  .grid {
    position: absolute;
    inset: 0;
    pointer-events: none;
    --c: rgba(255, 255, 255, 0.45);
  }
  .thirds {
    background:
      linear-gradient(to right, transparent calc(100% - 1px), var(--c) 0) 0 0 / 33.333% 100%,
      linear-gradient(to bottom, transparent calc(100% - 1px), var(--c) 0) 0 0 / 100% 33.333%;
  }
  .fine {
    --c: rgba(255, 255, 255, 0.22);
    background:
      linear-gradient(to right, transparent calc(100% - 1px), var(--c) 0) 0 0 / 11.111% 100%,
      linear-gradient(to bottom, transparent calc(100% - 1px), var(--c) 0) 0 0 / 100% 11.111%;
  }
  .handle {
    position: absolute;
    touch-action: none;
  }
  .n, .s { left: 14px; right: 14px; height: 16px; cursor: ns-resize; }
  .e, .w { top: 14px; bottom: 14px; width: 16px; cursor: ew-resize; }
  .n { top: -8px; }
  .s { bottom: -8px; }
  .e { right: -8px; }
  .w { left: -8px; }
  .nw, .ne, .sw, .se { width: 28px; height: 28px; }
  .nw { left: -8px; top: -8px; cursor: nwse-resize; }
  .se { right: -8px; bottom: -8px; cursor: nwse-resize; }
  .ne { right: -8px; top: -8px; cursor: nesw-resize; }
  .sw { left: -8px; bottom: -8px; cursor: nesw-resize; }
  .nw::after, .ne::after, .sw::after, .se::after {
    content: "";
    position: absolute;
    inset: 5px;
    border: 0 solid #fff;
  }
  .nw::after { border-width: 3px 0 0 3px; }
  .ne::after { border-width: 3px 3px 0 0; }
  .sw::after { border-width: 0 0 3px 3px; }
  .se::after { border-width: 0 3px 3px 0; }
</style>
