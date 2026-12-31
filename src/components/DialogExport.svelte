<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { onDestroy } from "svelte";
  import { api } from "../lib/api";
  import { plural } from "../lib/format";
  import { app } from "../lib/state.svelte";
  import { tr, trError } from "../lib/i18n";

  let { ids, onclose }: { ids: number[]; onclose: () => void } = $props();

  let format = $state<"original" | "jpeg">("original");
  let quality = $state(85);
  let max = $state(0);
  let dir = $state("");
  let busy = $state(false);
  let error = $state("");
  let result = $state<{ done: number; errors: string[] } | null>(null);
  let closed = false;
  onDestroy(() => (closed = true));

  async function chooseDir() {
    const d = await open({ directory: true, title: tr("Scegli dove esportare") });
    if (typeof d === "string") dir = d;
  }

  async function start(e: SubmitEvent) {
    e.preventDefault();
    if (!dir) await chooseDir();
    if (!dir || busy) return;
    busy = true;
    error = "";
    try {
      result = await api.exportFiles(ids, dir, { format, quality, max });
      if (closed) {
        const failed = result.errors.length ? ", " + plural(result.errors.length, "non riuscito", "non riusciti") : "";
        app.toast = { text: plural(result.done, "elemento esportato", "elementi esportati") + failed };
      }
    } catch (e) {
      error = trError(e);
      if (closed) app.toast = { text: error };
    }
    busy = false;
  }
</script>

{#if result}
  <h2 id="dialog-title">{plural(result.done, "elemento esportato", "elementi esportati")}</h2>
  <p class="path">{tr("In {0}", dir)}</p>
  {#if result.errors.length}
    <p class="error" role="alert">{plural(result.errors.length, "elemento non esportato", "elementi non esportati")}:</p>
    <ul>
      {#each result.errors as e}<li>{trError(e)}</li>{/each}
    </ul>
  {/if}
  <!-- svelte-ignore a11y_autofocus -->
  <div class="actions"><button class="btn primary" autofocus onclick={onclose}>{tr("Fine")}</button></div>
{:else}
  <form onsubmit={start}>
    <h2 id="dialog-title">{tr("Esporta {0}", plural(ids.length, "elemento", "elementi"))}</h2>
    <fieldset disabled={busy}>
      <label class="radio">
        <input type="radio" bind:group={format} value="original" />
        <span>{tr("File originali")}<small>{tr("Le foto modificate escono con le modifiche applicate")}</small></span>
      </label>
      <label class="radio">
        <input type="radio" bind:group={format} value="jpeg" />
        <span>JPEG<small>{tr("Converte le foto; i video restano come sono")}</small></span>
      </label>
      {#if format === "jpeg"}
        <div class="row">
          <label class="field">
            {tr("Qualità")}
            <select bind:value={quality}>
              <option value={95}>{tr("Massima")}</option>
              <option value={85}>{tr("Alta")}</option>
              <option value={70}>{tr("Media")}</option>
              <option value={50}>{tr("Bassa")}</option>
            </select>
          </label>
          <label class="field">
            {tr("Dimensione")}
            <select bind:value={max}>
              <option value={0}>{tr("Intera")}</option>
              <option value={4096}>{tr("Grande (4096 px)")}</option>
              <option value={2048}>{tr("Media (2048 px)")}</option>
              <option value={1024}>{tr("Piccola (1024 px)")}</option>
            </select>
          </label>
        </div>
      {/if}
      <div class="field">
        {tr("Cartella")}
        <div class="dir">
          <span class:none={!dir} title={dir}>{dir || tr("Nessuna cartella scelta")}</span>
          <button type="button" class="btn" onclick={chooseDir}>{tr("Scegli…")}</button>
        </div>
      </div>
    </fieldset>
    {#if busy}
      <p class="wait" role="status">
        {app.job?.job === "export" ? tr("Esportazione {0} di {1}…", app.job.done, app.job.total) : tr("Esportazione in corso…")}
        <br />{tr("Puoi chiudere questa finestra: continua in sottofondo.")}
      </p>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <div class="actions">
      <button type="button" class="btn" onclick={onclose}>{busy ? tr("Chiudi") : tr("Annulla")}</button>
      <!-- svelte-ignore a11y_autofocus -->
      <button class="btn primary" autofocus disabled={busy}>{tr("Esporta")}</button>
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
  .radio {
    display: flex;
    align-items: baseline;
    gap: 9px;
    padding: 5px 0;
  }
  small {
    display: block;
    color: var(--text-2);
    font-size: 12px;
  }
  .row {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }
  .dir {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .dir span {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
    color: var(--text);
  }
  .dir .none {
    color: var(--text-2);
  }
  .path {
    overflow-wrap: anywhere;
  }
  .wait {
    margin: 14px 0 0;
  }
  ul {
    max-height: 180px;
    overflow-y: auto;
    margin: 6px 0 0;
    padding-left: 18px;
    font-size: 12.5px;
    overflow-wrap: anywhere;
    user-select: text;
  }
</style>
