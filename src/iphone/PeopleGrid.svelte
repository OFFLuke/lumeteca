<script lang="ts">
  import { faceUrl, type Person } from "../lib/api";
  import { plural } from "../lib/format";
  import { openPerson } from "./lists";
  import { num, tr } from "../lib/i18n";

  let { persons, row = false }: { persons: Person[]; row?: boolean } = $props();
</script>

<div class="people" class:row>
  {#each persons as p (p.id)}
    <button onclick={() => openPerson(p)} aria-label={`${p.name ?? tr("Persona senza nome")}, ${plural(p.count, "foto|una", "foto|più")}`}>
      <span class="face">
        {#if p.cover != null}<img src={faceUrl(p.cover)} alt="" loading="lazy" decoding="async" draggable="false" />{/if}
      </span>
      {#if p.name}<strong>{p.name}</strong>{/if}
      {#if !row}<small>{num(p.count)}</small>{/if}
    </button>
  {/each}
</div>

<style>
  .people {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(100px, 1fr));
    gap: 18px 10px;
    padding: 0 16px;
  }
  .row {
    display: flex;
    gap: 14px;
    overflow-x: auto;
    overscroll-behavior-x: contain;
  }
  button {
    min-width: 0;
    text-align: center;
  }
  .row button {
    flex: none;
    width: 84px;
  }
  .face {
    display: block;
    aspect-ratio: 1;
    margin-bottom: 5px;
    border-radius: 50%;
    overflow: hidden;
    background: var(--tile);
  }
  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  strong,
  small {
    display: block;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 13px;
  }
  strong {
    font-weight: 500;
  }
  small {
    color: var(--text-2);
  }
</style>
