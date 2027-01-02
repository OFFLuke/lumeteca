<script lang="ts">
  // Impostazioni dell'app. Ogni scelta vale subito: non c'è niente da confermare.
  import { getVersion } from "@tauri-apps/api/app";
  import { fail, run } from "../lib/actions";
  import { api } from "../lib/api";
  import { chooseLanguage, chosenLanguage, LANGUAGES, tr, type Language } from "../lib/i18n";
  import { app, saveFlag, savedView, saveView, type View } from "../lib/state.svelte";
  import { loadTheme, setTheme, type Theme } from "../lib/theme";
  import { checkUpdates, downloadUpdate, installUpdate, setAutoUpdates, updates } from "../lib/updates.svelte";

  let { onclose, onchangelibrary }: { onclose: () => void; onchangelibrary: () => void } = $props();

  const THEMES: [Theme, string][] = [["system", tr("Sistema")], ["light", tr("Chiaro")], ["dark", tr("Scuro")]];
  const VIEWS: [View, string][] = [["years", tr("Anni")], ["months", tr("Mesi")], ["days", tr("Giorni")], ["all", tr("Tutte le foto")]];

  let theme = $state(loadTheme());
  let view = $state(savedView());
  let version = $state("");
  getVersion().then((v) => (version = v), () => {});
  const scanning = $derived(!!app.progress && app.progress.phase !== "done");

  async function pickTheme(t: Theme) {
    if (await run(() => setTheme(t))) theme = t;
  }
  function toggle(key: "aspect" | "filmstrip") {
    app[key] = !app[key];
    saveFlag(`foto.${key}`, app[key]);
  }
</script>

{#snippet flag(on: boolean, label: string, note: string, ontoggle: () => void)}
  <button type="button" class="switch" role="switch" aria-checked={on} onclick={ontoggle}>
    <span>{label}<small>{note}</small></span>
    <span class="track"></span>
  </button>
{/snippet}

{#snippet updateSection()}
  <section>
    <h3>{tr("Aggiornamenti")}</h3>
    {#if updates.version}
      <div class="update">
        <strong>{tr("È disponibile Almond {0}", updates.version)}</strong>
        {#if updates.step === "downloading"}
          <small>{tr("Scarico l'aggiornamento… {0}%", Math.floor(updates.part * 100))}</small>
          <progress value={updates.part} aria-label={tr("Aggiornamenti")}></progress>
        {:else}
          <small>{app.job ? tr("Aspetta che finisca l'importazione o l'esportazione.") : tr("Almond si chiude e si riapre aggiornata. Foto, album e modifiche restano.")}</small>
          <div class="buttons">
            <button type="button" class="btn primary" disabled={!!app.job} onclick={updates.step === "ready" ? installUpdate : downloadUpdate}>
              {updates.step === "ready" ? tr("Riavvia e aggiorna") : tr("Aggiorna")}
            </button>
            <button type="button" class="btn" onclick={() => api.openLink("releases").catch(fail)}>{tr("Novità")}</button>
          </div>
        {/if}
      </div>
    {:else}
      <div class="row">
        <span role="status">{updates.step === "latest" ? tr("Almond {0} è aggiornata", version) : tr("Versione {0}", version)}</span>
        <button type="button" class="btn" disabled={updates.step === "checking"} onclick={() => checkUpdates()}>
          {updates.step === "checking" ? tr("Controllo…") : tr("Controlla ora")}
        </button>
      </div>
    {/if}
    {#if updates.error}<p class="error" role="alert">{updates.error}</p>{/if}
    {@render flag(
      updates.auto,
      tr("Controlla da sola"),
      tr("All'apertura e una volta al giorno chiede a GitHub se c'è una versione nuova. Non invia le tue foto."),
      () => setAutoUpdates(!updates.auto),
    )}
  </section>
{/snippet}

<!-- il fuoco parte dal titolo: sul pulsante in fondo la finestra si aprirebbe già scorsa -->
<!-- svelte-ignore a11y_autofocus -->
<h2 id="dialog-title" tabindex="-1" autofocus>{tr("Impostazioni")}</h2>

<!-- con una versione nuova la notifica sta in cima, altrimenti in fondo -->
{#if updates.version}{@render updateSection()}{/if}

<section>
  <h3>{tr("Aspetto")}</h3>
  <div class="row">
    <span id="set-theme">{tr("Tema")}</span>
    <div class="segmented" role="group" aria-labelledby="set-theme">
      {#each THEMES as [id, label]}
        <button type="button" class:on={theme === id} aria-pressed={theme === id} onclick={() => pickTheme(id)}>{label}</button>
      {/each}
    </div>
  </div>
  <label class="row">
    <span>{tr("Lingua")}</span>
    <!-- cambiare lingua ricarica l'app: non a metà di un'importazione o di un aggiornamento -->
    <select
      disabled={!!app.job || updates.step === "downloading"}
      value={chosenLanguage() ?? ""}
      onchange={(e) => chooseLanguage((e.currentTarget.value || null) as Language | null)}
    >
      <option value="">{tr("Lingua di Windows")}</option>
      {#each Object.entries(LANGUAGES) as [id, name] (id)}<option value={id} lang={id}>{name}</option>{/each}
    </select>
  </label>
  <label class="row">
    <span>{tr("All'apertura mostra")}</span>
    <select bind:value={view} onchange={() => saveView(view)}>
      {#each VIEWS as [id, label]}<option value={id}>{label}</option>{/each}
    </select>
  </label>
</section>

<section>
  <h3>{tr("Foto|sezione")}</h3>
  {@render flag(app.aspect, tr("Proporzioni originali|impostazione"), tr("Nella griglia le foto si vedono intere, senza ritaglio quadrato."), () => toggle("aspect"))}
  {@render flag(app.filmstrip, tr("Striscia di miniature"), tr("Sotto la foto aperta, le precedenti e le successive."), () => toggle("filmstrip"))}
</section>

<section>
  <h3>{tr("Libreria")}</h3>
  <div class="row">
    <span class="path" title={app.lib?.root}>{app.lib?.root}</span>
    <button type="button" class="btn" disabled={!!app.job} onclick={() => { onclose(); onchangelibrary(); }}>{tr("Cambia…")}</button>
  </div>
  <div class="row">
    <span>{tr("Cerca foto aggiunte o modificate")}</span>
    <button type="button" class="btn" disabled={scanning} onclick={() => run(() => api.rescan())}>{scanning ? tr("In corso…") : tr("Cerca ora")}</button>
  </div>
  <div class="row">
    <span>{tr("Vedi le foto sul telefono")}</span>
    <button type="button" class="btn" onclick={() => (app.dialog = { kind: "phone" })}>{tr("Configura…")}</button>
  </div>
</section>

{#if !updates.version}{@render updateSection()}{/if}

<div class="actions">
  <button type="button" class="btn primary" onclick={onclose}>{tr("Fine")}</button>
</div>

<style>
  h2:focus {
    outline: none;
  }
  section {
    margin-top: 18px;
  }
  h3 {
    margin: 0 0 4px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-2);
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-height: 42px;
    font-size: 13px;
    font-weight: 500;
  }
  .row .btn,
  .row select,
  .segmented {
    flex: none;
  }
  .path {
    overflow-wrap: anywhere;
  }
  small {
    display: block;
    margin-top: 1px;
    font-size: 12px;
    font-weight: 400;
    color: var(--text-2);
  }
  .update {
    margin-bottom: 6px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--bg-elev);
    font-size: 13px;
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 10px;
  }
  progress {
    display: block;
    width: 100%;
    height: 6px;
    margin-top: 10px;
    accent-color: var(--accent);
  }
</style>
