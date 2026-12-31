<script lang="ts">
  let { onpick, error }: { onpick: () => void; error: string | null } = $props();
</script>

<div class="welcome">
  <img src="/logo.png" alt="" width="96" height="96" />
  <h1>Benvenuto in Lumeteca</h1>
  <p>
    Scegli la cartella che contiene foto e video. Lumeteca la analizza senza modificare
    nulla: l'indice e le miniature vengono salvati in una cartella nascosta <code>.lumeteca</code>
    accanto alle tue foto.
  </p>
  <button class="btn primary" onclick={onpick}>Scegli la cartella della libreria…</button>
  {#if error}<p class="err">{error}</p>{/if}
  <p class="hint">
    I file di iCloud non ancora scaricati vengono riconosciuti e lasciati dove sono: Lumeteca non li
    scarica.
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
