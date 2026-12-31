<script lang="ts" module>
  import type { Asset } from "../lib/api";
  export interface Card {
    key: string;
    title: string;
    sub: string;
    cover: Asset;
  }
</script>

<script lang="ts">
  // Elenco di schede grandi (anni, mesi, ricordi), anche questo virtualizzato.
  import { onMount, tick } from "svelte";
  import Thumb from "../components/Thumb.svelte";

  let {
    cards,
    startAt = 0,
    top = 0,
    bottom = 0,
    onpick,
  }: { cards: Card[]; startAt?: number; top?: number; bottom?: number; onpick: (index: number) => void } = $props();

  const GAP = 14;
  let el: HTMLDivElement;
  let width = $state(0);
  let height = $state(0);
  let scroll = $state(0);
  // di traverso o su iPad stanno su più colonne
  const cols = $derived(Math.max(1, Math.round((width - 16) / 420)));
  const w = $derived((width - 32 - GAP * (cols - 1)) / cols);
  const h = $derived(Math.max(1, w * 0.62));
  const step = $derived(h + GAP);
  const first = $derived(Math.max(0, Math.floor((scroll - top) / step) - 1) * cols);
  const last = $derived((Math.ceil((scroll + height - top) / step) + 1) * cols);

  onMount(() => {
    width = el.clientWidth;
    height = el.clientHeight;
    tick().then(() => {
      el.scrollTop = startAt < 0 ? el.scrollHeight : Math.floor(startAt / cols) * step;
      scroll = el.scrollTop;
    });
  });
</script>

<div class="scroller" bind:this={el} bind:clientWidth={width} bind:clientHeight={height} onscroll={() => el && (scroll = el.scrollTop)}>
  <div class="content" style:padding-top="{top}px" style:height="{top + Math.ceil(cards.length / cols) * step + bottom}px">
    {#each cards.slice(first, last) as c, i (c.key)}
      {@const n = first + i}
      <div
        class="card"
        style:width="{w}px"
        style:height="{h}px"
        style:transform="translate({16 + (n % cols) * (w + GAP)}px, {Math.floor(n / cols) * step}px)"
      >
        <div class="cover" inert><Thumb asset={c.cover} px={w} badges={false} /></div>
        <button onclick={() => onpick(n)}><strong>{c.title}</strong><span>{c.sub}</span></button>
      </div>
    {/each}
  </div>
</div>

<style>
  .content {
    position: relative;
  }
  .card {
    position: absolute;
    left: 0;
    border-radius: 16px;
    overflow: hidden;
    background: var(--tile);
  }
  .cover {
    height: 100%;
  }
  button {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 14px 16px;
    text-align: left;
    color: #fff;
    border-radius: 16px;
    background: linear-gradient(transparent 45%, rgba(0, 0, 0, 0.62));
  }
  button:focus-visible {
    outline-offset: -4px;
  }
  strong {
    font-size: 21px;
    line-height: 1.2;
    letter-spacing: -0.01em;
  }
  span {
    font-size: 14px;
  }
</style>
