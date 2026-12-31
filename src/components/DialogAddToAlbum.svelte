<script lang="ts">
  import { addToAlbum } from "../lib/actions";
  import type { Album } from "../lib/api";
  import { plural } from "../lib/format";
  import { app } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import { tr } from "../lib/i18n";

  let { ids, onclose }: { ids: number[]; onclose: () => void } = $props();

  // solo gli album normali: cartelle e album smart non accettano foto
  const albums = $derived(app.albums.filter((a) => a.kind === 0));
  const folderOf = (a: Album) => app.albums.find((p) => p.id === a.parent)?.name;

  function pick(album: number) {
    // prima di chiudere: chiudendo, `ids` sparisce insieme al dialogo
    addToAlbum(album, ids);
    onclose();
  }
</script>

<h2 id="dialog-title">{tr("Aggiungi {0} a un album", plural(ids.length, "elemento", "elementi"))}</h2>
<div class="list">
  <button class="choice" onclick={() => (app.dialog = { kind: "album", albumKind: 0, ids })}>
    <Icon name="plus" size={16} /> {tr("Nuovo album…")}
  </button>
  {#each albums as a (a.id)}
    <button class="choice" onclick={() => pick(a.id)}>
      <Icon name="album" size={16} />
      <span>{a.name}</span>
      {#if folderOf(a)}<small>{folderOf(a)}</small>{/if}
    </button>
  {/each}
</div>
<div class="actions"><button class="btn" onclick={onclose}>{tr("Annulla")}</button></div>

<style>
  .list {
    max-height: 320px;
    overflow-y: auto;
  }
  span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  small {
    margin-left: auto;
    flex: none;
    max-width: 40%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-2);
  }
</style>
