<script lang="ts" module>
  import { SvelteSet } from "svelte/reactivity";

  /** miniature a cui è stato dato il via (vedi `pump`) */
  const granted = new SvelteSet<string>();
  /** miniature già arrivate in questa sessione: si rimostrano subito */
  const arrived = new Set<string>();
</script>

<script lang="ts">
  // Striscia di miniature sotto la foto aperta: quella corrente sta sempre al centro.
  import { onDestroy, untrack } from "svelte";
  import { F, thumbUrl, type Asset } from "../lib/api";
  import { dayLabel } from "../lib/format";
  import Icon from "./Icon.svelte";
  import { tr } from "../lib/i18n";

  let { list, index = $bindable() }: { list: Asset[]; index: number } = $props();

  const H = 48;
  const W = 32;
  const GAP = 2;
  const STEP = W + GAP;
  /** spazio in più ai lati della foto corrente */
  const AIR = 12;
  const MAX_LOADING = 4;

  let width = $state(0);
  /** posizione al centro, in numero di foto: con la virgola mentre si muove */
  let pos = $state(untrack(() => index));
  let target = untrack(() => index);
  let vel = 0;
  let raf = 0;
  let last = 0;
  /** è la striscia a decidere la foto corrente (trascinamento o rotellina) */
  let scrub = false;
  /** ultimo indice deciso qui, per riconoscere i cambi che arrivano da fuori */
  let own = untrack(() => index);

  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const clamp = (v: number) => Math.min(Math.max(v, 0), Math.max(0, list.length - 1));

  $effect.pre(() => {
    const i = index;
    untrack(() => {
      if (i === own) return;
      own = i;
      scrub = false;
      drag = null;
      moveTo(i);
    });
  });

  function moveTo(t: number) {
    target = t;
    if (reduced.matches) {
      pos = t;
      vel = 0;
      return;
    }
    // un salto lontano scorre solo l'ultimo tratto, senza attraversare migliaia di foto
    if (Math.abs(t - pos) > 40) pos = t - Math.sign(t - pos) * 40;
    start();
  }

  function start() {
    if (raf) return;
    last = performance.now();
    raf = requestAnimationFrame(tick);
  }
  function stop() {
    cancelAnimationFrame(raf);
    raf = 0;
  }

  /** Molla senza rimbalzo: riparte da posizione e velocità attuali, quindi si può interrompere. */
  function tick(now: number) {
    const dt = Math.min(0.05, Math.max(0, now - last) / 1000);
    last = now;
    const x = pos - target;
    const c = vel + 18 * x;
    const e = Math.exp(-18 * dt);
    vel = (vel - 18 * c * dt) * e;
    pos = target + (x + c * dt) * e;
    raf = requestAnimationFrame(tick);
    if (Math.abs(pos - target) < 0.002 && Math.abs(vel) < 0.02) {
      stop();
      pos = target;
      vel = 0;
    }
    if (scrub) follow();
  }

  /** La foto corrente segue la striscia. */
  function follow() {
    const i = clamp(Math.round(pos));
    if (i !== index) {
      own = i;
      index = i;
    }
  }

  // --- trascinamento e rotellina

  let drag = $state.raw<{ x: number; pos: number; moved: boolean } | null>(null);
  let lastX = 0;
  let lastT = 0;

  function onPointerDown(e: PointerEvent) {
    if (e.button !== 0) return;
    // chiude (e salva) l'eventuale campo di testo aperto nel pannello Info
    (document.activeElement as HTMLElement | null)?.blur();
    stop();
    vel = 0;
    drag = { x: e.clientX, pos, moved: false };
    lastX = e.clientX;
    lastT = e.timeStamp;
  }
  function onPointerMove(e: PointerEvent) {
    if (!drag) return;
    if (!drag.moved) {
      if (Math.abs(e.clientX - drag.x) < 4) return;
      drag.moved = true;
      scrub = true;
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    }
    const dt = (e.timeStamp - lastT) / 1000;
    if (dt > 0) vel = 0.6 * (-(e.clientX - lastX) / STEP / dt) + 0.4 * vel;
    lastX = e.clientX;
    lastT = e.timeStamp;
    pos = clamp(drag.pos - (e.clientX - drag.x) / STEP);
    follow();
  }
  function onPointerUp(e: PointerEvent) {
    if (!drag) return;
    const moved = drag.moved;
    drag = null;
    // fermo prima di lasciare: nessuno slancio
    if (!moved || e.timeStamp - lastT > 80) vel = 0;
    moveTo(clamp(Math.round(pos + vel * 0.2)));
    if (reduced.matches) follow();
  }

  let wheelTimer = 0;
  function onWheel(e: WheelEvent) {
    e.preventDefault();
    const d = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
    if (!d || drag) return;
    scrub = true;
    moveTo(clamp(target + (d * (e.deltaMode === 1 ? 33 : 1)) / STEP));
    if (reduced.matches) follow();
    clearTimeout(wheelTimer);
    wheelTimer = window.setTimeout(() => moveTo(clamp(Math.round(target))), 140);
  }

  function pick(i: number) {
    scrub = false;
    own = i;
    index = i;
    moveTo(i);
  }

  // --- miniature visibili

  const half = $derived(Math.ceil(width / 2 / STEP) + 1);
  const from = $derived(Math.max(0, Math.floor(pos) - half));
  const to = $derived(Math.min(list.length, Math.floor(pos) + half + 2));
  const items = $derived.by(() => {
    const out: { a: Asset; i: number; url: string }[] = [];
    for (let i = from; i < to; i++) out.push({ a: list[i], i, url: thumbUrl(list[i], 256) });
    return out;
  });

  /** quanto spazio in più occupa la foto quando è al centro */
  function extra(i: number) {
    const a = list[i];
    if (!a) return 0;
    const full = a.w && a.h ? Math.min(150, Math.max(W, (H * a.w) / a.h)) : W;
    return full - W + AIR;
  }
  /** Le due foto a cavallo del centro si allargano e si stringono in proporzione. */
  const geo = $derived.by(() => {
    const a = Math.floor(pos);
    const t = pos - a;
    const ea = extra(a) * (1 - t);
    const eb = extra(a + 1) * t;
    const ca = a * STEP + (STEP + ea) / 2;
    const cb = (a + 1) * STEP + ea + (STEP + eb) / 2;
    return { a, t, ea, eb, shift: width / 2 - (ca + (cb - ca) * t) };
  });
  const left = (i: number) =>
    geo.shift + i * STEP + (i > geo.a ? geo.ea : 0) + (i > geo.a + 1 ? geo.eb : 0) + GAP / 2 + weight(i) * (AIR / 2);
  const weight = (i: number) => (i === geo.a ? 1 - geo.t : i === geo.a + 1 ? geo.t : 0);
  const wide = (i: number) =>
    W + (i === geo.a ? geo.ea : i === geo.a + 1 ? geo.eb : 0) - weight(i) * AIR;

  // Scorrendo in fretta passano decine di miniature al secondo: se ne chiedono poche alla
  // volta, dalla più vicina a dove si sta andando, e quelle già uscite dallo schermo non partono affatto.
  const loading = new Set<string>();
  const failed = new SvelteSet<string>();
  let dead = false;

  function pump() {
    if (dead) return;
    const visible = new Set(items.map((x) => x.url));
    for (const u of loading) if (!visible.has(u)) loading.delete(u);
    const waiting = items.filter((x) => !granted.has(x.url)).sort((x, y) => Math.abs(x.i - target) - Math.abs(y.i - target));
    for (const { url } of waiting.slice(0, Math.max(0, MAX_LOADING - loading.size))) {
      loading.add(url);
      granted.add(url);
    }
  }
  $effect(() => {
    items;
    untrack(pump);
  });

  function track(_img: HTMLImageElement, url: string) {
    return {
      destroy() {
        // uscita prima di arrivare: dovrà rimettersi in coda
        if (!arrived.has(url) && !failed.has(url)) granted.delete(url);
        loading.delete(url);
      },
    };
  }
  function done(url: string, ok: boolean) {
    if (ok) arrived.add(url);
    else failed.add(url);
    loading.delete(url);
    pump();
  }

  onDestroy(() => {
    dead = true;
    stop();
    clearTimeout(wheelTimer);
    // un errore può essere passeggero: alla prossima apertura si riprova
    for (const u of failed) granted.delete(u);
  });
</script>

<div
  class="strip"
  class:dragging={drag?.moved}
  bind:clientWidth={width}
  onwheel={onWheel}
  onmousedown={(e) => e.preventDefault()}
  onpointerdown={onPointerDown}
  onpointermove={onPointerMove}
  onpointerup={onPointerUp}
  onpointercancel={onPointerUp}
  onpointerleave={onPointerUp}
  role="presentation"
>
  {#each items as { a, i, url } (a.id)}
    <!-- fuori dal giro di Tab: con la tastiera si scorre con le frecce -->
    <button
      tabindex="-1"
      data-i={i}
      aria-label={a.f & F.NODATE ? tr("Senza data") : dayLabel(a.t)}
      aria-current={i === index}
      style:transform="translateX({left(i)}px)"
      style:width="{wide(i)}px"
      onclick={() => pick(i)}
    >
      {#if failed.has(url)}
        <Icon name={a.f & F.CLOUD ? "cloud" : a.k === 1 ? "video" : "library"} size={14} />
      {:else if granted.has(url)}
        <img
          src={url}
          alt=""
          draggable="false"
          decoding="async"
          use:track={url}
          onload={() => done(url, true)}
          onerror={() => done(url, false)}
        />
      {/if}
    </button>
  {/each}
</div>

<style>
  .strip {
    position: relative;
    flex: none;
    height: 64px;
    overflow: hidden;
    contain: strict;
    border-top: 1px solid var(--line);
    touch-action: none;
  }
  .strip.dragging { cursor: grabbing; }
  button {
    position: absolute;
    top: 7px;
    left: 0;
    height: 48px;
    display: grid;
    place-items: center;
    overflow: hidden;
    border-radius: 3px;
    background: var(--tile);
    color: var(--text-3);
    will-change: transform;
  }
  button:hover { filter: brightness(0.9); }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
