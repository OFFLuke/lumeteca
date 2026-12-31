<script lang="ts">
  // Foglio che sale dal basso: si chiude trascinandolo giù, toccando fuori o con il pulsante.
  import type { Snippet } from "svelte";
  import { fade, fly } from "svelte/transition";
  import Icon from "../components/Icon.svelte";
  import { tr } from "../lib/i18n";

  let { title, onclose, children }: { title: string; onclose: () => void; children: Snippet } = $props();

  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  let dy = $state(0);
  let from: number | null = null;

  function down(e: PointerEvent) {
    if ((e.target as Element).closest("button")) return;
    from = e.clientY;
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  }
  function up() {
    if (from == null) return;
    from = null;
    if (dy > 70) onclose();
    else dy = 0;
  }
  const focus = (el: HTMLElement) => el.focus({ preventScroll: true });
</script>

<div class="back" transition:fade={{ duration: still ? 0 : 180 }} onclick={onclose} aria-hidden="true"></div>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="move" transition:fly={{ y: 500, opacity: 1, duration: still ? 0 : 300 }}>
  <div class="sheet" class:held={dy > 0} role="dialog" aria-modal="true" aria-label={title} tabindex="-1" style:transform="translateY({dy}px)" use:focus>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="top"
      onpointerdown={down}
      onpointermove={(e) => from != null && (dy = Math.max(0, e.clientY - from))}
      onpointerup={up}
      onpointercancel={up}
    >
      <h2>{title}</h2>
      <button aria-label={tr("Chiudi")} onclick={onclose}><Icon name="close" size={18} /></button>
    </div>
    <div class="body">{@render children()}</div>
  </div>
</div>

<style>
  .back {
    position: absolute;
    z-index: 10;
    inset: 0;
    background: rgba(0, 0, 0, 0.35);
  }
  .move {
    position: absolute;
    z-index: 11;
    inset: auto 0 0;
    max-width: 560px;
    margin: 0 auto;
  }
  .sheet {
    display: flex;
    flex-direction: column;
    max-height: calc(88dvh - var(--safe-t));
    border-radius: 18px 18px 0 0;
    background: var(--bg);
    outline: none;
    transition: transform 0.25s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .held {
    transition: none;
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 8px 2px 20px;
    touch-action: none;
  }
  h2 {
    margin: 0;
    font-size: 19px;
  }
  .top button {
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    color: var(--text-2);
  }
  .body {
    padding: 4px 20px calc(var(--safe-b) + 22px);
    overflow-y: auto;
    overscroll-behavior: contain;
  }
</style>
