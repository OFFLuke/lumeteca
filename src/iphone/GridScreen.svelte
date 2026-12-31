<script lang="ts">
  import { plural } from "../lib/format";
  import Icon from "../components/Icon.svelte";
  import Grid from "./Grid.svelte";
  import Head from "./Head.svelte";
  import { insets } from "./insets.svelte";
  import type { Screen } from "./nav.svelte";
  import { tr } from "../lib/i18n";

  let { screen }: { screen: Extract<Screen, { kind: "grid" }> } = $props();
  const items = $derived(screen.items());
  let grid = $state<Grid>();
  let range = $state("");
</script>

{#if items.length}
  <Grid bind:this={grid} bind:range {items} startAt={screen.start === "end" ? -1 : 0} top={insets.head} bottom={insets.bottom} />
{:else}
  <div class="empty"><Icon name="library" size={44} /><p>{tr("Nessuna foto")}</p></div>
{/if}
<Head title={screen.title} sub={items.length ? [plural(items.length, "elemento", "elementi"), range].filter(Boolean).join(" · ") : ""}>
  {#if items.length}
    <button class="cols" aria-label={tr("Cambia numero di colonne")} onclick={() => grid?.cycle()}><Icon name="library" size={20} /></button>
  {/if}
</Head>

<style>
  .cols {
    width: 48px;
    height: 48px;
    display: grid;
    place-items: center;
  }
</style>
