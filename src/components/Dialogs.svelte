<script lang="ts">
  // Finestre di dialogo. <dialog> con showModal tiene il fuoco all'interno e sta sopra a tutto.
  import { run } from "../lib/actions";
  import { app, type Dialog } from "../lib/state.svelte";
  import DialogAbout from "./DialogAbout.svelte";
  import DialogAddToAlbum from "./DialogAddToAlbum.svelte";
  import DialogAlbum from "./DialogAlbum.svelte";
  import DialogExport from "./DialogExport.svelte";
  import DialogImport from "./DialogImport.svelte";
  import DialogKeywords from "./DialogKeywords.svelte";
  import DialogPhone from "./DialogPhone.svelte";
  import DialogSettings from "./DialogSettings.svelte";
  import { tr } from "../lib/i18n";

  let { onchangelibrary }: { onchangelibrary: () => void } = $props();

  let busy = $state(false);

  function close() {
    app.dialog = null;
  }

  function modal(node: HTMLDialogElement) {
    node.showModal();
    // rende il fuoco a chi ha aperto il dialogo
    return { destroy: () => node.close() };
  }

  async function confirm(dialog: Extract<Dialog, { kind: "confirm" }>) {
    busy = true;
    await run(async () => dialog.run());
    busy = false;
    if (app.dialog === dialog) close();
  }
</script>

{#key app.dialog}
  {#if app.dialog}
    {@const d = app.dialog}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <dialog
      use:modal
      tabindex="-1"
      aria-labelledby="dialog-title"
      class:wide={d.kind === "album" && d.albumKind === 2}
      onkeydown={(e) => e.stopPropagation()}
      oncancel={(e) => {
        e.preventDefault();
        close();
      }}
    >
      {#if d.kind === "export"}
        <DialogExport ids={d.ids} onclose={close} />
      {:else if d.kind === "import"}
        <DialogImport onclose={close} />
      {:else if d.kind === "phone"}
        <DialogPhone onclose={close} />
      {:else if d.kind === "about"}
        <DialogAbout onclose={close} />
      {:else if d.kind === "settings"}
        <DialogSettings onclose={close} {onchangelibrary} />
      {:else if d.kind === "album"}
        <DialogAlbum kind={d.albumKind} ids={d.ids} edit={d.edit} onclose={close} />
      {:else if d.kind === "add-to-album"}
        <DialogAddToAlbum ids={d.ids} onclose={close} />
      {:else if d.kind === "keywords"}
        <DialogKeywords ids={d.ids} onclose={close} />
      {:else}
        <h2 id="dialog-title">{d.title}</h2>
        <p>{d.text}</p>
        <div class="actions">
          <!-- per le azioni distruttive il fuoco parte da Annulla: Invio non elimina mai nulla -->
          <!-- svelte-ignore a11y_autofocus -->
          <button class="btn" autofocus={d.danger} onclick={close}>{tr("Annulla")}</button>
          <!-- svelte-ignore a11y_autofocus -->
          <button class="btn {d.danger ? 'danger' : 'primary'}" autofocus={!d.danger} disabled={busy} onclick={() => confirm(d)}>
            {busy ? tr("Attendi…") : d.action}
          </button>
        </div>
      {/if}
    </dialog>
  {/if}
{/key}

<style>
  dialog {
    width: 420px;
    max-width: calc(100vw - 32px);
    max-height: calc(100vh - 32px);
    padding: 20px;
    border: 1px solid var(--line);
    border-radius: 14px;
    background: var(--bg);
    color: var(--text);
    box-shadow: var(--shadow);
    outline: none;
    overflow-y: auto;
  }
  dialog.wide {
    width: 640px;
  }
  dialog::backdrop {
    background: rgba(0, 0, 0, 0.35);
  }
  /* stile comune ai contenuti, che stanno nei componenti Dialog* */
  dialog :global {
    h2 {
      margin: 0 0 10px;
      font: 700 17px/1.3 var(--font-display);
      overflow-wrap: anywhere;
    }
    p {
      margin: 0 0 12px;
      font-size: 13px;
      color: var(--text-2);
    }
    .actions {
      display: flex;
      justify-content: flex-end;
      gap: 8px;
      margin-top: 20px;
    }
    .field {
      display: grid;
      gap: 5px;
      margin-top: 12px;
      font-size: 12.5px;
      color: var(--text-2);
    }
    input:not([type="radio"], [type="checkbox"]),
    select {
      min-width: 0;
      height: 32px;
      padding: 0 9px;
      border: 1px solid var(--line);
      border-radius: 7px;
      background: var(--bg-elev);
      color: var(--text);
      font: 13px var(--font);
    }
    input:focus-visible,
    select:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: -1px;
    }
    .error {
      margin: 12px 0 0;
      color: var(--danger);
      overflow-wrap: anywhere;
    }
    .choice {
      display: flex;
      align-items: center;
      gap: 9px;
      width: 100%;
      padding: 8px 10px;
      border-radius: 7px;
      text-align: left;
      font-size: 13px;
    }
    .choice:hover {
      background: var(--bg-hover);
    }
    .choice:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: -2px;
    }
    .choice.on {
      background: var(--accent);
      color: #fff;
    }
    .switch {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 16px;
      text-align: left;
      font-size: 13px;
      width: 100%;
      padding: 6px 0;
      border-radius: 7px;
      font-weight: 500;
    }
    .switch:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 3px;
    }
    .switch[aria-disabled="true"] {
      opacity: 0.45;
    }
    .track {
      flex: none;
      width: 40px;
      height: 24px;
      padding: 2px;
      border-radius: 12px;
      background: var(--text-3);
      transition: background 0.15s;
    }
    .track::after {
      content: "";
      display: block;
      width: 20px;
      height: 20px;
      border-radius: 50%;
      background: #fff;
      transition: translate 0.15s;
    }
    [aria-checked="true"] .track {
      background: var(--accent);
    }
    [aria-checked="true"] .track::after {
      translate: 16px;
    }
    @media (prefers-reduced-motion: reduce) {
      .track,
      .track::after {
        transition: none;
      }
    }
  }
</style>
