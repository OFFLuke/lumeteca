<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { api } from "../lib/api";
  import { DONATIONS_OPEN, KOFI_OPEN, SPONSORS_OPEN } from "../lib/donations";
  import { chooseLanguage, chosenLanguage, LANGUAGES, tr, trError, type Language } from "../lib/i18n";
  import { app } from "../lib/state.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let version = $state("");
  let error = $state("");
  getVersion().then((v) => (version = v), () => {});

  async function open(what: Parameters<typeof api.openLink>[0]) {
    error = "";
    try {
      await api.openLink(what);
    } catch (e) {
      error = trError(e);
    }
  }
</script>

<div class="head">
  <img src="/logo.png" alt="" width="56" height="56" />
  <div>
    <h2 id="dialog-title">Lumeteca</h2>
    <span>{version ? tr("Versione {0}", version) : ""}</span>
  </div>
</div>
<p>{tr("Gratuita e con codice aperto. Le foto restano sul tuo PC: niente account, pubblicità o raccolta di dati.")}</p>
<div class="links">
  <button type="button" class="btn" onclick={() => open("project")}>{tr("Sito del progetto")}</button>
  <button type="button" class="btn" onclick={() => open("issues")}>{tr("Segnala un problema")}</button>
  <button type="button" class="btn" onclick={() => open("licenses")}>{tr("Licenze")}</button>
</div>
<label class="language">
  {tr("Lingua")}
  <!-- cambiare lingua ricarica l'app: non a metà di un'importazione -->
  <select disabled={!!app.job} value={chosenLanguage() ?? ""} onchange={(e) => chooseLanguage((e.currentTarget.value || null) as Language | null)}>
    <option value="">{tr("Lingua di Windows")}</option>
    {#each Object.entries(LANGUAGES) as [id, name] (id)}<option value={id} lang={id}>{name}</option>{/each}
  </select>
</label>
{#if DONATIONS_OPEN}
  <section>
    <h3>{tr("Sostieni Lumeteca")}</h3>
    <p>{tr("La donazione è facoltativa e non sblocca funzioni. Il pagamento avviene nel browser.")}</p>
    <div class="links">
      {#if KOFI_OPEN}<button type="button" class="btn" onclick={() => open("kofi")}>{tr("Dona con Ko-fi")}</button>{/if}
      {#if SPONSORS_OPEN}<button type="button" class="btn" onclick={() => open("sponsors")}>{tr("Dona con GitHub Sponsors")}</button>{/if}
    </div>
  </section>
{/if}
<p class="small">{tr("Progetto indipendente, non affiliato ad Apple Inc. iPhone e iCloud sono marchi di Apple Inc.")}</p>
{#if error}<p class="error" role="alert">{error}</p>{/if}
<div class="actions">
  <!-- svelte-ignore a11y_autofocus -->
  <button type="button" class="btn primary" autofocus onclick={onclose}>{tr("Fine")}</button>
</div>

<style>
  .head {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-bottom: 14px;
  }
  .head h2 {
    margin: 0;
  }
  .head span {
    font-size: 13px;
    color: var(--text-2);
  }
  .links {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 16px 0;
  }
  .language {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  section {
    margin: 16px 0;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  section h3 {
    margin: 0 0 4px;
    font-size: 14px;
  }
  section p {
    margin: 0;
  }
  section .links {
    margin: 10px 0 0;
  }
  .small {
    margin: 0;
    font-size: 12px;
  }
</style>
