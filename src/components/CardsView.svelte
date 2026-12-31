<script lang="ts">
  // Viste "Anni" e "Mesi": schede con una foto di copertina.
  import { onMount, tick } from "svelte";
  import { thumbUrl, type Asset } from "../lib/api";
  import { monthLabel, plural, yearOf } from "../lib/format";
  import { byMonth, byYear, keyPhoto } from "../lib/groups";
  import { app, goTo } from "../lib/state.svelte";

  let { items, mode }: { items: Asset[]; mode: "years" | "months" } = $props();

  let scroller: HTMLDivElement;
  const groups = $derived(mode === "years" ? byYear(items) : byMonth(items));

  function open(t: number) {
    goTo(mode === "years" ? "months" : "days", t);
  }

  onMount(async () => {
    await tick();
    const target = app.scrollTo?.view === mode ? app.scrollTo.t : null;
    app.scrollTo = null;
    if (target !== null) {
      const g = groups.find((g) => g.t >= target) ?? groups.at(-1);
      scroller.querySelector(`[data-key="${g?.key}"]`)?.scrollIntoView({ block: "start" });
    } else {
      scroller.scrollTo({ top: scroller.scrollHeight });
    }
  });
</script>

<div class="scroller" bind:this={scroller}>
  <div class="grid" class:years={mode === "years"}>
    {#each groups as g, gi (g.key)}
      {@const cover = keyPhoto(g.items)}
      {#if mode === "months" && (gi === 0 || yearOf(groups[gi - 1].t) !== yearOf(g.t))}
        <h2 class="year-title">{yearOf(g.t)}</h2>
      {/if}
      <button class="card" data-key={g.key} onclick={() => open(g.t)}>
        <img src={thumbUrl(cover, 512)} alt="" loading="lazy" draggable="false" />
        <div class="shade"></div>
        <div class="label">
          <strong>{mode === "years" ? yearOf(g.t) : monthLabel(g.t)}</strong>
          <span>{plural(g.items.length, "elemento", "elementi")}</span>
        </div>
      </button>
    {/each}
  </div>
</div>

<style>
  .scroller {
    position: absolute;
    inset: 0;
    overflow-y: auto;
    padding: calc(var(--top, 52px) + 12px) 24px 32px;
    scroll-padding-top: calc(var(--top, 52px) + 12px);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(340px, 1fr));
    gap: 18px;
    max-width: 1600px;
    margin: 0 auto;
  }
  .grid.years {
    grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
  }
  .year-title {
    grid-column: 1 / -1;
    margin: 18px 0 -4px;
    font: 700 28px var(--font-display);
    letter-spacing: -0.02em;
  }
  .card {
    position: relative;
    aspect-ratio: 4 / 3;
    border-radius: 14px;
    overflow: hidden;
    background: var(--tile);
    box-shadow: 0 2px 10px rgba(0, 0, 0, 0.12);
    transition: transform 0.25s cubic-bezier(0.2, 0.8, 0.2, 1), box-shadow 0.25s;
  }
  .years .card {
    aspect-ratio: 1;
  }
  .card:hover {
    transform: scale(1.015);
    box-shadow: var(--shadow);
  }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .shade {
    position: absolute;
    inset: 0;
    background: linear-gradient(to bottom, rgba(0, 0, 0, 0.45), transparent 45%);
  }
  .label {
    position: absolute;
    top: 14px;
    left: 18px;
    text-align: left;
    color: #fff;
    display: flex;
    flex-direction: column;
  }
  .label strong {
    font: 700 30px/1.1 var(--font-display);
    letter-spacing: -0.02em;
  }
  .years .label strong {
    font-size: 40px;
  }
  .label span {
    font-size: 13px;
    opacity: 0.9;
  }
</style>
