<script lang="ts" module>
  // scelte che restano per la presentazione successiva, finché l'app è aperta
  let lastSeconds = 4;
  let lastRepeat = true;
</script>

<script lang="ts">
  // Presentazione a schermo intero: dissolvenza, leggero movimento, video fino alla fine.
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount, untrack } from "svelte";
  import { fade } from "svelte/transition";
  import { F, originalUrl, previewUrl, type Asset } from "../lib/api";
  import { app } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import { tr } from "../lib/i18n";

  let { list, index }: { list: Asset[]; index: number } = $props();

  // istantanea: la presentazione non deve saltare se intanto la libreria cambia
  const items = untrack(() => [...list]);
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const SPEEDS = [2, 4, 7, 12];

  /** `key` cambia a ogni passaggio, anche sulla stessa foto; `move` = verso del movimento */
  type Slide = { key: number; i: number; asset: Asset; seconds: number; move: number };
  let slide = $state.raw<Slide | null>(null);
  let playing = $state(true);
  let seconds = $state(lastSeconds);
  let repeat = $state(lastRepeat);
  let hidden = $state(document.hidden);
  let controls = $state(true);
  let video = $state<HTMLVideoElement>();
  let root: HTMLDivElement;

  /** cambia a ogni richiesta: quelle superate si fermano */
  let turn = 0;
  let count = 0;
  /** foto richiesta, magari ancora in arrivo: più pressioni veloci si sommano */
  let want = untrack(() => index);
  /** la prossima foto, già caricata: `el` la tiene in memoria finché non serve */
  let next: { i: number; el: HTMLImageElement; ok: Promise<boolean> } | null = null;

  const usable = (i: number) => !(items[i].f & F.CLOUD);

  function preload(i: number) {
    const el = new Image();
    el.src = previewUrl(items[i]);
    return { i, el, ok: el.decode().then(() => true, () => false) };
  }
  function load(i: number): Promise<boolean> {
    if (items[i].k === 1) return Promise.resolve(true);
    return (next?.i === i ? next : preload(i)).ok;
  }

  /** Posizione dopo `i`, o `null` a fine giro senza ripetizione. */
  function after(i: number, dir: 1 | -1): number | null {
    const n = i + dir;
    if (n >= 0 && n < items.length) return n;
    return repeat ? (n + items.length) % items.length : null;
  }

  /** Mostra la prima foto utilizzabile da `start` in quella direzione. */
  async function show(start: number | null, dir: 1 | -1) {
    const me = ++turn;
    let i = start;
    for (let tried = 0; i !== null && tried < items.length; tried++) {
      want = i;
      if (usable(i)) {
        const ok = await load(i);
        if (me !== turn) return;
        if (ok) {
          slide = { key: ++count, i, asset: items[i], seconds, move: count % 2 ? 1 : -1 };
          prefetch(i);
          return;
        }
      }
      i = after(i, dir);
    }
    // fine del giro andando avanti, oppure nulla che si possa mostrare
    if (!slide) {
      app.toast = { text: tr("Nessun elemento da mostrare nella presentazione") };
      close();
    } else if (dir === 1) close();
  }

  function prefetch(i: number) {
    let n = after(i, 1);
    for (let tried = 0; n !== null && !usable(n) && tried < items.length; tried++) n = after(n, 1);
    next = n === null || n === i || items[n].k === 1 ? null : preload(n);
  }

  function step(dir: 1 | -1) {
    if (slide) show(after(want, dir), dir);
  }

  const running = $derived(playing && !hidden);

  $effect(() => {
    if (!slide || slide.asset.k === 1 || !running) return;
    const t = setTimeout(() => step(1), seconds * 1000);
    return () => clearTimeout(t);
  });
  $effect(() => {
    if (!video) return;
    const v = video;
    if (!running) v.pause();
    else
      v.play().catch((e) => {
        // senza un gesto recente la riproduzione con audio può essere rifiutata
        if (e.name !== "NotAllowedError") return;
        v.muted = true;
        v.play().catch(() => {});
      });
    return () => v.pause();
  });

  function close() {
    turn++;
    app.slideshow = null;
  }

  // --- comandi e cursore a scomparsa

  let hideTimer = 0;
  function wake() {
    controls = true;
    clearTimeout(hideTimer);
    hideTimer = window.setTimeout(() => {
      // chi li sta usando da tastiera o ci sta sopra col mouse non deve perderli
      if (root.querySelector(".bar:hover, .bar :focus-visible")) wake();
      else controls = false;
    }, 2500);
  }
  let mouse = "";
  function onMove(e: MouseEvent) {
    // il cambio di foto genera movimenti finti del mouse: contano solo quelli veri
    const at = `${e.screenX},${e.screenY}`;
    if (at !== mouse) wake();
    mouse = at;
  }

  function onKey(e: KeyboardEvent) {
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    if (e.key === "Tab" || e.key === "Enter") {
      wake();
      return;
    }
    // Spazio su un comando raggiunto col Tab aziona quel comando
    if (e.key === " " && (e.target as Element).matches("button:focus-visible")) {
      wake();
      return;
    }
    // i tasti non devono arrivare al visore o alla griglia che stanno sotto
    e.stopImmediatePropagation();
    if (e.key === "Escape") close();
    else if (e.key === "ArrowRight") step(1);
    else if (e.key === "ArrowLeft") step(-1);
    else if (e.key === " " && !e.repeat) {
      playing = !playing;
      wake();
    } else return;
    e.preventDefault();
  }

  onMount(() => {
    const before = document.activeElement as HTMLElement | null;
    root.focus();
    wake();
    show(index, 1);
    // il ritorno aspetta l'andata, così funziona anche se si chiude subito
    const win = (async () => getCurrentWindow())();
    const was = win.then(async (w) => {
      const full = await w.isFullscreen();
      if (!full) await w.setFullscreen(true);
      return full;
    });
    was.catch((e) => console.error(e));
    return () => {
      turn++;
      clearTimeout(hideTimer);
      was.then(async (full) => {
        if (!full) await (await win).setFullscreen(false);
      }).catch(() => {});
      before?.focus();
    };
  });
</script>

<svelte:window onkeydowncapture={onKey} />
<svelte:document onvisibilitychange={() => (hidden = document.hidden)} />

<div
  class="show"
  class:idle={!controls}
  bind:this={root}
  tabindex="-1"
  role="dialog"
  aria-modal="true"
  aria-label={tr("Presentazione")}
  onmousemove={onMove}
>
  {#each slide ? [slide] : [] as s (s.key)}
    <div class="slide" transition:fade={{ duration: reduced ? 150 : 900 }}>
      {#if s.asset.k === 1}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video bind:this={video} src={originalUrl(s.asset.id)} onended={() => slide === s && step(1)} onerror={() => slide === s && step(1)}></video>
      {:else}
        <img
          src={previewUrl(s.asset)}
          alt=""
          draggable="false"
          class:move={!reduced}
          style:--from={s.move > 0 ? 1 : 1.06}
          style:--to={s.move > 0 ? 1.06 : 1}
          style:animation-duration="{s.seconds + 1.8}s"
          style:animation-play-state={running ? "running" : "paused"}
        />
      {/if}
    </div>
  {/each}

  <div class="bar" inert={!controls}>
    <button class="ctl" title={tr("Precedente (←)")} aria-label={tr("Precedente")} onclick={() => step(-1)}><Icon name="left" /></button>
    <button class="ctl" title={playing ? tr("Pausa (Spazio)") : tr("Riproduci (Spazio)")} aria-label={playing ? tr("Pausa") : tr("Riproduci")} onclick={() => (playing = !playing)}>
      <Icon name={playing ? "pause" : "play"} />
    </button>
    <button class="ctl" title={tr("Successiva (→)")} aria-label={tr("Successiva")} onclick={() => step(1)}><Icon name="right" /></button>
    <span class="sep"></span>
    <div class="speeds" role="group" aria-label={tr("Durata di ogni foto")}>
      {#each SPEEDS as v}
        <button class:on={seconds === v} aria-pressed={seconds === v} title={tr("{0} secondi per foto", v)} onclick={() => (seconds = lastSeconds = v)}>{v} s</button>
      {/each}
    </div>
    <button class="ctl" class:on={repeat} aria-pressed={repeat} title={tr("Ripeti|presentazione")} aria-label={tr("Ripeti|presentazione")} onclick={() => (repeat = lastRepeat = !repeat)}>
      <Icon name="refresh" />
    </button>
    <span class="sep"></span>
    <button class="ctl" title={tr("Chiudi (Esc)")} aria-label={tr("Chiudi")} onclick={close}><Icon name="close" /></button>
  </div>
</div>

<style>
  .show {
    position: fixed;
    inset: 0;
    z-index: 100;
    overflow: hidden;
    background: #000;
    outline: none;
  }
  .show.idle { cursor: none; }
  .slide { position: absolute; inset: 0; }
  .slide img, .slide video {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .move { animation: drift linear both; }
  @keyframes drift {
    from { transform: scale(var(--from)); }
    to { transform: scale(var(--to)); }
  }
  .bar {
    position: absolute;
    bottom: 28px;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 6px 8px;
    border-radius: 14px;
    background: rgba(30, 30, 32, 0.72);
    backdrop-filter: blur(24px) saturate(1.6);
    color: #fff;
    transition: opacity 0.2s;
  }
  .idle .bar { opacity: 0; }
  .ctl {
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    border-radius: 9px;
  }
  .bar button:hover { background: rgba(255, 255, 255, 0.14); }
  .ctl.on { color: var(--accent); }
  .sep { width: 1px; height: 20px; margin: 0 4px; background: rgba(255, 255, 255, 0.2); }
  .speeds { display: flex; }
  .speeds button {
    padding: 5px 9px;
    border-radius: 7px;
    font-size: 12.5px;
    color: rgba(255, 255, 255, 0.72);
  }
  .speeds button.on { background: rgba(255, 255, 255, 0.2); color: #fff; }
</style>
