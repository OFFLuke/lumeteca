<script lang="ts">
  // Scheda Raccolte: preferiti, album, persone, ricordi e tipi di media.
  import { app, SECTIONS, type Section } from "../lib/state.svelte";
  import Icon from "../components/Icon.svelte";
  import Thumb from "../components/Thumb.svelte";
  import AlbumGrid from "./AlbumGrid.svelte";
  import { library } from "./data.svelte";
  import { childrenOf, openSection } from "./lists";
  import { memories, memorySub, openMemory } from "./memories.svelte";
  import { nav } from "./nav.svelte";
  import PeopleGrid from "./PeopleGrid.svelte";
  import { num, tr } from "../lib/i18n";

  const TYPES: [Section, string][] = [
    ["videos", "video"], ["selfies", "selfie"], ["portraits", "portrait"], ["panoramas", "panoramas"],
    ["long-exposure", "long-exposure"], ["timelapse", "timelapse"], ["slow-motion", "slow-motion"],
    ["cinematic", "cinematic"], ["bursts", "burst"], ["screenshots", "screenshots"],
    ["screen-recordings", "screen-recording"], ["raw", "raw"], ["dual-camera", "dual-camera"],
  ];
  const count = (id: Section) => library.all.reduce((n, a) => n + (SECTIONS[id].test(a) ? 1 : 0), 0);
  const types = $derived(TYPES.map(([id, icon]) => ({ id, icon, n: count(id) })).filter((t) => t.n));
  const favorites = $derived(count("favorites"));
  const nodate = $derived(count("nodate"));
  const albums = $derived(childrenOf(null));
  const list = $derived(memories());
</script>

{#snippet row(id: Section, icon: string, n: number)}
  <button class="row" onclick={() => openSection(id)}>
    <span class="ic"><Icon name={icon} size={22} /></span>
    <span class="label">{SECTIONS[id].label}</span>
    <span class="n">{num(n)}</span>
    <span class="go"><Icon name="right" size={16} /></span>
  </button>
{/snippet}

{#snippet heading(title: string, all?: () => void)}
  <div class="heading">
    <h2>{title}</h2>
    {#if all}<button onclick={all} aria-label={tr("Vedi tutto: {0}", title)}>{tr("Vedi tutto")}</button>{/if}
  </div>
{/snippet}

<div class="scroller page">
  <h1>{tr("Raccolte")}</h1>
  <div class="rows">{@render row("favorites", "heart", favorites)}</div>

  {#if albums.length}
    {@render heading(tr("Album"))}
    <AlbumGrid {albums} />
  {/if}
  {#if app.persons.length}
    {@render heading(tr("Persone"), () => nav.push({ kind: "people" }))}
    <PeopleGrid persons={app.persons.slice(0, 16)} row />
  {/if}
  {#if list.length}
    {@render heading(tr("Ricordi"), () => nav.push({ kind: "memories" }))}
    <div class="memories">
      {#each list.slice(0, 8) as m (m.id)}
        <div class="memory">
          <div class="cover" inert><Thumb asset={m.cover} px={260} badges={false} /></div>
          <button onclick={() => openMemory(m)}><strong>{m.title}</strong><span>{memorySub(m)}</span></button>
        </div>
      {/each}
    </div>
  {/if}
  {#if types.length}
    {@render heading(tr("Tipi di media"))}
    <div class="rows">{#each types as t (t.id)}{@render row(t.id, t.icon, t.n)}{/each}</div>
  {/if}
  {#if nodate}
    {@render heading(tr("Altro"))}
    <div class="rows">{@render row("nodate", "nodate", nodate)}</div>
  {/if}
</div>

<style>
  .page {
    padding: calc(var(--safe-t) + 14px) 0 calc(var(--bottom) + 28px);
  }
  h1 {
    margin: 0 16px 14px;
    font-size: 32px;
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  .heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 44px;
    margin: 20px 16px 4px;
  }
  h2 {
    margin: 0;
    font-size: 21px;
    font-weight: 700;
    letter-spacing: -0.01em;
  }
  .heading button {
    min-height: 44px;
    color: var(--accent);
  }
  .rows {
    margin: 0 16px;
    border-radius: 14px;
    overflow: hidden;
    background: var(--bg-elev);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 50px;
    padding: 0 12px 0 14px;
    text-align: left;
  }
  .row + .row {
    border-top: 1px solid var(--line);
  }
  .row:active {
    background: var(--bg-active);
  }
  .ic {
    display: grid;
    color: var(--accent);
  }
  .label {
    flex: 1;
  }
  .n,
  .go {
    color: var(--text-2);
  }
  .go {
    display: grid;
  }
  .memories {
    display: flex;
    gap: 12px;
    padding: 0 16px;
    overflow-x: auto;
    overscroll-behavior-x: contain;
    scroll-snap-type: x proximity;
    scroll-padding: 16px;
  }
  .memory {
    position: relative;
    flex: none;
    width: 250px;
    height: 170px;
    border-radius: 16px;
    overflow: hidden;
    scroll-snap-align: start;
  }
  .cover {
    height: 100%;
  }
  .memory button {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 12px 14px;
    text-align: left;
    color: #fff;
    background: linear-gradient(transparent 40%, rgba(0, 0, 0, 0.62));
  }
  .memory button:focus-visible {
    outline-offset: -4px;
  }
  .memory strong {
    font-size: 17px;
    line-height: 1.2;
  }
  .memory span {
    font-size: 13px;
  }
</style>
