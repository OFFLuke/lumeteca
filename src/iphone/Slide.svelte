<script lang="ts">
  // Una foto o un video del visore. Sotto c'è la miniatura, sopra arriva l'anteprima grande.
  import { onMount, tick } from "svelte";
  import { originalUrl, previewUrl, thumbUrl, type Asset } from "../lib/api";
  import Icon from "../components/Icon.svelte";
  import { tr } from "../lib/i18n";

  let { a, active, playing = $bindable(false) }: { a: Asset; active: boolean; playing?: boolean } = $props();

  let big = $state(false);
  let loaded = $state(false);
  let missing = $state(false);
  let failed = $state(false);
  let started = $state(false);
  let video = $state<HTMLVideoElement>();

  // scorrendo in fretta col carosello le anteprime grandi non partono nemmeno
  onMount(() => {
    const t = setTimeout(() => (big = true), 140);
    return () => clearTimeout(t);
  });

  $effect(() => {
    if (!active) started = false;
  });
  $effect(() => {
    if (active) playing = started && !failed;
  });

  async function play() {
    failed = false;
    started = true;
    await tick();
    video?.play().catch(() => {}); // se Safari non parte da solo restano i suoi comandi
  }
  /** Safari tiene occupato il decoder finché il video ha una sorgente. */
  const release = (el: HTMLVideoElement) => ({
    destroy() {
      el.pause();
      el.removeAttribute("src");
      el.load();
    },
  });
</script>

{#if started && !failed}
  <!-- svelte-ignore a11y_media_has_caption -->
  <video
    bind:this={video}
    use:release
    src={originalUrl(a.id)}
    poster={previewUrl(a)}
    controls
    playsinline
    preload="metadata"
    onerror={() => (failed = true)}
  ></video>
{:else}
  {#if !loaded}<img src={thumbUrl(a, 512)} alt="" draggable="false" />{/if}
  {#if big && !missing}
    <img
      src={previewUrl(a)}
      alt={a.k ? tr("Fotogramma del video") : tr("Foto")}
      class:wait={!loaded}
      draggable="false"
      decoding="async"
      onload={() => (loaded = true)}
      onerror={() => (missing = true)}
    />
  {/if}
  {#if failed}
    <div class="note">
      <p>{tr("Il telefono non riproduce questo formato.")}</p>
      <a class="wide" href="/foto/scarica/{a.id}" download>{tr("Scarica il video")}</a>
    </div>
  {:else if a.k}
    <button class="play" aria-label={tr("Riproduci il video")} onclick={play}><Icon name="play" size={34} fill /></button>
  {/if}
{/if}

<style>
  img,
  video {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  video {
    /* i comandi di Safari non devono finire sotto le barre */
    top: calc(var(--safe-t) + 56px);
    height: calc(100% - var(--safe-t) - var(--safe-b) - 176px);
  }
  .wait {
    opacity: 0;
  }
  .play {
    position: absolute;
    top: 50%;
    left: 50%;
    width: 76px;
    height: 76px;
    margin: -38px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    color: #fff;
    background: rgba(0, 0, 0, 0.5);
    -webkit-backdrop-filter: blur(12px);
    backdrop-filter: blur(12px);
  }
  .note {
    position: absolute;
    top: 50%;
    left: 50%;
    width: 280px;
    transform: translate(-50%, -50%);
    padding: 18px;
    border-radius: 16px;
    text-align: center;
    background: var(--bg);
  }
  .note p {
    margin: 0 0 14px;
  }
</style>
