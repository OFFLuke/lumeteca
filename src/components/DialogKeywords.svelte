<script lang="ts">
  import { clearSelection } from "../lib/actions";
  import { api } from "../lib/api";
  import { refreshDocs } from "../lib/docs.svelte";
  import { plural } from "../lib/format";
  import { app } from "../lib/state.svelte";

  let { ids, onclose }: { ids: number[]; onclose: () => void } = $props();

  let text = $state("");
  let error = $state("");
  let busy = $state(false);
  const words = $derived(text.split(",").map((w) => w.trim()).filter(Boolean));

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!words.length || busy) return;
    busy = true;
    try {
      await api.addKeywords(ids, words);
      app.toast = {
        text: `${plural(words.length, "parola chiave aggiunta", "parole chiave aggiunte")} a ${plural(ids.length, "elemento", "elementi")}`,
      };
      clearSelection();
      onclose();
      await refreshDocs();
    } catch (e) {
      error = String(e);
      busy = false;
    }
  }
</script>

<form onsubmit={save}>
  <h2 id="dialog-title">Parole chiave per {plural(ids.length, "elemento", "elementi")}</h2>
  <p>Si aggiungono a quelle già presenti. Separale con una virgola.</p>
  <!-- svelte-ignore a11y_autofocus -->
  <input bind:value={text} placeholder="mare, vacanze" aria-label="Parole chiave" autofocus />
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <div class="actions">
    <button type="button" class="btn" onclick={onclose}>Annulla</button>
    <button class="btn primary" disabled={!words.length || busy}>Aggiungi</button>
  </div>
</form>

<style>
  input {
    width: 100%;
  }
</style>
