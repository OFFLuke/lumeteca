<script module lang="ts">
  import type { Edits } from "../lib/api";
  // modifiche copiate: valgono per tutte le foto finché l'app è aperta
  let copied = $state.raw<Partial<Edits> | null>(null);
</script>

<script lang="ts">
  // Schermata di modifica: l'originale non cambia, si salvano solo i parametri.
  // Le anteprime arrivano dal motore Rust, una richiesta alla volta e sempre con l'ultimo stato.
  import { onMount, tick, untrack } from "svelte";
  import { api, editUrl, F, NO_EDITS } from "../lib/api";
  import { reloadAssets } from "../lib/actions";
  import {
    fitRatio, flipEdits, FULL, moveRect, normalize, oriented, relativeMatrix, resizeRect, rotateEdits, sameEdits, type Rect,
  } from "../lib/edits";
  import EditorCrop from "./EditorCrop.svelte";
  import EditorSlider from "./EditorSlider.svelte";
  import Icon from "./Icon.svelte";
  import { num, tr, trError } from "../lib/i18n";

  let { asset, onclose }: { asset: import("../lib/api").Asset; onclose: () => void } = $props();

  type Tab = "adjust" | "filters" | "crop";
  type Tone = Exclude<keyof Edits, "rot" | "flip" | "angle" | "crop" | "filter">;

  const TABS: { id: Tab; label: string; icon: string }[] = [
    { id: "adjust", label: tr("Regola"), icon: "edit" },
    { id: "filters", label: tr("Filtri"), icon: "smart-album" },
    { id: "crop", label: tr("Ritaglia"), icon: "crop" },
  ];
  const GROUPS: { label: string; items: [Tone, string][] }[] = [
    {
      label: tr("Luce"),
      items: [
        ["exposure", tr("Esposizione")], ["brightness", tr("Luminosità")], ["contrast", tr("Contrasto")],
        ["highlights", tr("Alte luci")], ["shadows", tr("Ombre")], ["black", tr("Punto di nero")],
      ],
    },
    {
      label: tr("Colore"),
      items: [["saturation", tr("Saturazione")], ["vibrance", tr("Vividezza")], ["warmth", tr("Calore")], ["tint", tr("Tinta")]],
    },
    { label: tr("Dettagli"), items: [["sharpness", tr("Nitidezza")], ["vignette", tr("Vignettatura")]] },
  ];
  const TONES = GROUPS.flatMap((g) => g.items.map(([key]) => key));
  const FILTERS: [string, string][] = [
    ["", tr("Originale")], ["vivid", tr("Vivido")], ["vivid-warm", tr("Vivido caldo")], ["vivid-cool", tr("Vivido freddo")],
    ["dramatic", tr("Drammatico")], ["dramatic-warm", tr("Drammatico caldo")], ["dramatic-cool", tr("Drammatico freddo")],
    ["mono", tr("Mono")], ["silvertone", tr("Argento")], ["noir", tr("Noir")],
  ];
  /** null = libero, 0 = proporzioni dell'originale */
  const RATIOS: [string, number | null][] = [
    [tr("Libero"), null], [tr("Originale"), 0], [tr("Quadrato"), 1], ["16:9", 16 / 9], ["4:3", 4 / 3], ["3:2", 3 / 2],
  ];

  // la foto non cambia mentre l'editor è aperto
  const { id, k: kind, f: flags } = untrack(() => asset);

  let root: HTMLDivElement;
  let tab = $state<Tab>("adjust");
  let edits = $state.raw<Edits>(NO_EDITS);
  let initial = $state.raw<Edits>(NO_EDITS);
  let past = $state.raw<Edits[]>([]);
  let pos = $state(0);
  let loaded = $state(false);
  let fatal = $state<string | null>(
    kind === 1
      ? tr("I video non si possono modificare.")
      : flags & F.CLOUD
        ? tr("La foto è solo su iCloud: scaricala sul PC per poterla modificare.")
        : null,
  );
  let notice = $state("");
  let comparing = $state(false);
  let saving = $state(false);
  let enhancing = $state(false);
  let asking = $state(false);
  let ratio = $state<number | null>(null);
  let tall = $state(false);
  let straightening = $state(false);

  const dirty = $derived(loaded && !sameEdits(edits, initial));
  const isOriginal = $derived(sameEdits(edits, NO_EDITS));

  // ------------------------------------------------------------------ cronologia

  let lastKey = "";
  let lastTime = 0;

  function change(next: Partial<Edits>) {
    edits = normalize({ ...edits, ...next });
    notice = "";
  }

  /** Registra lo stato attuale; ritocchi ravvicinati con la stessa `key` sono un solo passo. */
  function commit(key = "") {
    if (sameEdits(edits, past[pos])) return;
    const now = performance.now();
    const merge = key !== "" && key === lastKey && now - lastTime < 700 && pos > 0;
    past = [...past.slice(0, merge ? pos : pos + 1), edits];
    pos = past.length - 1;
    lastKey = key;
    lastTime = now;
  }

  function apply(next: Partial<Edits>) {
    change(next);
    commit();
  }

  function step(d: number) {
    const to = pos + d;
    if (!past[to]) return;
    // la rotazione scambia i lati: le proporzioni bloccate la seguono
    if ((past[to].rot - edits.rot) % 2) tall = !tall;
    pos = to;
    edits = past[to];
    lastKey = "";
    notice = "";
  }

  // ------------------------------------------------------------------ anteprime

  interface Frame {
    key: string;
    img: HTMLImageElement;
    edits: Edits;
  }
  let original = $state.raw<Frame | null>(null);
  let frame = $state.raw<Frame | null>(null);
  let thumbs = $state.raw<Record<string, HTMLCanvasElement>>({});

  // in Ritaglia si vede l'immagine intera, il riquadro sta sopra
  const target = $derived<Edits>(tab === "crop" ? { ...edits, crop: null } : edits);

  let busy = false;
  let alive = true;
  const failed = new Set<string>();

  async function load(e: Edits, px?: number): Promise<Frame> {
    const img = new Image();
    img.alt = "";
    img.draggable = false;
    img.src = editUrl(id, e, px);
    await img.decode();
    return { key: JSON.stringify(e), img, edits: e };
  }

  /** Mai più di una richiesta in volo: finita una si riparte dallo stato più recente. */
  async function pump() {
    if (busy) return;
    busy = true;
    while (alive && loaded && !fatal) {
      const e = target;
      const key = JSON.stringify(e);
      const filter = tab === "filters" ? FILTERS.find(([f]) => f && !thumbs[f] && !failed.has(f))?.[0] : undefined;
      if (!original) {
        try {
          original = await load(NO_EDITS);
          thumbs = { "": toThumb(original.img) };
        } catch {
          fatal = tr("Impossibile aprire questa foto per modificarla.");
        }
      } else if (key === original.key) {
        if (frame?.key !== key) frame = original;
        else if (!filter) break;
        else await loadThumb(filter);
      } else if (frame?.key !== key && !failed.has(key)) {
        try {
          frame = await load(e);
        } catch {
          failed.add(key);
          notice = tr("Anteprima non riuscita.");
          frame ??= original;
        }
      } else if (filter) await loadThumb(filter);
      else break;
    }
    busy = false;
  }

  async function loadThumb(filter: string) {
    try {
      const { img } = await load({ ...NO_EDITS, filter }, 480);
      thumbs = { ...thumbs, [filter]: toThumb(img) };
    } catch {
      failed.add(filter);
    }
  }

  $effect(() => {
    target;
    tab;
    if (loaded) untrack(pump);
  });

  /** Miniatura quadrata su una tela piccola, così l'immagine grande si può liberare. */
  function toThumb(img: HTMLImageElement) {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 232;
    const side = Math.min(img.naturalWidth, img.naturalHeight);
    const g = canvas.getContext("2d")!;
    g.imageSmoothingQuality = "high";
    g.drawImage(img, (img.naturalWidth - side) / 2, (img.naturalHeight - side) / 2, side, side, 0, 0, 232, 232);
    return canvas;
  }

  // ------------------------------------------------------------------ disposizione

  const PAD = 28;
  let boxW = $state(0);
  let boxH = $state(0);

  const view = $derived(comparing ? NO_EDITS : edits);
  const shown = $derived(comparing ? original : frame);
  /** parte dell'immagine intera che riempie lo spazio */
  const visible = $derived<Rect>(comparing || tab === "crop" ? FULL : (edits.crop ?? FULL));
  const src = $derived<[number, number]>(original ? [original.img.naturalWidth, original.img.naturalHeight] : [1, 1]);
  const full = $derived(oriented(...src, view.rot));
  const scale = $derived(
    Math.max(0, Math.min((boxW - PAD * 2) / (full[0] * visible.w), (boxH - PAD * 2) / (full[1] * visible.h))),
  );
  const fullW = $derived(full[0] * scale);
  const fullH = $derived(full[1] * scale);

  /** Posa l'anteprima disponibile come se avesse già la geometria attuale. */
  const placed = $derived.by(() => {
    if (!shown) return null;
    const [w, h] = oriented(...src, shown.edits.rot);
    const c = shown.edits.crop ?? FULL;
    const m = relativeMatrix(shown.edits, view, ...src);
    return {
      width: w * scale,
      height: h * scale,
      left: (0.5 - visible.x) * fullW - (w * scale) / 2,
      top: (0.5 - visible.y) * fullH - (h * scale) / 2,
      transform: m ? `matrix(${m.join(",")},0,0)` : "none",
      crop: c,
    };
  });

  /** L'elemento già caricato entra nella pagina com'è: niente seconda richiesta né lampeggi. */
  function mount(node: HTMLElement) {
    return (el: HTMLElement) => {
      el.replaceChildren(node);
    };
  }

  // ------------------------------------------------------------------ azioni

  async function enhance() {
    enhancing = true;
    try {
      const auto = await api.autoEdits(id);
      const next: Partial<Edits> = {};
      for (const t of TONES) next[t] = auto[t];
      if (sameEdits({ ...edits, ...next }, edits)) notice = tr("Nessuna correzione da fare.");
      else apply(next);
    } catch (e) {
      notice = trError(e);
    }
    enhancing = false;
  }

  function copyEdits() {
    copied = { filter: edits.filter };
    for (const t of TONES) copied[t] = edits[t];
    notice = tr("Luce, colore e filtro copiati.");
  }

  function pasteEdits() {
    if (!copied) return;
    apply(copied);
    notice = tr("Modifiche incollate.");
  }

  const rect = $derived(edits.crop ?? FULL);
  /** proporzioni bloccate in coordinate 0..1 */
  const k = $derived.by(() => {
    if (ratio == null) return null;
    const base = ratio || Math.max(...full) / Math.min(...full);
    return ((tall ? 1 / base : base) * full[1]) / full[0];
  });

  function setRatio(r: number | null, portrait = ratio == null ? full[1] > full[0] : tall) {
    ratio = r;
    tall = portrait;
    if (k != null) apply({ crop: fitRatio(rect, k) });
  }

  function rotate(clockwise: boolean) {
    tall = !tall;
    apply(rotateEdits(edits, clockwise));
  }

  async function save() {
    if (saving) return;
    if (!dirty) return onclose();
    asking = false;
    saving = true;
    try {
      await api.saveEdits(id, edits);
      await reloadAssets();
      onclose();
    } catch (e) {
      notice = tr("Modifiche non salvate: {0}", trError(e));
      saving = false;
    }
  }

  function cancel() {
    if (saving) return;
    if (dirty) asking = true;
    else onclose();
  }

  async function keepEditing() {
    asking = false;
    await tick();
    root.focus();
  }

  // ------------------------------------------------------------------ tastiera

  const ARROWS: Record<string, [number, number]> = {
    ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1],
  };

  /** Tab gira solo dentro l'editor. */
  function trapTab(e: KeyboardEvent) {
    const all = [...root.querySelectorAll<HTMLElement>("button:not(:disabled), input:not(:disabled)")].filter(
      (el) => !el.closest("[inert]"),
    );
    if (!all.length) return e.preventDefault();
    const at = all.indexOf(document.activeElement as HTMLElement);
    const edge = e.shiftKey ? 0 : all.length - 1;
    if (at >= 0 && at !== edge) return;
    e.preventDefault();
    all[e.shiftKey ? all.length - 1 : 0].focus();
  }

  function onKey(e: KeyboardEvent) {
    // il visore sotto non deve ricevere nulla
    e.stopImmediatePropagation();
    const el = e.target instanceof HTMLElement ? e.target : root;
    const key = e.key.toLowerCase();
    const ctrl = e.ctrlKey || e.metaKey;
    if (e.key === "Tab") return trapTab(e);
    if (e.key === "Escape") {
      e.preventDefault();
      if (e.repeat) return;
      return asking ? void keepEditing() : cancel();
    }
    if (asking || saving || !loaded || fatal) {
      if (ctrl && "zysrcv".includes(key)) e.preventDefault();
      return;
    }

    let used = true;
    if (ctrl && key === "z") step(e.shiftKey ? 1 : -1);
    else if (ctrl && key === "y") step(1);
    else if (ctrl && key === "s") save();
    else if (ctrl && e.shiftKey && key === "c") copyEdits();
    else if (ctrl && e.shiftKey && key === "v") pasteEdits();
    else if (ctrl && key === "r") rotate(e.shiftKey);
    else if (!ctrl && key === "m") comparing = !!original;
    else if (e.key === " " && "compare" in el.dataset) comparing = !!original;
    // Invio su un pulsante raggiunto con Tab preme quel pulsante
    else if (e.key === "Enter" && !(el instanceof HTMLButtonElement && !("crop" in el.dataset))) {
      if (!e.repeat) save();
    } else if (ARROWS[e.key] && "crop" in el.dataset) {
      const [dx, dy] = ARROWS[e.key].map((v) => v * 0.01);
      change({ crop: e.shiftKey ? resizeRect(rect, dx ? "e" : "s", dx, dy, k) : moveRect(rect, dx, dy) });
      commit("crop-keys");
    } else used = false;
    if (used) e.preventDefault();
  }

  function onKeyUp(e: KeyboardEvent) {
    e.stopImmediatePropagation();
    if (e.key === "m" || e.key === "M" || e.key === " ") comparing = false;
  }

  onMount(() => {
    // in cattura: prima di qualsiasi altro ascoltatore della pagina
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("keyup", onKeyUp, true);
    const before = document.activeElement;
    root.focus();
    if (!fatal)
      api.getEdits(id).then(
        (e) => {
          edits = initial = normalize(e);
          past = [edits];
          loaded = true;
        },
        (e) => (fatal = trError(e)),
      );
    return () => {
      alive = false;
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("keyup", onKeyUp, true);
      if (before instanceof HTMLElement) before.focus();
    };
  });
</script>

<svelte:window onblur={() => (comparing = false)} />

<div
  class="editor"
  role="dialog"
  aria-modal="true"
  aria-label={tr("Modifica foto")}
  tabindex="-1"
  bind:this={root}
  onmousedown={(e) => {
    // col mouse i pulsanti non prendono il fuoco: Invio resta "Fine"
    if ((e.target as Element).closest("button") && !asking) e.preventDefault();
  }}
>
  <header inert={asking || saving}>
    <div class="side">
      <button class="btn" title={tr("Annulla (Esc)")} onclick={cancel}>{fatal ? tr("Chiudi") : tr("Annulla")}</button>
      {#if !fatal}
        <button class="icon-btn" title={tr("Annulla l'ultima modifica (Ctrl+Z)")} aria-label={tr("Annulla l'ultima modifica")} disabled={pos === 0} onclick={() => step(-1)}>
          <Icon name="restore" />
        </button>
        <button class="icon-btn mirror" title={tr("Ripeti (Ctrl+Maiusc+Z)")} aria-label={tr("Ripeti|modifica")} disabled={pos >= past.length - 1} onclick={() => step(1)}>
          <Icon name="restore" />
        </button>
        <button
          class="icon-btn"
          class:on={comparing}
          data-compare
          title={tr("Tieni premuto per vedere l'originale (M)")}
          aria-label={tr("Tieni premuto per vedere l'originale")}
          disabled={!original}
          onpointerdown={(e) => {
            e.currentTarget.setPointerCapture(e.pointerId);
            comparing = true;
          }}
          onpointerup={() => (comparing = false)}
          onlostpointercapture={() => (comparing = false)}
        >
          <Icon name="eye" />
        </button>
      {/if}
    </div>
    {#if !fatal}
      <div class="tabs">
        {#each TABS as t (t.id)}
          <button class:on={tab === t.id} aria-pressed={tab === t.id} disabled={!loaded} onclick={() => (tab = t.id)}>
            <Icon name={t.icon} size={15} />{t.label}
          </button>
        {/each}
      </div>
      <div class="side end">
        <button class="icon-btn" title={tr("Copia modifiche (Ctrl+Maiusc+C)")} aria-label={tr("Copia modifiche")} disabled={!loaded} onclick={copyEdits}>
          <Icon name="copy" />
        </button>
        <button class="icon-btn" title={tr("Incolla modifiche (Ctrl+Maiusc+V)")} aria-label={tr("Incolla modifiche")} disabled={!loaded || !copied} onclick={pasteEdits}>
          <Icon name="import" />
        </button>
        <button class="btn" disabled={!loaded || isOriginal} onclick={() => { ratio = null; apply(NO_EDITS); }}>{tr("Ripristina originale")}</button>
        <button class="btn primary" title={tr("Fine (Invio)")} disabled={!loaded} onclick={save}>{saving ? tr("Salvataggio…") : tr("Fine")}</button>
      </div>
    {/if}
  </header>

  {#if fatal}
    <div class="message" role="alert">{fatal}</div>
  {:else}
    <div class="body" inert={asking || saving}>
      <div class="stage" bind:clientWidth={boxW} bind:clientHeight={boxH}>
        {#if shown && placed}
          <div class="picture" class:clip={tab !== "crop"} style:width="{fullW * visible.w}px" style:height="{fullH * visible.h}px">
            <div class="clip-full">
              <div
                class="placed"
                style:width="{placed.width}px"
                style:height="{placed.height}px"
                style:left="{placed.left}px"
                style:top="{placed.top}px"
                style:transform={placed.transform}
              >
                <div
                  class="image"
                  style:left="{placed.crop.x * 100}%"
                  style:top="{placed.crop.y * 100}%"
                  style:width="{placed.crop.w * 100}%"
                  style:height="{placed.crop.h * 100}%"
                  {@attach mount(shown.img)}
                ></div>
              </div>
            </div>
            {#if tab === "crop" && !comparing}
              <EditorCrop
                {rect}
                {k}
                width={fullW}
                height={fullH}
                grid={straightening}
                onchange={(crop) => change({ crop })}
                oncommit={() => commit()}
              />
            {/if}
          </div>
        {:else}
          <p class="message">{tr("Caricamento…")}</p>
        {/if}
        {#if comparing}<span class="badge">{tr("Originale")}</span>{/if}
      </div>

      <aside>
        {#if !loaded}
          <!-- i comandi arrivano con le modifiche salvate -->
        {:else if tab === "adjust"}
          <button class="btn wide" disabled={enhancing} onclick={enhance}>
            <Icon name="wand" size={16} />{enhancing ? tr("Analisi…") : tr("Migliora")}
          </button>
          {#each GROUPS as g (g.label)}
            <section>
              <h2>
                {g.label}
                {#if g.items.some(([key]) => edits[key] !== 0)}
                  <button class="reset" onclick={() => apply(Object.fromEntries(g.items.map(([key]) => [key, 0])))}>{tr("Azzera")}</button>
                {/if}
              </h2>
              {#each g.items as [key, label] (key)}
                <EditorSlider {label} value={edits[key]} oninput={(v) => change({ [key]: v })} oncommit={() => commit(key)} />
              {/each}
            </section>
          {/each}
        {:else if tab === "filters"}
          <div class="filters">
            {#each FILTERS as [name, label] (name)}
              <button class:on={edits.filter === name} aria-pressed={edits.filter === name} onclick={() => apply({ filter: name })}>
                <span class="thumb" style:transform="scaleX({edits.flip ? -1 : 1}) rotate({edits.rot * 90}deg)">
                  {#if thumbs[name]}<span {@attach mount(thumbs[name])}></span>{/if}
                </span>
                {label}
              </button>
            {/each}
          </div>
        {:else}
          <section>
            <h2>{tr("Raddrizza")}</h2>
            <EditorSlider
              label={tr("Angolo")}
              min={-45}
              max={45}
              step={0.1}
              value={edits.angle}
              format={(v) => `${num(v, 1)}°`}
              oninput={(angle) => {
                straightening = true;
                change({ angle });
              }}
              oncommit={() => {
                straightening = false;
                commit("angle");
              }}
            />
          </section>
          <section>
            <h2>{tr("Ruota e specchia")}</h2>
            <div class="row">
              <button class="btn" title={tr("Ruota a sinistra (Ctrl+R)")} aria-label={tr("Ruota a sinistra")} onclick={() => rotate(false)}><Icon name="rotate" size={16} /></button>
              <button class="btn mirror" title={tr("Ruota a destra (Ctrl+Maiusc+R)")} aria-label={tr("Ruota a destra")} onclick={() => rotate(true)}><Icon name="rotate" size={16} /></button>
              <button class="btn" onclick={() => apply(flipEdits(edits))}><Icon name="flip" size={16} />{tr("Specchia")}</button>
            </div>
          </section>
          <section>
            <h2>{tr("Proporzioni")}</h2>
            <div class="ratios">
              {#each RATIOS as [label, r] (label)}
                <button class="btn" class:on={ratio === r} aria-pressed={ratio === r} onclick={() => setRatio(r)}>{label}</button>
              {/each}
            </div>
            <div class="ratios">
              <button class="btn" class:on={ratio != null && ratio !== 1 && !tall} aria-pressed={!tall} disabled={ratio == null || ratio === 1} onclick={() => setRatio(ratio, false)}>{tr("Orizzontale")}</button>
              <button class="btn" class:on={ratio != null && ratio !== 1 && tall} aria-pressed={tall} disabled={ratio == null || ratio === 1} onclick={() => setRatio(ratio, true)}>{tr("Verticale")}</button>
            </div>
          </section>
          <button class="btn wide" disabled={!edits.crop} onclick={() => { ratio = null; apply({ crop: null }); }}>{tr("Togli il ritaglio")}</button>
        {/if}
        <p class="notice" role="status">{notice}</p>
      </aside>
    </div>
  {/if}

  {#if asking}
    <div class="veil">
      <div class="ask" role="alertdialog" aria-modal="true" aria-label={tr("Salvare le modifiche?")}>
        <strong>{tr("Salvare le modifiche?")}</strong>
        <p>{tr("Se esci senza salvare, le modifiche fatte ora andranno perse.")}</p>
        <div class="row">
          <button class="btn" onclick={onclose}>{tr("Non salvare")}</button>
          <span class="spacer"></span>
          <button class="btn" onclick={keepEditing}>{tr("Continua|modifica")}</button>
          <button class="btn primary" onclick={save} {@attach (el: HTMLElement) => el.focus()}>{tr("Salva")}</button>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  /* sempre scuro: i colori attorno non devono influenzare il giudizio */
  .editor {
    --bg-elev: #3a3a3c;
    --bg-hover: rgba(255, 255, 255, 0.09);
    --bg-active: rgba(255, 255, 255, 0.16);
    --text: #f5f5f7;
    --text-2: #a1a1a6;
    --text-3: #8e8e93;
    --line: rgba(255, 255, 255, 0.1);
    color-scheme: dark;
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    flex-direction: column;
    background: #1c1c1e;
    color: var(--text);
    outline: none;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 52px;
    flex: none;
    padding: 0 14px;
    background: #2a2a2c;
    border-bottom: 1px solid var(--line);
  }
  .side {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }
  .end { justify-content: flex-end; }
  .mirror { transform: scaleX(-1); }
  button:disabled { opacity: 0.4; pointer-events: none; }
  button:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
  .tabs {
    display: flex;
    padding: 2px;
    border-radius: 8px;
    background: var(--bg-hover);
  }
  .tabs button {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 14px;
    border-radius: 6px;
    font-size: 13px;
    font-weight: 500;
    color: var(--text-2);
  }
  .tabs button.on { background: #636366; color: var(--text); }
  .body { flex: 1; min-height: 0; display: flex; }
  .stage {
    position: relative;
    flex: 1;
    min-width: 0;
    display: grid;
    place-items: center;
    overflow: hidden;
  }
  .picture { position: relative; }
  .clip-full { position: absolute; inset: 0; overflow: hidden; }
  .placed, .image { position: absolute; }
  .image :global(img) { display: block; width: 100%; height: 100%; }
  .badge {
    position: absolute;
    top: 12px;
    padding: 3px 12px;
    border-radius: 20px;
    background: rgba(0, 0, 0, 0.65);
    font-size: 12.5px;
  }
  .message { margin: auto; padding: 24px; color: var(--text-2); font-size: 15px; text-align: center; }
  aside {
    width: 272px;
    flex: none;
    padding: 16px 14px;
    overflow-y: auto;
    background: #2a2a2c;
    border-left: 1px solid var(--line);
  }
  section { margin-top: 18px; display: grid; gap: 5px; }
  section:first-child { margin-top: 0; }
  h2 {
    display: flex;
    justify-content: space-between;
    margin: 0 0 3px;
    font: 600 12px var(--font);
    color: var(--text-2);
  }
  .reset { color: var(--accent); }
  .btn.wide { width: 100%; justify-content: center; }
  section + .btn.wide { margin-top: 18px; }
  .btn.on { background: #636366; }
  .row { display: flex; gap: 6px; }
  .spacer { flex: 1; }
  .ratios { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
  .ratios + .ratios { margin-top: 8px; }
  .ratios .btn { justify-content: center; }
  .filters { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
  .filters button { display: grid; gap: 5px; font-size: 12px; color: var(--text-2); border-radius: 8px; }
  .filters button.on { color: var(--text); font-weight: 600; }
  .thumb { aspect-ratio: 1; border-radius: 8px; overflow: hidden; background: var(--bg-elev); }
  .on .thumb { box-shadow: 0 0 0 2px #2a2a2c, 0 0 0 4px var(--accent); }
  .thumb :global(canvas) { display: block; width: 100%; height: 100%; }
  .notice { margin: 14px 0 0; font-size: 12.5px; color: var(--text-2); overflow-wrap: anywhere; }
  .veil { position: absolute; inset: 0; display: grid; place-items: center; background: rgba(0, 0, 0, 0.45); }
  .ask { width: 400px; padding: 20px; border-radius: 12px; background: #2c2c2e; border: 1px solid var(--line); box-shadow: 0 8px 30px rgba(0, 0, 0, 0.5); }
  .ask p { margin: 6px 0 18px; color: var(--text-2); font-size: 13px; }
</style>
