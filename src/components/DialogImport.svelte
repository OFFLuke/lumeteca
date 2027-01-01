<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { onDestroy, onMount } from "svelte";
  import { importFiles } from "../lib/actions";
  import { api, type ImportSource } from "../lib/api";
  import { plural } from "../lib/format";
  import { app } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import { tr, trError } from "../lib/i18n";

  let { onclose }: { onclose: () => void } = $props();

  let sources = $state<ImportSource[] | null>(null);
  let source = $state<ImportSource | null>(null);
  let paths = $state<string[]>([]);
  let busy = $state(false);
  let error = $state("");
  let result = $state("");
  let closed = false;
  onDestroy(() => (closed = true));

  async function findSources() {
    sources = null;
    source = null;
    try {
      sources = await api.importSources();
    } catch (e) {
      sources = [];
      error = trError(e);
    }
  }
  onMount(findSources);

  async function choose(directory: boolean) {
    const picked = await open({
      directory,
      multiple: true,
      title: directory ? tr("Scegli le cartelle da importare") : tr("Scegli i file da importare"),
      filters: directory ? undefined : [{ name: tr("Foto e video"), extensions: await api.mediaExtensions() }],
    });
    if (!picked) return;
    paths = Array.isArray(picked) ? picked : [picked];
    source = null;
  }

  async function start(e: SubmitEvent) {
    e.preventDefault();
    if (busy || (!source && !paths.length)) return;
    busy = true;
    error = "";
    try {
      result = await importFiles(source, source ? [] : paths);
      if (closed) app.toast = { text: result };
    } catch (e) {
      error = trError(e);
      if (closed) app.toast = { text: error };
    }
    busy = false;
  }
</script>

{#if result}
  <h2 id="dialog-title">{tr("Importazione finita")}</h2>
  <p role="status">{result}.</p>
  <!-- svelte-ignore a11y_autofocus -->
  <div class="actions"><button class="btn primary" autofocus onclick={onclose}>{tr("Fine")}</button></div>
{:else}
  <form onsubmit={start}>
    <h2 id="dialog-title">{tr("Importa foto e video")}</h2>
    <p>{tr("I file vengono copiati nella libreria, nella cartella “Importate”. Quelli già presenti si saltano.")}</p>
    <fieldset disabled={busy}>
      <div class="head">
        <span>{tr("Dispositivi e schede")}</span>
        <button type="button" class="icon-btn" title={tr("Cerca di nuovo")} aria-label={tr("Cerca di nuovo")} onclick={findSources}>
          <Icon name="refresh" size={15} />
        </button>
      </div>
      {#if !sources}
        <p class="none">{tr("Ricerca in corso…")}</p>
      {:else}
        {#each sources as s (s.id)}
          <button
            type="button"
            class="choice"
            class:on={source?.id === s.id}
            aria-pressed={source?.id === s.id}
            onclick={() => {
              source = s;
              paths = [];
            }}
          >
            <Icon name={s.kind === "device" ? "screenshots" : "folder"} size={16} />
            {trError(s.name)}
          </button>
        {:else}
          <p class="none">{tr("Nessuno. Collega il telefono o la fotocamera, sbloccali e cerca di nuovo.")}</p>
        {/each}
      {/if}
      <div class="head"><span>{tr("Da questo PC")}</span></div>
      <div class="pick">
        <button type="button" class="btn" onclick={() => choose(false)}>{tr("Scegli file…")}</button>
        <button type="button" class="btn" onclick={() => choose(true)}>{tr("Scegli cartelle…")}</button>
      </div>
      {#if paths.length}
        <p class="chosen">
          {paths.length === 1 ? paths[0] : plural(paths.length, "percorso scelto", "percorsi scelti")}
        </p>
      {/if}
    </fieldset>
    {#if busy}
      {@const job = app.job?.job === "export" ? null : app.job}
      <div class="chosen" role="status">
        {#if job?.job === "import-read"}
          {tr("Lettura del telefono: cartella {0} di {1}, {2} file trovati…", job.done + 1, job.total, job.found)}
        {:else if job}
          {tr("Importazione {0} di {1}…", job.done, job.total)}
        {:else}
          {tr("Importazione in corso…")}
        {/if}
      </div>
      <div class="bar"><div style:width="{job ? Math.max(3, (job.done / job.total) * 100) : 3}%"></div></div>
      <p class="none">{tr("Puoi chiudere questa finestra: continua in sottofondo.")}</p>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <div class="actions">
      <button type="button" class="btn" onclick={onclose}>{busy ? tr("Chiudi") : tr("Annulla")}</button>
      <button class="btn primary" disabled={busy || !!app.job || (!source && !paths.length)}>{tr("Importa")}</button>
    </div>
  </form>
{/if}

<style>
  fieldset {
    margin: 0;
    padding: 0;
    border: 0;
    min-width: 0;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 32px;
    margin-top: 6px;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--text-2);
  }
  .none {
    margin: 2px 0 8px;
  }
  .pick {
    display: flex;
    gap: 8px;
  }
  .bar {
    margin-top: 8px;
    height: 6px;
    border-radius: 3px;
    background: var(--bg-active);
    overflow: hidden;
  }
  .bar div {
    height: 100%;
    border-radius: 3px;
    background: var(--accent);
    transition: width 0.2s ease-out;
  }
  .chosen {
    margin: 12px 0 0;
    overflow-wrap: anywhere;
  }
</style>
