<script lang="ts">
  import { F, thumbUrl, type Asset } from "../lib/api";
  import { dayLabel, dayShortLabel, duration } from "../lib/format";
  import Icon from "./Icon.svelte";

  let {
    asset,
    px,
    badges = true,
    fit = false,
    suggest = false,
    selecting = false,
    selected = false,
    onclick,
  }: {
    asset: Asset;
    px: number;
    badges?: boolean;
    fit?: boolean;
    /** foto senza data: mostra la data del file come suggerimento */
    suggest?: boolean;
    /** selezione in corso: mostra i cerchietti */
    selecting?: boolean;
    selected?: boolean;
    onclick?: (e: MouseEvent) => void;
  } = $props();

  const src = $derived(thumbUrl(asset, px * devicePixelRatio));
  // Le griglie sono virtualizzate: una cella che esce dallo schermo viene distrutta e,
  // tornando indietro, ricreata. Senza ricordare quali miniature erano già arrivate,
  // ripartirebbe ogni volta da trasparente con la dissolvenza: le foto "sparirebbero".
  const seen = $derived(loadedUrls.has(src));
  let failed = $state(false);
  let loaded = $state(false);
  // reset quando il componente viene riutilizzato per un altro elemento
  $effect(() => {
    src;
    failed = false;
    loaded = untrack(() => seen);
  });

  function onload() {
    loaded = true;
    remember(src);
  }
</script>

<script lang="ts" module>
  import { untrack } from "svelte";
  import { tr } from "../lib/i18n";

  /** URL delle miniature già caricate in questa sessione (le più recenti in fondo). */
  const loadedUrls = new Set<string>();
  const MAX_REMEMBERED = 20000;

  function remember(url: string) {
    loadedUrls.delete(url);
    loadedUrls.add(url);
    if (loadedUrls.size > MAX_REMEMBERED) {
      loadedUrls.delete(loadedUrls.values().next().value!);
    }
  }
</script>

<button
  class="thumb"
  class:fit
  class:selected
  {onclick}
  data-id={asset.id}
  aria-label={suggest ? tr("Data suggerita: {0}", dayLabel(asset.t)) : asset.k === 1 ? tr("Video del {0}", dayLabel(asset.t)) : tr("Foto del {0}", dayLabel(asset.t))}
  aria-pressed={selecting ? selected : undefined}
>
  {#if !failed}
    <img
      {src}
      alt=""
      draggable="false"
      decoding={seen ? "sync" : "async"}
      class:loaded={loaded || seen}
      class:instant={seen}
      {onload}
      onerror={() => (failed = true)}
    />
  {:else}
    <span class="missing" title={asset.f & F.CLOUD ? tr("Solo su iCloud: non ancora scaricato") : tr("Anteprima non disponibile")}>
      <Icon name={asset.f & F.CLOUD ? "cloud" : "library"} size={Math.min(28, px / 3)} />
    </span>
  {/if}
  {#if badges}
    {#if asset.k === 1}
      <span class="badge dur">{duration(asset.d)}</span>
    {/if}
    {#if asset.f & F.FAV}
      <span class="badge fav"><Icon name="heart" size={13} fill /></span>
    {/if}
    {#if asset.f & F.PORTRAIT}
      <span class="badge portrait"><Icon name="portrait" size={12} /></span>
    {/if}
    {#if asset.f & F.LONG_EXPOSURE}
      <span class="badge long-exp"><Icon name="long-exposure" size={12} /></span>
    {/if}
    {#if asset.f & F.TIMELAPSE}
      <span class="badge timelapse"><Icon name="timelapse" size={12} /></span>
    {/if}
    {#if asset.f & F.SLOW_MOTION}
      <span class="badge slow-mo"><Icon name="slow-motion" size={12} /></span>
    {/if}
    {#if asset.f & F.CINEMATIC}
      <span class="badge cinematic"><Icon name="cinematic" size={12} /></span>
    {/if}
    {#if asset.f & F.BURST}
      <span class="badge burst"><Icon name="burst" size={12} /></span>
    {/if}
    {#if asset.f & F.SCREEN_RECORDING}
      <span class="badge screen-rec"><Icon name="screen-recording" size={12} /></span>
    {/if}
    {#if asset.f & F.RAW}
      <span class="badge raw"><Icon name="raw" size={12} /></span>
    {/if}
    {#if asset.f & F.DUAL_CAMERA}
      <span class="badge dual-cam"><Icon name="dual-camera" size={12} /></span>
    {/if}
  {/if}
  {#if suggest && px >= 110}
    <span class="suggest" title={tr("Data suggerita: {0}", dayLabel(asset.t))}><Icon name="calendar" size={12} /> {dayShortLabel(asset.t)}</span>
  {/if}
  {#if selecting}
    <span class="tick" class:small={px < 100}>{#if selected}<Icon name="check" size={px < 100 ? 11 : 14} />{/if}</span>
  {/if}
</button>

<style>
  .thumb {
    position: relative;
    display: block;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: var(--tile);
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    opacity: 0;
    transition: opacity 0.18s ease;
  }
  img.loaded {
    opacity: 1;
  }
  /* già vista: niente dissolvenza, deve comparire subito */
  img.instant {
    transition: none;
  }
  .thumb:active img {
    filter: brightness(0.85);
  }
  .thumb:focus-visible {
    outline: 3px solid var(--accent);
    outline-offset: -3px;
  }
  .selected::after {
    content: "";
    position: absolute;
    inset: 0;
    border: 3px solid var(--accent);
    background: rgba(91, 86, 214, 0.2);
    pointer-events: none;
  }
  .tick {
    position: absolute;
    top: 6px;
    right: 6px;
    z-index: 1;
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    border: 1.5px solid #fff;
    background: rgba(0, 0, 0, 0.25);
    box-shadow: 0 0 3px rgba(0, 0, 0, 0.4);
    color: #fff;
    pointer-events: none;
  }
  .tick.small {
    top: 3px;
    right: 3px;
    width: 16px;
    height: 16px;
  }
  .selected .tick {
    background: var(--accent);
  }
  .missing {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--text-3);
  }
  .badge {
    position: absolute;
    bottom: 4px;
    color: #fff;
    font-size: 11.5px;
    font-weight: 600;
    text-shadow: 0 0 4px rgba(0, 0, 0, 0.6);
    filter: drop-shadow(0 0 2px rgba(0, 0, 0, 0.5));
    pointer-events: none;
  }
  .suggest {
    position: absolute;
    /* sopra i simboli in basso, lontano dal cerchietto e dall'etichetta in alto */
    bottom: 24px;
    left: 5px;
    display: flex;
    align-items: center;
    gap: 4px;
    max-width: calc(100% - 10px);
    padding: 2px 7px;
    border-radius: 9px;
    background: rgba(0, 0, 0, 0.55);
    color: #fff;
    font-size: 11.5px;
    white-space: nowrap;
    overflow: hidden;
  }
  .dur {
    right: 6px;
  }
  .fav {
    left: 5px;
    line-height: 0;
  }
  .portrait { left: 38px; line-height: 0; }
  .long-exp { left: 52px; line-height: 0; }
  .timelapse { left: 66px; line-height: 0; }
  .slow-mo { left: 80px; line-height: 0; }
  .cinematic { left: 94px; line-height: 0; }
  .burst { left: 108px; line-height: 0; }
  .screen-rec { left: 122px; line-height: 0; }
  .raw { left: 136px; line-height: 0; }
  .dual-cam { left: 150px; line-height: 0; }
  /* proporzioni originali: foto intera dentro la cella, senza ritaglio */
  .thumb.fit { background: transparent; }
  .thumb.fit img { object-fit: contain; }
</style>
