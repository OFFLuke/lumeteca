<script lang="ts">
  // Salva su iPhone. Con una connessione sicura si apre il foglio di condivisione di iOS;
  // altrimenti Safari non lo permette e si passa dalla pressione prolungata o dal download.
  import { onDestroy, onMount } from "svelte";
  import { F, originalUrl, previewUrl, type Asset } from "../lib/api";
  import { docs } from "../lib/docs.svelte";
  import Icon from "../components/Icon.svelte";
  import Sheet from "./Sheet.svelte";
  import { tr } from "../lib/i18n";

  let { asset, onclose }: { asset: Asset; onclose: () => void } = $props();

  // il foglio si riapre per ogni foto: basta il valore iniziale
  // svelte-ignore state_referenced_locally
  const a = asset;
  const video = a.k === 1;

  const canShare = (() => {
    try {
      return isSecureContext && !!navigator.canShare?.({ files: [new File(["x"], "x.jpg", { type: "image/jpeg" })] });
    } catch {
      return false;
    }
  })();

  let done = $state(0);
  let file = $state.raw<File | null>(null);
  let error = $state("");
  let src = $state(originalUrl(a.id));
  let reduced = $state(false);
  let loaded = $state(false);
  const abort = new AbortController();
  onDestroy(() => abort.abort());

  function name(type: string) {
    const n = docs.byId.get(a.id)?.n ?? `foto-${a.id}`;
    // una foto modificata arriva sempre in JPEG
    return a.f & F.EDITED && type === "image/jpeg" ? n.replace(/\.[^.]*$/, "") + ".jpg" : n;
  }

  async function download() {
    error = "";
    done = 0;
    try {
      const r = await fetch(originalUrl(a.id), { signal: abort.signal });
      if (!r.ok || !r.body) throw new Error();
      const total = Number(r.headers.get("Content-Length")) || 0;
      const parts: Uint8Array<ArrayBuffer>[] = [];
      let n = 0;
      const reader = r.body.getReader();
      for (;;) {
        const chunk = await reader.read();
        if (chunk.done) break;
        parts.push(chunk.value);
        n += chunk.value.length;
        if (total) done = n / total;
      }
      const type = r.headers.get("Content-Type")?.split(";")[0] ?? "";
      file = new File(parts, name(type), { type });
      await share();
    } catch {
      if (!abort.signal.aborted) error = tr("Non sono riuscito a scaricare l'originale dal PC.");
    }
  }

  async function share() {
    if (!file) return;
    try {
      await navigator.share({ files: [file] });
      onclose();
    } catch (e) {
      const n = (e as Error).name;
      if (n === "AbortError") onclose();
      // NotAllowedError: è passato troppo tempo dal tocco, resta il pulsante
      else if (n !== "NotAllowedError") error = tr("Il telefono non accetta questo file. Prova a scaricarlo.");
    }
  }

  onMount(() => {
    if (canShare) download();
  });
</script>

<Sheet title={tr("Salva sul telefono")} {onclose}>
  {#if canShare}
    {#if error}
      <p role="alert">{error}</p>
      <button class="wide" onclick={download}>{tr("Riprova")}</button>
      <a class="wide soft" href="/foto/scarica/{a.id}" download>{tr("Scarica il file")}</a>
    {:else if file}
      <p>{video
        ? tr("Il video è pronto: nel prossimo pannello scegli “Salva video”.")
        : tr("La foto è pronta: nel prossimo pannello scegli “Salva immagine”.")}</p>
      <button class="wide" onclick={share}><Icon name="export" size={20} />{tr("Continua")}</button>
    {:else}
      <p role="status">{tr("Scarico l'originale dal PC…")} {done ? `${Math.round(done * 100)}%` : ""}</p>
      <progress value={done || undefined} aria-label={tr("Avanzamento")}></progress>
    {/if}
  {:else if video}
    <ol>
      <li>{tr("Tocca il pulsante e conferma “Scarica”.")}</li>
      <li>{tr("Apri il file dai download del browser.")}</li>
      <li>{tr("Su iPhone, tocca Condividi e scegli “Salva video”.")}</li>
    </ol>
    <a class="wide" href="/foto/scarica/{a.id}" download><Icon name="import" size={20} />{tr("Scarica il video")}</a>
  {:else}
    <p>{tr("Tieni premuto sulla foto e scegli “Salva in Foto” (iPhone) o “Scarica immagine” (Android).")}</p>
    <div class="photo" class:loaded>
      <img
        {src}
        alt={tr("Originale da salvare")}
        onload={() => (loaded = true)}
        onerror={() => {
          // formato che Safari non mostra (RAW, HEIC sui modelli vecchi): resta la versione JPEG
          if (reduced) return (error = tr("Il PC non ha potuto inviare questa foto."));
          reduced = true;
          src = previewUrl(a);
        }}
      />
    </div>
    {#if error}<p role="alert">{error}</p>
    {:else if reduced}<p>{tr("Questa è una versione JPEG ridotta: il browser non mostra il formato originale.")}</p>{/if}
    <a class="wide soft" href="/foto/scarica/{a.id}" download>{tr("Scarica l'originale sul telefono")}</a>
  {/if}
</Sheet>

<style>
  p {
    margin: 0 0 14px;
    color: var(--text-2);
  }
  ol {
    margin: 0 0 18px;
    padding-left: 22px;
    color: var(--text-2);
    line-height: 1.6;
  }
  .wide + .wide {
    margin-top: 10px;
  }
  progress {
    width: 100%;
    accent-color: var(--accent);
  }
  .photo {
    display: grid;
    place-items: center;
    min-height: 200px;
    margin-bottom: 14px;
    border-radius: 12px;
    overflow: hidden;
    background: var(--tile);
  }
  .photo.loaded {
    background: none;
  }
  img {
    display: block;
    max-width: 100%;
    max-height: 50dvh;
    -webkit-touch-callout: default;
    -webkit-user-select: auto;
    user-select: auto;
  }
</style>
