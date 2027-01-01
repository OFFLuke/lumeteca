<script lang="ts">
  import { tr } from "../lib/i18n";
  let { onpick, error }: { onpick: () => void; error: string | null } = $props();
  const [before, after] = tr(
    "Scegli la cartella che contiene foto e video. Lumeteca la analizza senza modificare nulla: l'indice e le miniature vengono salvati in una cartella nascosta {0} accanto alle tue foto.",
  ).split("{0}");
</script>

<div class="welcome">
  <img src="/logo.png" alt="" width="96" height="96" />
  <h1>{tr("Benvenuto in Lumeteca")}</h1>
  <p>
    {before}<code>.lumeteca</code>{after}
  </p>
  <button class="btn primary" onclick={onpick}>{tr("Scegli la cartella della libreria…")}</button>
  {#if error}<p class="err">{error}</p>{/if}
  <p class="hint">
    {tr("I file su iCloud, OneDrive o altri cloud non ancora scaricati vengono riconosciuti e lasciati dove sono: Lumeteca non li scarica.")}
  </p>
</div>

<style>
  .welcome {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 14px;
    padding: 40px;
    text-align: center;
    background: var(--bg);
  }
  h1 {
    margin: 4px 0 0;
    font: 700 30px var(--font-display);
    letter-spacing: -0.02em;
  }
  p {
    max-width: 520px;
    margin: 0;
    color: var(--text-2);
  }
  .btn {
    margin-top: 8px;
    padding: 9px 18px;
  }
  .hint {
    font-size: 12px;
    color: var(--text-3);
  }
  .err {
    color: #ff453a;
  }
  code {
    font-size: 12.5px;
  }
</style>
