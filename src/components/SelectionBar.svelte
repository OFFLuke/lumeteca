<script lang="ts">
  // Barra in basso con le azioni sulle foto selezionate.
  import { clearSelection, photoActions } from "../lib/actions";
  import { plural } from "../lib/format";
  import { selected } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import { tr } from "../lib/i18n";

  const entries = $derived(photoActions([...selected]));
</script>

<div class="bar" role="toolbar" aria-label={tr("Azioni sulla selezione")}>
  {#if selected.size}
    <span class="count" aria-live="polite">{plural(selected.size, "selezionato", "selezionati")}</span>
    {#each entries as entry}
      <button class="icon-btn" class:danger={entry.danger} title={entry.label} aria-label={entry.label} onclick={entry.run}>
        <Icon name={entry.icon} size={17} />
      </button>
    {/each}
    <button class="icon-btn" title={tr("Annulla selezione (Esc)")} aria-label={tr("Annulla selezione")} onclick={clearSelection}>
      <Icon name="close" size={15} />
    </button>
  {:else}
    <span class="count hint">{tr("Fai clic sulle foto da selezionare")}</span>
  {/if}
</div>

<style>
  .bar {
    position: absolute;
    left: 50%;
    bottom: 22px;
    transform: translateX(-50%);
    z-index: 6;
    display: flex;
    align-items: center;
    gap: 2px;
    max-width: calc(100% - 24px);
    padding: 6px 8px 6px 16px;
    border-radius: 12px;
    border: 1px solid var(--line);
    background: var(--toolbar);
    backdrop-filter: blur(24px) saturate(1.8);
    box-shadow: 0 4px 22px rgba(0, 0, 0, 0.2);
    font-size: 13px;
  }
  .count {
    margin-right: 8px;
    font-weight: 500;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .hint {
    padding: 6px 0;
    color: var(--text-2);
  }
  .danger {
    color: var(--danger);
  }
</style>
