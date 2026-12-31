<script lang="ts">
  // Barra in alto delle schermate aperte sopra una scheda.
  import type { Snippet } from "svelte";
  import Icon from "../components/Icon.svelte";
  import { nav } from "./nav.svelte";
  import { tr } from "../lib/i18n";

  let { title, sub = "", children }: { title: string; sub?: string; children?: Snippet } = $props();
</script>

<header>
  <button class="side" aria-label={tr("Indietro")} onclick={nav.back}><Icon name="back" size={24} /></button>
  <div class="text">
    <h1>{title}</h1>
    {#if sub}<span>{sub}</span>{/if}
  </div>
  <div class="side">{@render children?.()}</div>
</header>

<style>
  header {
    position: absolute;
    z-index: 2;
    inset: 0 0 auto;
    height: var(--head);
    padding: var(--safe-t) 4px 0;
    display: flex;
    align-items: center;
    background: var(--toolbar);
    -webkit-backdrop-filter: blur(24px) saturate(1.8);
    backdrop-filter: blur(24px) saturate(1.8);
    border-bottom: 1px solid var(--line);
  }
  .side {
    flex: none;
    width: 48px;
    height: 48px;
    display: grid;
    place-items: center;
    color: var(--accent);
  }
  .text {
    flex: 1;
    min-width: 0;
    text-align: center;
  }
  h1 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
    line-height: 1.25;
  }
  h1,
  span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  span {
    display: block;
    font-size: 12px;
    color: var(--text-2);
  }
</style>
