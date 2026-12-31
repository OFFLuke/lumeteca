<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { api } from "../lib/api";
  import { DONATIONS_OPEN, KOFI_OPEN, SPONSORS_OPEN } from "../lib/donations";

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
<div class="links">
  <button type="button" class="btn" onclick={() => open("project")}>Sito del progetto</button>
  <button type="button" class="btn" onclick={() => open("issues")}>Segnala un problema</button>
  <button type="button" class="btn" onclick={() => open("licenses")}>Licenze</button>
</div>
{#if DONATIONS_OPEN}
  <section>
    <h3>Sostieni Lumeteca</h3>
    <p>La donazione è facoltativa e non sblocca funzioni. Il pagamento avviene nel browser.</p>
    <div class="links">
      {#if KOFI_OPEN}<button type="button" class="btn" onclick={() => open("kofi")}>Dona con Ko-fi</button>{/if}
      {#if SPONSORS_OPEN}<button type="button" class="btn" onclick={() => open("sponsors")}>Dona con GitHub Sponsors</button>{/if}
    </div>
  </section>
{/if}
<p class="small">Progetto indipendente, non affiliato ad Apple Inc. iPhone e iCloud sono marchi di Apple Inc.</p>
{#if error}<p class="error" role="alert">{error}</p>{/if}
<div class="actions">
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
