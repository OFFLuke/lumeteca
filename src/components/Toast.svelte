<script lang="ts">
  // Messaggio breve in basso, con l'eventuale Annulla.
  import { run } from "../lib/actions";
  import { app } from "../lib/state.svelte";
  import { tr } from "../lib/i18n";

  const SECONDS = 6;
  // col puntatore o il fuoco sopra non sparisce: c'è il tempo di premere Annulla
  let held = $state(false);

  $effect(() => {
    if (!app.toast) {
      held = false;
      return;
    }
    if (held) return;
    const timer = setTimeout(() => (app.toast = null), SECONDS * 1000);
    return () => clearTimeout(timer);
  });

  function undo() {
    const action = app.toast?.undo;
    app.toast = null;
    if (action) run(async () => action());
  }
</script>

<!-- la regione resta sempre nella pagina, altrimenti il lettore di schermo non annuncia il primo messaggio -->
<div class="region" role="status" aria-live="polite">
  {#if app.toast}
    <div
      class="toast"
      role="presentation"
      onpointerenter={() => (held = true)}
      onpointerleave={() => (held = false)}
      onfocusin={() => (held = true)}
      onfocusout={() => (held = false)}
    >
      <span>{app.toast.text}</span>
      {#if app.toast.undo}<button onclick={undo}>{tr("Annulla|azione")}</button>{/if}
    </div>
  {/if}
</div>

<style>
  .region {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 84px;
    z-index: 300;
    display: grid;
    place-items: center;
    pointer-events: none;
  }
  .toast {
    display: flex;
    align-items: center;
    gap: 14px;
    max-width: min(560px, calc(100vw - 32px));
    padding: 9px 16px;
    border-radius: 11px;
    background: rgba(40, 40, 42, 0.95);
    color: #fff;
    font-size: 13px;
    box-shadow: var(--shadow);
    pointer-events: auto;
  }
  span {
    overflow-wrap: anywhere;
  }
  button {
    font-weight: 600;
    color: #6cb6ff;
  }
  button:hover {
    text-decoration: underline;
  }
  button:focus-visible {
    outline: 2px solid #6cb6ff;
    outline-offset: 3px;
    border-radius: 3px;
  }
</style>
