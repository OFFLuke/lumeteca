<script lang="ts">
  import type { Album } from "../lib/api";
  import { keyPhoto } from "../lib/groups";
  import Icon from "../components/Icon.svelte";
  import Thumb from "../components/Thumb.svelte";
  import { childrenOf, ofAlbum, openAlbum } from "./lists";
  import { num, plural, tr } from "../lib/i18n";

  let { albums }: { albums: Album[] } = $props();
  const ICONS = ["album", "folder", "smart-album"];
  const cards = $derived(
    albums.map((a) => {
      const items = ofAlbum(a);
      return { a, n: items.length, cover: items.length ? keyPhoto(items) : null };
    }),
  );
</script>

<div class="albums">
  {#each cards as { a, n, cover } (a.id)}
    <button onclick={() => openAlbum(a)}>
      <span class="cover" inert>
        {#if cover}<Thumb asset={cover} px={180} badges={false} />{:else}<Icon name={ICONS[a.kind]} size={34} />{/if}
      </span>
      <strong>{a.name}</strong>
      <small>
        {#if a.kind}<Icon name={ICONS[a.kind]} size={13} />{/if}
        {a.kind === 1 ? plural(childrenOf(a.id).length, "album|uno", "album|più") : num(n)}
      </small>
    </button>
  {/each}
</div>

<style>
  .albums {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 18px 14px;
    padding: 0 16px;
  }
  button {
    min-width: 0;
    text-align: left;
  }
  .cover {
    display: grid;
    place-items: center;
    aspect-ratio: 1;
    margin-bottom: 6px;
    border-radius: 12px;
    overflow: hidden;
    background: var(--tile);
    color: var(--text-3);
  }
  strong {
    display: block;
    font-size: 15px;
    font-weight: 500;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  small {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 13px;
    color: var(--text-2);
  }
</style>
