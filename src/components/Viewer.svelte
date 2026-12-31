<script lang="ts">
  // Visualizzatore a tutto schermo: zoom, spostamento, video, pannello Info.
  import { api, editUrl, F, faceUrl, NO_EDITS, originalUrl, previewUrl, thumbUrl, type Asset, type AssetDetail, type AssetFace } from "../lib/api";
  import { copyFiles, fail, purge, restore, run, setFavorites, setHidden, trash } from "../lib/actions";
  import { refreshDocs } from "../lib/docs.svelte";
  import { openPerson, setFaceName, setFacePerson } from "../lib/people";
  import { bytes, dayLabel, duration, timeLabel } from "../lib/format";
  import { focusPhoto, placeOf } from "../lib/places";
  import { app, saveFlag } from "../lib/state.svelte";
  import { onDestroy, untrack } from "svelte";
  import Filmstrip from "./Filmstrip.svelte";
  import Icon from "./Icon.svelte";
  import { locale, num, tr, trError } from "../lib/i18n";

  // stessa numerazione di `SRC_*` in src-tauri/src/meta.rs
  const DATE_SRC: Record<number, string> = {
    0: tr("Data del file: nessuna data di scatto nei metadati"),
    1: tr("Data di scatto dai metadati EXIF"),
    2: tr("Data di registrazione dai metadati del video"),
    3: tr("Data di scatto dai metadati XMP"),
    4: tr("Data ricavata dal nome del file"),
    5: tr("Data di modifica registrata nell'EXIF (manca quella di scatto)"),
    6: tr("Data impostata da te (il file originale non è stato modificato)"),
  };

  let { list, index = $bindable() }: { list: Asset[]; index: number } = $props();

  // `list` è un'istantanea: dopo una modifica app.assets contiene oggetti nuovi con gli stessi id
  const byId = $derived.by(() => {
    const all = app.assets;
    return untrack(() => new Map(all.map((a) => [a.id, a])));
  });
  const asset = $derived(byId.get(list[index].id) ?? list[index]);
  /** id della foto aperta adesso, da usare dopo un'attesa (il visore può essere chiuso) */
  const currentId = () => app.viewer?.list[app.viewer.index]?.id;

  $effect.pre(() => {
    byId;
    untrack(syncList);
  });
  /** Porta nella lista gli oggetti nuovi e toglie gli elementi spariti dalla libreria. */
  function syncList() {
    if (list.every((a) => byId.get(a.id) === a)) return;
    replaceList((a) => byId.get(a.id));
  }
  /** Toglie una foto dalla lista: resta aperta quella vicina. */
  function drop(id: number) {
    if (app.viewer) replaceList((a) => (a.id === id ? undefined : a));
  }
  function replaceList(f: (a: Asset) => Asset | undefined) {
    const next: Asset[] = [];
    let i = index;
    list.forEach((a, n) => {
      const b = f(a);
      if (b) next.push(b);
      else if (n < index) i--;
    });
    if (!next.length) return close();
    app.viewer = { list: next, index: Math.min(i, next.length - 1) };
  }

  let detail = $state<AssetDetail | null>(null);
  let showInfo = $state(false);
  let previewLoaded = $state(false);
  let previewFailed = $state(false);

  // persone nella foto
  let faces = $state<AssetFace[]>([]);
  let hoverFace = $state<number | null>(null);
  let menuFace = $state<number | null>(null);
  let naming = $state<number | null>(null);
  let nameDraft = $state("");
  // rettangolo occupato dall'immagine dentro la cornice (object-fit: contain)
  let frameW = $state(0);
  let frameH = $state(0);
  let natW = $state(0);
  let natH = $state(0);
  const imgBox = $derived.by(() => {
    if (!frameW || !frameH || !natW || !natH) return null;
    const k = Math.min(frameW / natW, frameH / natH);
    const w = natW * k, h = natH * k;
    return { left: (frameW - w) / 2, top: (frameH - h) / 2, w, h };
  });
  const namedPersons = $derived(app.persons.filter((p) => p.name));
  const visible = (id: number | null) => id != null && app.persons.some((p) => p.id === id);

  async function loadFaces(id: number) {
    try {
      const f = await api.assetFaces(id);
      if (currentId() === id) faces = f;
    } catch {
      faces = [];
    }
  }
  async function notThisPerson(f: AssetFace) {
    menuFace = null;
    await setFacePerson(f.id, null);
    loadFaces(asset.id);
  }
  async function assignName(f: AssetFace) {
    const n = nameDraft;
    naming = null;
    menuFace = null;
    if (!n.trim()) return;
    await setFaceName(f.id, n);
    loadFaces(asset.id);
  }
  function showPerson(id: number) {
    app.viewer = null;
    app.section = "people";
    openPerson(id);
  }
  function focusInput(el: HTMLInputElement) {
    el.focus();
  }

  // --- azioni della barra

  const trashed = $derived(!!(asset.f & F.TRASHED));
  const isHidden = $derived(!!(asset.f & F.HIDDEN));
  const edited = $derived(asset.k === 0 && !!(asset.f & F.EDITED));
  const canEdit = $derived(asset.k === 0 && !(asset.f & (F.CLOUD | F.TRASHED)));

  /** Azione che toglie la foto dalla vista: se è riuscita (cambia il flag) si passa alla vicina. */
  let busy = false;
  async function leave(action: (ids: number[]) => Promise<void>, flag: number) {
    if (busy) return;
    busy = true;
    const a = asset;
    const before = a.f & flag;
    try {
      await action([a.id]);
      if ((a.f & flag) !== before) drop(a.id);
    } finally {
      busy = false;
    }
  }
  function remove() {
    if (trashed) purge([asset.id]);
    else leave(trash, F.TRASHED);
  }

  const MENU: { label: string; icon: string; run: () => void }[] = [
    { label: tr("Esporta…"), icon: "export", run: () => { app.dialog = { kind: "export", ids: [asset.id] }; } },
    { label: tr("Copia"), icon: "copy", run: () => copyFiles([asset.id]) },
    { label: tr("Aggiungi ad album…"), icon: "album", run: () => { app.dialog = { kind: "add-to-album", ids: [asset.id] }; } },
    { label: tr("Presentazione da qui"), icon: "play", run: () => { app.slideshow = { list, index }; } },
    { label: tr("Mostra in Esplora file"), icon: "folder", run: () => run(() => api.reveal(asset.id)) },
  ];
  let menuOpen = $state(false);
  let menuBox: HTMLDivElement;
  let moreBtn: HTMLButtonElement;
  function closeMenu() {
    menuOpen = false;
    moreBtn.focus();
  }
  function menuKey(e: KeyboardEvent) {
    const items = [...menuBox.querySelectorAll<HTMLElement>("[role=menuitem]")];
    const at = items.indexOf(document.activeElement as HTMLElement);
    if (e.key === "Escape" || e.key === "Tab") closeMenu();
    else if (e.key === "ArrowDown") items[(at + 1) % items.length].focus();
    else if (e.key === "ArrowUp") items[(at - 1 + items.length) % items.length].focus();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
  function focusFirst(el: HTMLElement) {
    el.querySelector<HTMLElement>("[role=menuitem]")?.focus();
  }

  let strip = $state(stripFlag());
  function stripFlag() {
    try {
      return localStorage.getItem("foto.filmstrip") !== "0";
    } catch {
      return true;
    }
  }
  function toggleStrip() {
    strip = !strip;
    saveFlag("foto.filmstrip", strip);
  }

  // "vedi originale": si carica al primo uso e si vede solo finché il pulsante è premuto
  let origWanted = $state(false);
  let origLoaded = $state(false);
  let peek = $state(false);
  const showOrig = $derived(peek && origLoaded);
  function peekKey(e: KeyboardEvent) {
    if (e.key !== " " && e.key !== "Enter") return;
    e.preventDefault();
    origWanted = true;
    peek = e.type === "keydown";
  }

  // --- titolo, didascalia e parole chiave

  let text = $state<{ id: number; title: string; caption: string; words: string[] } | null>(null);
  let word = $state("");
  let textDirty = false;

  function addWord() {
    const known = new Set(text!.words.map((w) => w.toLowerCase()));
    for (const w of word.split(",").map((x) => x.trim())) {
      if (!w || known.has(w.toLowerCase())) continue;
      known.add(w.toLowerCase());
      text!.words.push(w);
      textDirty = true;
    }
    word = "";
    saveText();
  }
  async function saveText() {
    if (!text || !textDirty) return;
    textDirty = false;
    const t = $state.snapshot(text);
    if (await run(() => api.setText(t.id, t.title, t.caption, t.words))) refreshDocs().catch(fail);
    else if (text?.id === t.id) textDirty = true;
  }
  function wordKey(e: KeyboardEvent) {
    if (e.key === "Enter" || e.key === ",") {
      e.preventDefault();
      addWord();
    } else if (e.key === "Backspace" && !word && text!.words.length) {
      text!.words.pop();
      textDirty = true;
      saveText();
    }
  }
  /** Prima di cambiare foto o chiudere: salva quello che si stava scrivendo. */
  function flushText() {
    if (text && word.trim()) addWord();
    else saveText();
  }

  async function copyOcr() {
    if (await run(() => navigator.clipboard.writeText(detail!.ocr!))) app.toast = { text: tr("Testo copiato") };
  }

  const place = $derived(detail && detail.lat !== null && detail.lon !== null ? placeOf(detail.lat, detail.lon) : null);
  function showOnMap() {
    focusPhoto.id = asset.id;
    app.viewer = null;
    app.section = "places";
  }

  // modifica della data (ora locale dello scatto codificata come UTC, come asset.t)
  const noDate = $derived(!!(asset?.f & F.NODATE));
  let editingDate = $state(false);
  let dateValue = $state("");
  let dateError = $state("");
  const toInput = (t: number) => new Date(t * 1000).toISOString().slice(0, 16);
  const nowInput = toInput(Math.floor(Date.now() / 1000) - new Date().getTimezoneOffset() * 60);

  function startEditDate() {
    // per gli elementi senza data proponiamo comunque la data del file come punto di partenza
    dateValue = toInput(asset.t);
    dateError = "";
    editingDate = true;
  }

  async function saveDate() {
    const t = Date.parse(dateValue + ":00Z") / 1000;
    if (!Number.isFinite(t)) {
      dateError = tr("Inserisci una data e un'ora");
      return;
    }
    const a = asset;
    const wasNoDate = noDate;
    try {
      await api.setDate(a.id, t);
    } catch (e) {
      dateError = trError(e);
      return;
    }
    a.t = t;
    a.f &= ~F.NODATE;
    // rimette la foto al suo posto nella cronologia
    app.assets.sort((x, y) => x.t - y.t || x.id - y.id);
    // intanto si può essere passati a un'altra foto, o aver chiuso
    if (currentId() !== a.id) return;
    if (detail) {
      detail.taken = t;
      detail.taken_src = 6;
    }
    editingDate = false;
    // in "Senza data" si passa subito alla prossima da sistemare
    if (wasNoDate && app.section === "nodate" && index < list.length - 1) go(1);
  }

  // zoom / pan
  let scale = $state(1);
  let tx = $state(0);
  let ty = $state(0);
  let stage: HTMLDivElement;
  let drag: { x: number; y: number; tx: number; ty: number } | null = null;

  // Scorrendo in fretta (freccia tenuta premuta, striscia trascinata) si mostrano solo le
  // miniature, una alla volta: dettagli, volti e anteprime si caricano quando ci si ferma.
  let skim = $state(false);
  let skimSrc = $state("");
  let skimWant = "";
  let skimBusy = false;
  let lastStep = 0;
  let skimTimer = 0;
  let shownId = 0;
  const key = $derived(`${asset.id}|${asset.v}`);

  $effect.pre(() => {
    key;
    untrack(() => {
      const same = shownId === asset.id;
      shownId = asset.id;
      previewLoaded = previewFailed = origWanted = origLoaded = peek = false;
      natW = natH = 0;
      scale = 1;
      tx = ty = 0;
      // stessa foto appena modificata: resta com'è quello che si stava scrivendo
      if (same) return load(false);
      flushText();
      detail = null;
      text = null;
      textDirty = false;
      editingDate = false;
      faces = [];
      hoverFace = menuFace = naming = null;
      const now = performance.now();
      const fast = now - lastStep < 130;
      lastStep = now;
      clearTimeout(skimTimer);
      if (!fast) {
        skim = false;
        return load(true);
      }
      skimWant = thumbUrl(asset, 256);
      if (!skim) skimBusy = false;
      skim = true;
      if (!skimBusy) nextSkim();
      skimTimer = window.setTimeout(() => {
        skim = false;
        load(true);
      }, 140);
    });
  });
  onDestroy(() => {
    clearTimeout(skimTimer);
    flushText();
  });

  /** La miniatura successiva parte solo quando è arrivata la precedente. */
  function nextSkim() {
    skimBusy = skimSrc !== skimWant;
    skimSrc = skimWant;
  }

  function load(fresh: boolean) {
    const a = asset;
    if (a.k === 0) loadFaces(a.id);
    if (fresh && a.f & F.NODATE) {
      showInfo = true;
      startEditDate();
    }
    api.assetDetail(a.id).then((d) => {
      if (currentId() !== d.id) return;
      detail = d;
      if (!textDirty)
        text = { id: d.id, title: d.title ?? "", caption: d.caption ?? "", words: d.keywords ? d.keywords.split(",") : [] };
    }, fail);
    // precarica le foto vicine per uno scorrimento istantaneo
    for (const n of [list[index + 1], list[index - 1]]) {
      if (n && n.k === 0) new Image().src = previewUrl(n);
    }
  }

  // sotto la presentazione o l'editor il video non deve continuare
  let video = $state<HTMLVideoElement>();
  $effect(() => {
    if (app.slideshow || app.editing) video?.pause();
  });

  function close() {
    app.viewer = null;
  }
  function go(delta: number) {
    const n = index + delta;
    if (n >= 0 && n < list.length) index = n;
  }

  async function toggleFavorite() {
    await setFavorites([asset.id], !(asset.f & F.FAV));
  }

  function zoomAt(clientX: number, clientY: number, next: number) {
    const r = stage.getBoundingClientRect();
    const px = clientX - r.left - r.width / 2;
    const py = clientY - r.top - r.height / 2;
    next = Math.min(8, Math.max(1, next));
    const k = next / scale;
    tx = px - (px - tx) * k;
    ty = py - (py - ty) * k;
    scale = next;
    if (scale === 1) { tx = 0; ty = 0; }
  }

  function onWheel(e: WheelEvent) {
    if (asset.k !== 0) return;
    e.preventDefault();
    zoomAt(e.clientX, e.clientY, scale * Math.exp(-e.deltaY * 0.0018));
  }
  function onDblClick(e: MouseEvent) {
    if (asset.k !== 0) return;
    zoomAt(e.clientX, e.clientY, scale > 1 ? 1 : 2.5);
  }

  function onPointerDown(e: PointerEvent) {
    if (e.button !== 0) return;
    if (scale > 1) {
      drag = { x: e.clientX, y: e.clientY, tx, ty };
      stage.setPointerCapture(e.pointerId);
    }
  }
  function onPointerMove(e: PointerEvent) {
    if (!drag) return;
    tx = drag.tx + e.clientX - drag.x;
    ty = drag.ty + e.clientY - drag.y;
  }
  function onPointerUp() {
    drag = null;
  }

  // Ascolta in fase di cattura: così vede dialoghi e menu ancora aperti anche quando
  // è proprio questo tasto a chiuderli, e i tasti usati qui non arrivano alla griglia sotto.
  function onKey(e: KeyboardEvent) {
    if (app.editing || app.dialog || app.menu || app.slideshow || menuOpen) return;
    const el = e.target as HTMLElement;
    // mentre si scrive i tasti non devono cambiare foto o chiudere
    if (el instanceof HTMLInputElement && el.type === "datetime-local") {
      if (e.key === "Enter") saveDate();
      else if (e.key === "Escape") editingDate = false;
      return;
    }
    if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement) return;
    if (e.altKey || e.metaKey) return;
    const k = e.key.toLowerCase();
    if (e.ctrlKey) {
      // con del testo selezionato nel pannello Info si copia quello
      if (k !== "c" || e.repeat || getSelection()?.toString()) return;
      copyFiles([asset.id]);
    } else if (k === "escape") close();
    else if (k === "arrowright") go(1);
    else if (k === "arrowleft") go(-1);
    else if (k === " ") {
      // su un comando raggiunto col Tab, Spazio aziona quel comando
      if (el.matches("button:focus-visible, summary")) return;
      if (!e.repeat) space();
    } else if (e.repeat) return;
    else if (k === "delete") remove();
    else if (k === "e" && canEdit) app.editing = asset;
    else if (k === "i") showInfo = !showInfo;
    else if (k === ".") toggleFavorite();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
  function space() {
    if (asset.k === 0) close();
    else if (video?.paused) video.play().catch(() => {});
    else video?.pause();
  }

  const camera = $derived(
    detail ? [detail.make, detail.model].filter(Boolean).join(" ").replace(/^Apple Apple/, "Apple") : "",
  );
  const shot = $derived.by(() => {
    if (!detail) return [] as string[];
    const out: string[] = [];
    if (detail.iso) out.push(`ISO ${detail.iso}`);
    if (detail.focal35 || detail.focal) out.push(`${detail.focal35 ?? Math.round(detail.focal!)} mm`);
    if (detail.fnumber) out.push(`ƒ${num(detail.fnumber, 1)}`);
    if (detail.exposure) out.push(`${detail.exposure} s`);
    return out;
  });

  // Tipi multimediali per badge
  const mediaTypes = $derived.by(() => {
    if (!detail) return [] as string[];
    const out: string[] = [];
    if (detail.portrait) out.push(tr("Ritratto"));
    if (detail.long_exposure) out.push(tr("Lunga esposizione"));
    if (detail.timelapse) out.push(tr("Time-lapse"));
    if (detail.slow_motion) out.push(tr("Slow motion"));
    if (detail.cinematic) out.push(tr("Cinema"));
    if (detail.burst) out.push(tr("Sequenza"));
    if (detail.screen_recording) out.push(tr("Registrazione schermo"));
    if (detail.raw) out.push("RAW");
    if (detail.dual_camera) out.push(tr("Acquisizione doppia"));
    return out;
  });
</script>

<svelte:window
  onkeydowncapture={onKey}
  onpointerdowncapture={(e) => menuOpen && !menuBox.contains(e.target as Node) && (menuOpen = false)}
  onblur={() => (peek = false)}
/>

<div class="viewer" role="dialog" aria-modal="true" aria-label={tr("Visore")}>
  <header>
    <button class="icon-btn" title={tr("Chiudi (Esc)")} aria-label={tr("Chiudi")} onclick={close}><Icon name="close" /></button>
    <div class="title">
      {#if noDate}
        <strong>{tr("Senza data")}</strong>
        <span>{asset.k === 1 ? tr("Video senza data di scatto") : tr("Foto senza data di scatto")}</span>
      {:else}
        <strong>{dayLabel(asset.t)}</strong>
        <span>{timeLabel(asset.t)}</span>
      {/if}
    </div>
    {#if faces.some((f) => f.name)}
      <button class="who" title={tr("Persone nella foto")} aria-label={tr("Persone nella foto")} onclick={() => (showInfo = true)}>
        {#each faces.filter((f) => f.name).slice(0, 4) as f (f.id)}
          <img src={faceUrl(f.id)} alt={f.name} />
        {/each}
      </button>
    {/if}
    {#if edited && !(asset.f & F.CLOUD)}
      <button
        class="icon-btn"
        class:on={peek}
        title={tr("Tieni premuto per vedere l'originale")}
        aria-label={tr("Tieni premuto per vedere l'originale")}
        aria-pressed={peek}
        onpointerdown={(e) => e.button === 0 && (peek = origWanted = true)}
        onpointerup={() => (peek = false)}
        onpointerleave={() => (peek = false)}
        onpointercancel={() => (peek = false)}
        onkeydown={peekKey}
        onkeyup={peekKey}
        onblur={() => (peek = false)}
      >
        <Icon name="eye" />
      </button>
    {/if}
    {#if canEdit}
      <button class="btn edit" title={tr("Modifica (E)")} onclick={() => (app.editing = asset)}><Icon name="edit" size={15} /> {tr("Modifica")}</button>
    {/if}
    <button
      class="icon-btn heart"
      class:on={!!(asset.f & F.FAV)}
      title={tr("Preferito (.)")}
      aria-label={tr("Preferito")}
      aria-pressed={!!(asset.f & F.FAV)}
      onclick={toggleFavorite}
    >
      <Icon name="heart" fill={!!(asset.f & F.FAV)} />
    </button>
    <button class="icon-btn" class:on={showInfo} title={tr("Info (I)")} aria-label={tr("Info")} aria-pressed={showInfo} onclick={() => (showInfo = !showInfo)}>
      <Icon name="info" />
    </button>
    {#if trashed}
      <button class="icon-btn" title={tr("Recupera")} aria-label={tr("Recupera")} onclick={() => leave(restore, F.TRASHED)}><Icon name="restore" /></button>
      <button class="icon-btn" title={tr("Elimina definitivamente (Canc)")} aria-label={tr("Elimina definitivamente")} onclick={remove}>
        <Icon name="trash" />
      </button>
    {:else}
      <button
        class="icon-btn"
        title={isHidden ? tr("Mostra di nuovo in Libreria") : tr("Nascondi")}
        aria-label={isHidden ? tr("Mostra di nuovo in Libreria") : tr("Nascondi")}
        onclick={() => {
          const on = !isHidden;
          leave((ids) => setHidden(ids, on), F.HIDDEN);
        }}
      >
        <Icon name={isHidden ? "library" : "hide"} />
      </button>
      <button class="icon-btn" title={tr("Elimina (Canc)")} aria-label={tr("Elimina")} onclick={remove}><Icon name="trash" /></button>
    {/if}
    <button
      class="icon-btn"
      class:on={strip}
      title={strip ? tr("Nascondi la striscia di miniature") : tr("Mostra la striscia di miniature")}
      aria-label={tr("Striscia di miniature")}
      aria-pressed={strip}
      onclick={toggleStrip}
    >
      <Icon name="filmstrip" />
    </button>
    <div class="more" bind:this={menuBox}>
      <button
        class="icon-btn"
        bind:this={moreBtn}
        title={tr("Altro")}
        aria-label={tr("Altro")}
        aria-haspopup="menu"
        aria-expanded={menuOpen}
        onclick={() => (menuOpen = !menuOpen)}
      >
        <Icon name="more" />
      </button>
      {#if menuOpen}
        <div class="menu" role="menu" tabindex="-1" onkeydown={menuKey} use:focusFirst>
          {#each MENU as m (m.label)}
            <button
              role="menuitem"
              tabindex="-1"
              onclick={() => {
                closeMenu();
                m.run();
              }}><Icon name={m.icon} size={16} /> {m.label}</button
            >
          {/each}
        </div>
      {/if}
    </div>
  </header>

  <div class="body">
    <div
      class="stage"
      bind:this={stage}
      onwheel={onWheel}
      ondblclick={onDblClick}
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onpointerleave={onPointerUp}
      role="presentation"
      class:grab={scale > 1}
    >
      {#if skim || (asset.k === 0 && !natW && skimSrc === thumbUrl(asset, 256))}
        <img class="skim" src={skimSrc} alt="" draggable="false" onload={nextSkim} onerror={nextSkim} />
      {/if}
      {#if !skim}{#key key}
        {#if asset.k === 1}
          {#if asset.f & F.CLOUD}
            <div class="cloud"><Icon name="cloud" size={48} /><p>{tr("Questo video è solo su iCloud.")}</p></div>
          {:else}
            <!-- svelte-ignore a11y_media_has_caption -->
            <video bind:this={video} class="clip" src={originalUrl(asset.id)} poster={thumbUrl(asset, 512)} controls autoplay></video>
          {/if}
        {:else}
          <div
            class="frame"
            class:orig={showOrig}
            style:transform="translate({tx}px, {ty}px) scale({scale})"
            bind:clientWidth={frameW}
            bind:clientHeight={frameH}
          >
            <img
              class="low"
              src={thumbUrl(asset, 512)}
              alt=""
              draggable="false"
              onload={(e) => {
                natW = (e.currentTarget as HTMLImageElement).naturalWidth;
                natH = (e.currentTarget as HTMLImageElement).naturalHeight;
              }}
            />
            {#if !previewFailed}
              <img
                class="full"
                class:loaded={previewLoaded}
                src={previewUrl(asset)}
                alt=""
                draggable="false"
                onload={() => (previewLoaded = true)}
                onerror={() => (previewFailed = true)}
              />
            {/if}
            {#if origWanted}
              <img class="original" src={editUrl(asset.id, NO_EDITS)} alt="" draggable="false" onload={() => (origLoaded = true)} />
            {/if}
            <!-- i riquadri valgono per l'originale: dopo un ritaglio o una rotazione sarebbero fuori posto -->
            {#if imgBox && !edited}
              {#each faces as f (f.id)}
                {#if hoverFace === f.id || menuFace === f.id}
                  <div
                    class="face-box"
                    style:left="{imgBox.left + f.x * imgBox.w}px"
                    style:top="{imgBox.top + f.y * imgBox.h}px"
                    style:width="{f.w * imgBox.w}px"
                    style:height="{f.h * imgBox.h}px"
                  >
                    <span>{f.name ?? tr("Senza nome")}</span>
                  </div>
                {/if}
              {/each}
            {/if}
          </div>
          {#if previewFailed && asset.f & F.CLOUD}
            <div class="cloud-note"><Icon name="cloud" size={16} /> {tr("Solo su iCloud: originale non scaricato")}</div>
          {/if}
        {/if}
      {/key}{/if}

      {#if index > 0}
        <button class="nav prev" onclick={() => go(-1)} aria-label={tr("Precedente")}><Icon name="left" size={22} /></button>
      {/if}
      {#if index < list.length - 1}
        <button class="nav next" onclick={() => go(1)} aria-label={tr("Successiva")}><Icon name="right" size={22} /></button>
      {/if}
    </div>

    {#if showInfo}
      <aside>
        {#if detail}
          <h3>{noDate ? tr("Senza data") : `${dayLabel(detail.taken)} · ${timeLabel(detail.taken)}`}</h3>
          {#if text}
            <section class="texts">
              <input
                placeholder={tr("Aggiungi un titolo")}
                aria-label={tr("Titolo")}
                bind:value={text.title}
                oninput={() => (textDirty = true)}
                onchange={saveText}
                onkeydown={(e) => (e.key === "Enter" || e.key === "Escape") && e.currentTarget.blur()}
              />
              <textarea
                rows="2"
                placeholder={tr("Aggiungi una didascalia")}
                aria-label={tr("Didascalia")}
                bind:value={text.caption}
                oninput={() => (textDirty = true)}
                onchange={saveText}
                onkeydown={(e) => e.key === "Escape" && e.currentTarget.blur()}
              ></textarea>
              <div class="words">
                {#each text.words as w, n}
                  <span class="word">
                    {w}
                    <button
                      title={tr("Togli “{0}”", w)}
                      aria-label={tr("Togli “{0}”", w)}
                      onclick={() => {
                        text!.words.splice(n, 1);
                        textDirty = true;
                        saveText();
                      }}><Icon name="close" size={11} /></button
                    >
                  </span>
                {/each}
                <input
                  placeholder={tr("Aggiungi parola chiave")}
                  aria-label={tr("Aggiungi parola chiave")}
                  bind:value={word}
                  onkeydown={(e) => {
                    if (e.key === "Escape") {
                      word = "";
                      e.currentTarget.blur();
                    } else wordKey(e);
                  }}
                  onblur={() => word.trim() && addWord()}
                />
              </div>
            </section>
          {/if}
          {#if faces.length}
            <section class="people">
              <strong>{tr("Persone")}</strong>
              <div class="faces">
                {#each faces as f (f.id)}
                  <div class="pf" class:open={menuFace === f.id}>
                    <button
                      class="pf-btn"
                      onmouseenter={() => (hoverFace = f.id)}
                      onmouseleave={() => (hoverFace = null)}
                      onclick={() => {
                        menuFace = menuFace === f.id ? null : f.id;
                        naming = null;
                      }}
                    >
                      <img src={faceUrl(f.id)} alt="" />
                      <span class:unnamed={!f.name}>{f.name ?? tr("Senza nome")}</span>
                    </button>
                  </div>
                {/each}
              </div>
              {#each faces.filter((f) => f.id === menuFace) as f (f.id)}
                <div class="pf-menu">
                  {#if naming === f.id}
                    <input
                      list="named-persons"
                      placeholder={tr("Nome della persona")}
                      bind:value={nameDraft}
                      onkeydown={(e) => {
                        if (e.key === "Enter") assignName(f);
                        else if (e.key === "Escape") naming = null;
                      }}
                      use:focusInput
                    />
                    <datalist id="named-persons">
                      {#each namedPersons as p (p.id)}<option value={p.name}></option>{/each}
                    </datalist>
                    <div class="row">
                      <button class="btn primary" onclick={() => assignName(f)}>{tr("Salva")}</button>
                      <button class="btn" onclick={() => (naming = null)}>{tr("Annulla")}</button>
                    </div>
                  {:else}
                    {#if visible(f.person)}
                      <button class="btn" onclick={() => showPerson(f.person!)}><Icon name="people" size={15} /> {tr("Mostra tutte le foto")}</button>
                    {/if}
                    <button
                      class="btn"
                      onclick={() => {
                        naming = f.id;
                        nameDraft = "";
                      }}>{f.name ? tr("È un'altra persona…") : tr("Dai un nome…")}</button
                    >
                    {#if f.person != null}
                      <button class="btn danger" onclick={() => notThisPerson(f)}>
                        {f.name ? tr("Non è {0}", f.name) : tr("Non è questa persona")}
                      </button>
                    {/if}
                  {/if}
                </div>
              {/each}
            </section>
          {/if}
          <p class="file">{detail.name}</p>
          <p class="src" class:weak={detail.taken_src === 0 || detail.taken_src === 5} title={tr("Da dove è stata presa la data")}>
            {DATE_SRC[detail.taken_src] ?? ""}
          </p>
          {#if editingDate}
            <section class="date-edit">
              <strong>{noDate ? tr("Quando è stata scattata?") : tr("Modifica data e ora")}</strong>
              <!-- svelte-ignore a11y_autofocus -->
              <input type="datetime-local" bind:value={dateValue} max={nowInput} autofocus />
              {#if noDate}<span class="hint">{tr("Proposta: la data del file. Basta anche solo il giorno giusto.")}</span>{/if}
              {#if dateError}<span class="err">{dateError}</span>{/if}
              <div class="row">
                <button class="btn primary" onclick={saveDate}>{tr("Salva")}</button>
                <button class="btn" onclick={() => (editingDate = false)}>{tr("Annulla")}</button>
              </div>
            </section>
          {:else}
            <button class="btn" onclick={startEditDate}>
              <Icon name="calendar" size={15} /> {noDate ? tr("Imposta data") : tr("Modifica data e ora")}
            </button>
          {/if}
          <section>
            {#if camera}<strong>{camera}</strong>{/if}
            {#if detail.lens}<span>{detail.lens}</span>{/if}
            <span>
              {#if detail.width}{`${num((detail.width * detail.height) / 1e6)} MP · ${detail.width} × ${detail.height} ·`}{/if}
              {bytes(detail.size)}
              {#if detail.kind === 1 && detail.duration} · {duration(detail.duration)}{/if}
            </span>
            {#if shot.length}
              <div class="chips">{#each shot as s}<span>{s}</span>{/each}</div>
            {/if}
            {#if mediaTypes.length}
              <div class="media-types">
                {#each mediaTypes as m}<span class="media-badge">{m}</span>{/each}
              </div>
            {/if}
          </section>
          {#if detail.lat !== null && detail.lon !== null}
            <section>
              <strong>{place ? place.city : tr("Posizione")}</strong>
              {#if place}<span>{place.country}</span>{/if}
              <span>{detail.lat.toFixed(5)}, {detail.lon.toFixed(5)}</span>
              <button class="btn" onclick={showOnMap}><Icon name="map" size={15} /> {tr("Mostra sulla mappa")}</button>
            </section>
          {/if}
          {#if detail.ocr}
            <details class="ocr">
              <summary>{tr("Testo nella foto")}</summary>
              <p>{detail.ocr}</p>
              <button class="btn" onclick={copyOcr}><Icon name="copy" size={15} /> {tr("Copia testo")}</button>
            </details>
          {/if}
          {#if detail.cloud}
            <section class="warn"><Icon name="cloud" size={16} /> {tr("File non ancora scaricato da iCloud")}</section>
          {/if}
          <button class="btn" onclick={() => run(() => api.reveal(asset.id))}><Icon name="folder" size={15} /> {tr("Mostra in Esplora file")}</button>
        {/if}
      </aside>
    {/if}
  </div>
  {#if strip}
    <Filmstrip {list} bind:index />
  {/if}
</div>

<style>
  .viewer {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    animation: appear 0.22s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  @keyframes appear {
    from { opacity: 0; transform: scale(0.97); }
  }
  header {
    height: 52px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 12px;
    border-bottom: 1px solid var(--line);
  }
  .title {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    line-height: 1.2;
  }
  .title strong { font-size: 14px; }
  .title span { font-size: 12px; color: var(--text-2); }
  .heart.on { color: var(--heart); }
  .who { display: flex; padding: 2px 4px; border-radius: 20px; }
  .who img {
    width: 26px; height: 26px; border-radius: 50%; object-fit: cover;
    border: 2px solid var(--bg); margin-left: -8px; background: var(--bg-active);
  }
  .who img:first-child { margin-left: 0; }
  .who:hover { background: var(--bg-hover); }
  .face-box {
    position: absolute;
    border: 2px solid rgba(255, 255, 255, 0.95);
    border-radius: 8px;
    box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.35), 0 2px 10px rgba(0, 0, 0, 0.3);
    pointer-events: none;
  }
  .face-box span {
    position: absolute;
    top: calc(100% + 5px);
    left: 50%;
    transform: translateX(-50%);
    white-space: nowrap;
    padding: 2px 8px;
    border-radius: 6px;
    font-size: 12px;
    font-weight: 600;
    background: rgba(0, 0, 0, 0.6);
    color: white;
  }
  .people .faces { display: flex; flex-wrap: wrap; gap: 8px 6px; margin-top: 4px; }
  .pf-btn {
    display: flex; flex-direction: column; align-items: center; gap: 4px;
    width: 64px; padding: 4px 2px; border-radius: 8px;
  }
  .pf-btn:hover, .pf.open .pf-btn { background: var(--bg-hover); }
  .pf-btn img { width: 48px; height: 48px; border-radius: 50%; object-fit: cover; background: var(--bg-active); }
  .pf.open .pf-btn img { box-shadow: 0 0 0 2px var(--accent); }
  .pf-btn span {
    max-width: 100%; font-size: 11.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
  }
  .pf-btn span.unnamed { color: var(--text-3); }
  .pf-menu { display: flex; flex-direction: column; gap: 6px; margin-top: 8px; }
  .pf-menu input {
    padding: 6px 8px; border: 1px solid var(--line); border-radius: 6px;
    background: var(--bg); color: var(--text); font: inherit; font-size: 13px; outline: none;
  }
  .pf-menu input:focus { border-color: var(--accent); }
  .btn.danger { color: #e5484d; }
  .pf-menu .row { display: flex; gap: 8px; }
  .edit { margin: 0 6px; padding: 4px 12px; }
  .more { position: relative; }
  .menu {
    position: absolute;
    top: calc(100% + 6px);
    right: 0;
    z-index: 10;
    min-width: 220px;
    padding: 5px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--bg);
    box-shadow: var(--shadow);
    outline: none;
  }
  .menu button {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    padding: 6px 10px;
    border-radius: 6px;
    text-align: left;
    white-space: nowrap;
    outline: none;
  }
  .menu button:hover, .menu button:focus { background: var(--accent); color: #fff; }

  .body {
    flex: 1;
    display: flex;
    min-height: 0;
    overflow: hidden;
  }
  .stage {
    position: relative;
    flex: 1;
    /* senza questi il contenuto (video a risoluzione piena) allarga l'area oltre lo schermo */
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    display: grid;
    place-items: center;
    touch-action: none;
  }
  .stage.grab { cursor: grab; }
  .frame {
    position: absolute;
    inset: 12px;
    transform-origin: center;
    transition: transform 0.08s linear;
  }
  .frame img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .skim {
    position: absolute;
    inset: 12px;
    width: calc(100% - 24px);
    height: calc(100% - 24px);
    object-fit: contain;
  }
  .frame .original { visibility: hidden; }
  .orig img { visibility: hidden; }
  .orig .original { visibility: visible; }
  .full { opacity: 0; transition: opacity 0.2s; }
  .full.loaded { opacity: 1; }
  video { outline: none; }
  /* foto e video stanno sempre interi nello spazio disponibile */
  .clip {
    position: absolute;
    inset: 12px;
    width: calc(100% - 24px);
    height: calc(100% - 24px);
    object-fit: contain;
  }
  .nav {
    position: absolute;
    top: 50%;
    transform: translateY(-50%);
    width: 40px;
    height: 40px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--toolbar);
    backdrop-filter: blur(16px);
    opacity: 0;
    transition: opacity 0.15s;
  }
  .stage:hover .nav { opacity: 1; }
  .prev { left: 16px; }
  .next { right: 16px; }
  .cloud, .cloud-note {
    color: var(--text-2);
    text-align: center;
  }
  .cloud-note {
    position: absolute;
    bottom: 18px;
    display: flex;
    gap: 6px;
    align-items: center;
    padding: 6px 12px;
    border-radius: 99px;
    background: var(--toolbar);
    backdrop-filter: blur(16px);
    font-size: 12.5px;
  }

  aside {
    width: 300px;
    flex: none;
    border-left: 1px solid var(--line);
    padding: 18px 18px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
    user-select: text;
  }
  aside h3 { margin: 0; font: 600 16px var(--font-display); }
  .file { margin: -8px 0 0; color: var(--text-2); font-size: 12.5px; word-break: break-all; }
  .src { margin: -10px 0 0; color: var(--text-3); font-size: 11.5px; }
  .src.weak { color: #ff9f0a; }
  aside section {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px;
    border-radius: var(--radius);
    background: var(--bg-elev);
    font-size: 13px;
  }
  aside section span { color: var(--text-2); }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 6px;
    padding-top: 8px;
    border-top: 1px solid var(--line);
  }
  .chips span { color: var(--text); font-size: 12px; }
  .media-types {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 6px;
    padding-top: 8px;
    border-top: 1px solid var(--line);
  }
  .media-badge {
    padding: 2px 8px;
    border-radius: 99px;
    background: var(--accent);
    color: #fff;
    font-size: 11px;
    font-weight: 600;
  }
  .texts input, .texts textarea {
    width: 100%;
    padding: 4px 6px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    outline: none;
    resize: none;
    field-sizing: content;
  }
  .texts > input { font-weight: 600; }
  .texts textarea { max-height: 160px; }
  .texts input:hover, .texts textarea:hover { border-color: var(--line); }
  .texts input:focus, .texts textarea:focus { border-color: var(--accent); background: var(--bg); }
  .words { display: flex; flex-wrap: wrap; gap: 4px; }
  .words input { flex: 1; min-width: 150px; width: auto; }
  aside section .word {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    max-width: 100%;
    padding: 2px 4px 2px 8px;
    border-radius: 99px;
    background: var(--bg-active);
    color: var(--text);
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .word button { display: grid; place-items: center; width: 16px; height: 16px; border-radius: 50%; color: var(--text-2); }
  .word button:hover { background: var(--bg-active); color: var(--text); }
  .ocr { padding: 12px; border-radius: var(--radius); background: var(--bg-elev); font-size: 13px; }
  .ocr summary { font-weight: 600; }
  .ocr p { margin: 8px 0; max-height: 240px; overflow-y: auto; white-space: pre-wrap; overflow-wrap: anywhere; color: var(--text-2); }
  .warn { flex-direction: row !important; align-items: center; color: var(--text-2); }
  aside .btn { align-self: flex-start; }
  .date-edit input {
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    color-scheme: light dark;
  }
  .date-edit .row { display: flex; gap: 8px; margin-top: 4px; }
  .date-edit .hint { font-size: 11.5px; color: var(--text-3); }
  .date-edit .err { font-size: 12px; color: #ff453a; }
</style>
