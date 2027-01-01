<script lang="ts">
  // Foto a schermo intero: si scorre di lato, si ingrandisce col pizzico o con due tocchi,
  // si chiude trascinando giù, un tocco nasconde i comandi.
  import { onDestroy, untrack } from "svelte";
  import { F, type Asset } from "../lib/api";
  import { dayLabel, timeLabel } from "../lib/format";
  import Filmstrip from "../components/Filmstrip.svelte";
  import Icon from "../components/Icon.svelte";
  import Info from "./Info.svelte";
  import { nav } from "./nav.svelte";
  import Save from "./Save.svelte";
  import Slide from "./Slide.svelte";
  import { tr } from "../lib/i18n";

  let { list, start }: { list: Asset[]; start: number } = $props();

  const GAP = 20;
  const MAX = 6;
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;

  let index = $state(untrack(() => start));
  const a = $derived(list[index]);
  const slides = $derived([index - 1, index, index + 1].filter((i) => list[i]).map((i) => ({ i, a: list[i] })));

  let W = $state(innerWidth);
  let H = $state(innerHeight);
  let chrome = $state(true);
  let playing = $state(false);
  let sheet = $state<"info" | "save" | null>(null);

  /** spostamento di lato della striscia e in basso della foto che si sta chiudendo */
  let dx = $state(0);
  let dy = $state(0);
  /** ingrandimento della foto corrente e spostamento dal centro */
  let s = $state(1);
  let tx = $state(0);
  let ty = $state(0);
  let anim = $state(false);

  let stage: HTMLDivElement;
  let animTimer = 0;
  function animate() {
    anim = !still;
    clearTimeout(animTimer);
    animTimer = window.setTimeout(() => (anim = false), 360);
  }

  // anche il carosello cambia foto: ogni foto nuova parte intera
  $effect.pre(() => {
    index;
    untrack(() => {
      s = 1;
      tx = ty = dy = 0;
      playing = false;
    });
  });
  onDestroy(() => {
    clearTimeout(animTimer);
    clearTimeout(tapTimer);
    nav.viewed = { list, index };
  });

  function go(dir: number) {
    animate();
    dx = 0;
    if (list[index + dir]) index += dir;
  }

  /** quanto si può spostare la foto ingrandita prima di vederne il bordo */
  function limits(scale: number) {
    const r = a.w && a.h ? Math.min(W / a.w, H / a.h) : 0;
    const [w, h] = r ? [a.w * r, a.h * r] : [W, H];
    return [Math.max(0, (w * scale - W) / 2), Math.max(0, (h * scale - H) / 2)];
  }
  const within = (v: number, m: number) => Math.max(-m, Math.min(m, v));

  /** porta a `scale` tenendo fermo il punto (x, y), misurato dal centro */
  function zoomTo(scale: number, x: number, y: number) {
    animate();
    const [mx, my] = limits(scale);
    tx = within(x - ((x - tx) * scale) / s, mx);
    ty = within(y - ((y - ty) * scale) / s, my);
    s = scale;
  }

  // ------------------------------------------------------------- gesti

  const pts = new Map<number, { x: number; y: number }>();
  let mode = $state<null | "wait" | "swipe" | "close" | "up" | "pan" | "pinch" | "done">(null);
  let from = { x: 0, y: 0, dx: 0, dy: 0, tx: 0, ty: 0, s: 1, d: 1, t: 0 };
  let speed = { x: 0, y: 0, t: 0 };
  let lastTap = { t: 0, x: 0, y: 0 };
  let tapTimer = 0;

  const middle = () => {
    const p = [...pts.values()];
    return { x: p.reduce((n, q) => n + q.x, 0) / p.length, y: p.reduce((n, q) => n + q.y, 0) / p.length };
  };
  const spread = () => {
    const [p, q] = [...pts.values()];
    return Math.max(1, Math.hypot(p.x - q.x, p.y - q.y));
  };
  function mark(t: number) {
    from = { ...middle(), dx, dy, tx, ty, s, d: pts.size > 1 ? spread() : 1, t };
  }

  /** Un tocco durante un'animazione la ferma dov'è, senza salti. */
  function freeze() {
    if (!anim) return;
    const slide = stage.querySelector<HTMLElement>("[data-current]");
    const inner = slide?.firstElementChild;
    if (slide && inner) {
      const m = new DOMMatrix(getComputedStyle(slide).transform);
      const z = new DOMMatrix(getComputedStyle(inner).transform);
      dx = m.m41;
      s = Math.max(0.2, z.a);
      tx = z.m41;
      ty = z.m42;
      dy = 0;
    }
    clearTimeout(animTimer);
    anim = false;
  }

  function down(e: PointerEvent) {
    if (e.button !== 0 || pts.size > 1) return;
    const v = (e.target as Element).closest("video");
    // la parte bassa del video ha i comandi di Safari: lì si trascina la posizione, non la foto
    if (v && e.clientY > v.getBoundingClientRect().bottom - 96) return;
    if (!pts.size) freeze();
    pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
    speed = { x: 0, y: 0, t: e.timeStamp };
    if (pts.size === 2 && a.k === 0) {
      mode = "pinch";
      dx = dy = 0;
      for (const id of pts.keys()) stage.setPointerCapture(id);
    } else if (pts.size === 1) mode = "wait";
    mark(e.timeStamp);
  }

  function move(e: PointerEvent) {
    const p = pts.get(e.pointerId);
    if (!p || !mode) return;
    const dt = Math.max(1, e.timeStamp - speed.t);
    speed = { x: 0.7 * ((e.clientX - p.x) / dt) + 0.3 * speed.x, y: 0.7 * ((e.clientY - p.y) / dt) + 0.3 * speed.y, t: e.timeStamp };
    p.x = e.clientX;
    p.y = e.clientY;
    const m = middle();
    const mx = m.x - from.x;
    const my = m.y - from.y;

    if (mode === "wait") {
      if (Math.hypot(mx, my) < 8) return;
      if (s > 1) mode = "pan";
      else if (Math.abs(mx) > Math.abs(my)) mode = "swipe";
      else mode = my > 0 ? "close" : "up";
      stage.setPointerCapture(e.pointerId);
    }
    if (mode === "pinch") {
      const raw = (from.s * spread()) / from.d;
      // oltre i limiti il gesto oppone resistenza
      s = raw < 1 ? 1 - (1 - raw) * 0.5 : raw > MAX ? MAX + (raw - MAX) * 0.2 : raw;
      const [ox, oy] = [from.x - W / 2, from.y - H / 2];
      tx = ox + mx - ((ox - from.tx) * s) / from.s;
      ty = oy + my - ((oy - from.ty) * s) / from.s;
    } else if (mode === "pan") {
      const [lx, ly] = limits(s);
      const soft = (v: number, l: number) => (Math.abs(v) > l ? within(v, l) + (v - within(v, l)) * 0.35 : v);
      tx = soft(from.tx + mx, lx);
      ty = soft(from.ty + my, ly);
    } else if (mode === "swipe") {
      const v = from.dx + mx;
      dx = (v > 0 && !index) || (v < 0 && index === list.length - 1) ? v * 0.35 : v;
    } else if (mode === "close") {
      dy = Math.max(0, my);
      dx = mx * 0.6;
    }
  }

  function up(e: PointerEvent) {
    if (!pts.delete(e.pointerId)) return;
    const cancelled = e.type === "pointercancel";
    if (mode === "pinch") {
      if (pts.size) {
        // resta un dito: si continua spostando la foto, da dove si trova
        mode = s > 1 ? "pan" : "done";
        mark(e.timeStamp);
        // la velocità misurata su due dita non vale per lo slancio
        speed = { x: 0, y: 0, t: e.timeStamp };
        if (mode === "pan") return;
      }
      const to = s < 1.08 ? 1 : Math.min(MAX, s);
      zoomTo(to, 0, 0);
      return;
    }
    if (pts.size) return;
    const was = mode;
    mode = null;
    const idle = e.timeStamp - speed.t > 90;
    const [vx, vy] = idle || cancelled ? [0, 0] : [speed.x, speed.y];
    if (was === "swipe") {
      if (cancelled) go(0);
      else if (dx < 0 ? dx < -W * 0.35 || vx < -0.35 : false) go(vx > 0.2 ? 0 : 1);
      else if (dx > 0 ? dx > W * 0.35 || vx > 0.35 : false) go(vx < -0.2 ? 0 : -1);
      else go(0);
    } else if (was === "close") {
      if (!cancelled && (dy > 130 || (dy > 30 && vy > 0.5))) nav.back();
      else {
        animate();
        dx = dy = 0;
      }
    } else if (was === "up") {
      if (!cancelled && from.y - e.clientY > 40) sheet = "info";
    } else if (was === "pan") {
      animate();
      const [lx, ly] = limits(s);
      tx = within(tx + vx * 160, lx);
      ty = within(ty + vy * 160, ly);
    } else if (was === "wait") {
      // un tocco che ha fermato un'animazione la fa finire
      if (dx) go(0);
      if (!cancelled && e.timeStamp - from.t < 350) tap(e);
    }
  }

  function tap(e: PointerEvent) {
    if ((e.target as Element).closest("button, a, video")) return;
    const near = Math.hypot(e.clientX - lastTap.x, e.clientY - lastTap.y) < 40;
    clearTimeout(tapTimer);
    if (near && e.timeStamp - lastTap.t < 300 && a.k === 0) {
      lastTap.t = 0;
      if (s > 1.05) zoomTo(1, 0, 0);
      else zoomTo(2.5, e.clientX - W / 2, e.clientY - H / 2);
      return;
    }
    lastTap = { t: e.timeStamp, x: e.clientX, y: e.clientY };
    tapTimer = window.setTimeout(() => (chrome = !chrome), a.k ? 0 : 280);
  }

  function key(e: KeyboardEvent) {
    if (e.key === "Escape") {
      if (sheet) sheet = null;
      else nav.back();
    } else if (sheet) return;
    else if (e.key === "ArrowLeft") go(-1);
    else if (e.key === "ArrowRight") go(1);
  }

  const fading = $derived(1 - Math.min(1, dy / 320));
</script>

<svelte:window onkeydown={key} />

<div class="viewer">
  <div class="bg" class:dark={!chrome} class:anim style:opacity={fading}></div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="stage"
    bind:this={stage}
    bind:clientWidth={W}
    bind:clientHeight={H}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={up}
  >
    {#each slides as { i, a: item } (item.id)}
      {@const current = i === index}
      <div
        class="slide"
        class:anim
        data-current={current ? "" : undefined}
        inert={!current}
        style:transform="translateX({(i - index) * (W + GAP) + dx}px)"
        style:visibility={!current && mode === "close" ? "hidden" : undefined}
      >
        <div
          class="inner"
          class:anim
          style:transform={current ? `translate(${tx}px, ${ty + dy}px) scale(${s * (1 - Math.min(0.3, dy / 1200))})` : undefined}
        >
          {#if current}
            <Slide a={item} active bind:playing />
          {:else}
            <Slide a={item} active={false} />
          {/if}
        </div>
      </div>
    {/each}
  </div>

  {#if chrome}
    <header style:opacity={fading}>
      <button class="round" aria-label={tr("Chiudi")} onclick={nav.back}><Icon name="back" size={24} /></button>
      <div class="when">
        {#if a.f & F.NODATE}<strong>{tr("Senza data")}</strong><span>{tr("Data suggerita: {0}", `${dayLabel(a.t)}, ${timeLabel(a.t)}`)}</span>{:else}<strong>{dayLabel(a.t)}</strong><span>{timeLabel(a.t)}</span>{/if}
      </div>
      <span class="fav">{#if a.f & F.FAV}<Icon name="heart" size={20} fill />{/if}</span>
    </header>
    <footer style:opacity={fading}>
      {#if list.length > 1}<Filmstrip {list} bind:index />{/if}
      <div class="tools">
        <button onclick={() => (sheet = "save")}><Icon name="import" size={22} />{tr("Salva sul telefono")}</button>
        <button onclick={() => (sheet = "info")}><Icon name="info" size={22} />{tr("Info")}</button>
      </div>
    </footer>
  {/if}

  {#if sheet === "info"}
    <Info asset={a} onclose={() => (sheet = null)} />
  {:else if sheet === "save"}
    <Save asset={a} onclose={() => (sheet = null)} />
  {/if}
</div>

<style>
  .viewer,
  .bg,
  .stage,
  .slide,
  .inner {
    position: absolute;
    inset: 0;
  }
  .viewer {
    overflow: hidden;
    animation: open 0.2s ease-out;
  }
  @keyframes open {
    from {
      opacity: 0;
      transform: scale(0.96);
    }
  }
  .bg {
    background: var(--bg);
    transition: background 0.2s;
  }
  .bg.dark {
    background: #000;
  }
  .stage {
    overflow: hidden;
    touch-action: none;
  }
  .anim {
    transition: transform 0.34s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .slide {
    will-change: transform;
  }
  header,
  footer {
    position: absolute;
    left: 0;
    right: 0;
    background: var(--toolbar);
    -webkit-backdrop-filter: blur(24px) saturate(1.8);
    backdrop-filter: blur(24px) saturate(1.8);
  }
  header {
    top: 0;
    display: flex;
    align-items: center;
    padding: calc(var(--safe-t) + 4px) 8px 4px;
  }
  header .round {
    background: none;
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
    color: var(--accent);
  }
  .when {
    flex: 1;
    text-align: center;
    line-height: 1.25;
  }
  .when strong {
    display: block;
    font-size: 16px;
    font-weight: 600;
  }
  .when span {
    font-size: 12px;
    color: var(--text-2);
  }
  .fav {
    width: 44px;
    display: grid;
    place-items: center;
    color: var(--heart);
  }
  footer {
    bottom: 0;
    padding-bottom: var(--safe-b);
  }
  .tools {
    display: flex;
    justify-content: space-between;
    padding: 0 10px;
  }
  .tools button {
    display: flex;
    align-items: center;
    gap: 7px;
    min-height: 50px;
    padding: 0 10px;
    color: var(--accent);
  }
</style>
