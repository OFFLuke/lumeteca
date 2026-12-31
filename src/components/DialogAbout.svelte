<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { api } from "../lib/api";
  import { DONATIONS_OPEN } from "../lib/project";

  let { onclose }: { onclose: () => void } = $props();

  let version = $state("");
  let error = $state("");
  getVersion().then((v) => (version = v), () => {});

  async function open(what: Parameters<typeof api.openLink>[0]) {
    error = "";
    try {
      await api.openLink(what);
    } catch (e) {
      error = String(e);
    }
  }
</script>

<div class="head">
  <img src="/logo.png" alt="" width="56" height="56" />
  <div>
    <h2 id="dialog-title">Lumeteca</h2>
    <span>{version ? `Versione ${version}` : ""}</span>
  </div>
</div>
<p>Gratuita e con codice aperto. Le foto restano sul tuo PC: niente account, pubblicità o raccolta di dati.</p>
{#if DONATIONS_OPEN}<p>
  Se ti è utile, puoi sostenerla con una donazione. È facoltativa e non sblocca funzioni. Il pagamento avviene nel browser, su
  GitHub Sponsors.
</p>{/if}
<div class="links">
  <button type="button" class="btn" onclick={() => open("project")}>Sito del progetto</button>
  <button type="button" class="btn" onclick={() => open("issues")}>Segnala un problema</button>
  <button type="button" class="btn" onclick={() => open("licenses")}>Licenze</button>
</div>
<p class="small">Progetto indipendente, non affiliato ad Apple Inc. iPhone e iCloud sono marchi di Apple Inc.</p>
{#if error}<p class="error" role="alert">{error}</p>{/if}
<div class="actions">
  {#if DONATIONS_OPEN}<button type="button" class="btn" onclick={() => open("donate")}>Fai una donazione</button>{/if}
  <!-- svelte-ignore a11y_autofocus -->
  <button type="button" class="btn primary" autofocus onclick={onclose}>Fine</button>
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
  .small {
    margin: 0;
    font-size: 12px;
  }
</style>
