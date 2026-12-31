<script lang="ts">
  // Menu a comparsa: tasto destro sulle foto, "+" e "…" nella barra laterale.
  import { onMount } from "svelte";
  import type { MenuEntry } from "../lib/actions";
  import Icon from "./Icon.svelte";

  let { x, y, entries, onclose }: { x: number; y: number; entries: MenuEntry[]; onclose: () => void } = $props();

  let menu: HTMLDivElement;
  let w = $state(0);
  let h = $state(0);
  let winW = $state(0);
  let winH = $state(0);
  const left = $derived(Math.max(8, Math.min(x, winW - w - 8)));
  const top = $derived(Math.max(8, Math.min(y, winH - h - 8)));

  let before: HTMLElement | null = null;
  onMount(() => {
    before = document.activeElement as HTMLElement | null;
    menu.focus();
  });

  function close() {
    onclose();
    before?.focus({ preventScroll: true });
  }

  function pick(entry: MenuEntry) {
    close();
    entry.run();
  }

  function onkeydown(e: KeyboardEvent) {
    e.stopPropagation();
    const items = [...menu.querySelectorAll("button")];
    const i = items.indexOf(document.activeElement as HTMLButtonElement);
    const to: Record<string, number> = {
      ArrowDown: (i + 1) % items.length,
      ArrowUp: i <= 0 ? items.length - 1 : i - 1,
      Home: 0,
      End: items.length - 1,
    };
    if (e.key in to) items[to[e.key]].focus();
    else if (e.key === "Escape" || e.key === "Tab") close();
    else return;
    e.preventDefault();
  }
</script>

<svelte:window bind:innerWidth={winW} bind:innerHeight={winH} />

<!-- il fondo trasparente fa sì che il clic fuori chiuda il menu senza aprire la foto sotto -->
<div
  class="back"
  role="presentation"
  onpointerdown={close}
  oncontextmenu={(e) => {
    e.preventDefault();
    close();
  }}
></div>
<div
  class="menu"
  role="menu"
  tabindex="-1"
  bind:this={menu}
  bind:offsetWidth={w}
  bind:offsetHeight={h}
  style:left="{left}px"
  style:top="{top}px"
  {onkeydown}
  oncontextmenu={(e) => e.preventDefault()}
>
  {#each entries as entry}
    <!-- il mouse sposta il fuoco: mai due voci evidenziate insieme -->
    <button
      role="menuitem"
      tabindex="-1"
      class:danger={entry.danger}
      onpointermove={(e) => e.currentTarget.focus()}
      onclick={() => pick(entry)}
    >
      <Icon name={entry.icon} size={16} />
      {entry.label}
    </button>
  {/each}
</div>

<style>
  .back {
    position: fixed;
    inset: 0;
    z-index: 400;
  }
  .menu {
    position: fixed;
    z-index: 401;
    min-width: 200px;
    max-width: calc(100vw - 16px);
    max-height: calc(100vh - 16px);
    overflow-y: auto;
    padding: 5px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--bg-elev);
    box-shadow: var(--shadow);
    outline: none;
  }
  button {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    padding: 6px 12px 6px 8px;
    border-radius: 6px;
    font-size: 13px;
    text-align: left;
    white-space: nowrap;
  }
  .danger {
    color: var(--danger);
  }
  button:focus {
    background: var(--accent);
    color: #fff;
    outline: none;
  }
</style>
