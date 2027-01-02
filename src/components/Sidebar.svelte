<script lang="ts">
  import { deleteAlbum, type MenuEntry } from "../lib/actions";
  import { api, F, type Album } from "../lib/api";
  import { plural } from "../lib/format";
  import { closePerson } from "../lib/people";
  import { app, SECTIONS, type Section } from "../lib/state.svelte";
  import { updates } from "../lib/updates.svelte";
  import { DONATIONS_OPEN } from "../lib/donations";
  import ContextMenu from "./ContextMenu.svelte";
  import Icon from "./Icon.svelte";
  import { num, tr } from "../lib/i18n";

  let { onchangelibrary }: { onchangelibrary: () => void } = $props();

  interface Item { id: Section; icon: string }
  /** voci sempre visibili, anche quando sono vuote */
  const ALWAYS = new Set<Section>(["library", "favorites", "people", "places", "memories", "duplicates", "hidden", "trash"]);
  const MAIN: { title: string; items: Item[] }[] = [
    { title: tr("Foto|sezione"), items: [{ id: "library", icon: "library" }, { id: "favorites", icon: "heart" }] },
    {
      title: tr("Raccolte"),
      items: [{ id: "people", icon: "people" }, { id: "places", icon: "map" }, { id: "memories", icon: "memories" }],
    },
  ];
  const REST: { title: string; items: Item[] }[] = [
    {
      title: tr("Tipi di media"),
      items: [
        { id: "videos", icon: "video" },
        { id: "selfies", icon: "selfie" },
        { id: "screenshots", icon: "screenshots" },
        { id: "panoramas", icon: "panoramas" },
        { id: "portraits", icon: "portrait" },
        { id: "long-exposure", icon: "long-exposure" },
        { id: "timelapse", icon: "timelapse" },
        { id: "slow-motion", icon: "slow-motion" },
        { id: "cinematic", icon: "cinematic" },
        { id: "bursts", icon: "burst" },
        { id: "screen-recordings", icon: "screen-recording" },
        { id: "raw", icon: "raw" },
        { id: "dual-camera", icon: "dual-camera" },
      ],
    },
    {
      title: tr("Altro|sezione"),
      items: [
        { id: "nodate", icon: "nodate" },
        { id: "duplicates", icon: "duplicates" },
        { id: "hidden", icon: "hide" },
        { id: "trash", icon: "trash" },
      ],
    },
  ];

  /** Sezioni che dipendono solo da un flag, tra gli elementi con una data. */
  const FLAGS: [number, Section][] = [
    [F.FAV, "favorites"], [F.SELFIE, "selfies"], [F.SCREENSHOT, "screenshots"], [F.PANO, "panoramas"],
    [F.PORTRAIT, "portraits"], [F.LONG_EXPOSURE, "long-exposure"], [F.TIMELAPSE, "timelapse"],
    [F.SLOW_MOTION, "slow-motion"], [F.CINEMATIC, "cinematic"], [F.BURST, "bursts"],
    [F.SCREEN_RECORDING, "screen-recordings"], [F.RAW, "raw"], [F.DUAL_CAMERA, "dual-camera"],
  ];
  const ANY = FLAGS.reduce((m, [flag]) => m | flag, 0);

  // un solo passaggio e una sola lettura di `f` (reattiva, quindi cara) per foto
  const stats = $derived.by(() => {
    const n: Partial<Record<Section, number>> = {};
    const add = (id: Section) => (n[id] = (n[id] ?? 0) + 1);
    const visible = new Set<number>();
    for (const a of app.assets) {
      const f = a.f;
      if (f & F.TRASHED) add("trash");
      else if (f & F.HIDDEN) add("hidden");
      else {
        visible.add(a.id);
        if (f & F.NODATE) add("nodate");
        else {
          if (a.k === 1) add("videos");
          if (f & ANY) for (const [flag, id] of FLAGS) if (f & flag) add(id);
        }
      }
    }
    return { n, visible };
  });
  const countOf = (id: Section) => (id === "people" ? app.persons.length : (stats.n[id] ?? 0));

  // ------------------------------------------------------------------------ album

  const albumIds = $derived(new Set(app.albums.map((a) => a.id)));
  const childrenOf = (parent: number | null) =>
    app.albums.filter((a) => (parent === null ? a.parent === null || !albumIds.has(a.parent) : a.parent === parent));
  const ALBUM_ICON = ["album", "folder", "smart-album"];

  /** cartelle richiuse */
  let folded = $state<number[]>([]);
  const toggle = (id: number) => (folded = folded.includes(id) ? folded.filter((x) => x !== id) : [...folded, id]);

  let menu = $state.raw<{ x: number; y: number; entries: MenuEntry[] } | null>(null);

  function createMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const create = (albumKind: 0 | 1 | 2) => () => (app.dialog = { kind: "album", albumKind, ids: [] });
    menu = {
      x: r.left,
      y: r.bottom + 4,
      entries: [
        { label: tr("Nuovo album…"), icon: "album", run: create(0) },
        { label: tr("Nuova cartella…"), icon: "folder", run: create(1) },
        { label: tr("Nuovo album smart…"), icon: "smart-album", run: create(2) },
      ],
    };
  }

  function albumMenu(e: MouseEvent, a: Album) {
    e.preventDefault();
    menu = {
      x: e.clientX,
      y: e.clientY,
      entries: [
        {
          label: a.kind === 2 ? tr("Modifica o sposta…") : tr("Rinomina o sposta…"),
          icon: "edit",
          run: () => (app.dialog = { kind: "album", albumKind: a.kind, ids: [], edit: a }),
        },
        { label: tr("Elimina…"), icon: "trash", danger: true, run: () => deleteAlbum(a) },
      ],
    };
  }

  function openSection(id: Section) {
    if (id === "people") closePerson();
    app.section = id;
  }

  // ---------------------------------------------------------------- piè di pagina

  const libName = $derived(app.lib?.root.split(/[\\/]/).filter(Boolean).at(-1) ?? "");
  const JOBS = $derived({ export: tr("Esportazione"), import: tr("Importazione"), "import-read": tr("Lettura del telefono") });
  const progress = $derived.by(() => {
    const out: { label: string; pct: number }[] = [];
    const add = (label: string, done: number, total: number) =>
      out.push({ label: `${label} ${done}/${total}`, pct: Math.max(3, Math.round((done / total) * 100)) });
    if (app.job) add(JOBS[app.job.job], app.job.done, app.job.total);
    if (app.progress?.phase === "files") out.push({ label: tr("Ricerca file…"), pct: 5 });
    else if (app.progress?.phase === "meta" && app.progress.total) add(tr("Lettura metadati"), app.progress.done, app.progress.total);
    else if (app.faceProgress?.total) add(tr("Riconoscimento volti"), app.faceProgress.done, app.faceProgress.total);
    else if (app.analysis?.total) add(tr("Lettura dei testi"), app.analysis.done, app.analysis.total);
    return out;
  });
</script>

{#snippet section(it: Item)}
  {@const count = countOf(it.id)}
  <button
    class="item"
    class:active={app.section === it.id}
    aria-current={app.section === it.id ? "page" : undefined}
    onclick={() => openSection(it.id)}
  >
    <span class="ic"><Icon name={it.icon} /></span>
    <span class="label">{SECTIONS[it.id].label}</span>
    {#if count}<span class="count">{num(count)}</span>{/if}
  </button>
{/snippet}

{#snippet group(g: { title: string; items: Item[] })}
  <!-- le altre voci vuote non servono -->
  {@const items = g.items.filter((it) => ALWAYS.has(it.id) || it.id === app.section || countOf(it.id) > 0)}
  {#if items.length}<h3>{g.title}</h3>{/if}
  {#each items as it (it.id)}{@render section(it)}{/each}
{/snippet}

{#snippet albumRow(a: Album, depth: number)}
  {@const current = app.section === "album" && app.album === a.id}
  {@const open = !folded.includes(a.id)}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="item album" class:active={current} style:padding-left="{depth * 14}px" oncontextmenu={(e) => albumMenu(e, a)}>
    {#if a.kind === 1}
      <button
        class="fold"
        class:open
        aria-expanded={open}
        aria-label={open ? tr("Chiudi la cartella {0}", a.name) : tr("Apri la cartella {0}", a.name)}
        onclick={() => toggle(a.id)}><Icon name="right" size={11} /></button
      >
    {:else}
      <span class="fold"></span>
    {/if}
    <button
      class="open-album"
      title={a.name}
      aria-current={current ? "page" : undefined}
      onclick={() => {
        app.album = a.id;
        app.section = "album";
      }}
    >
      <span class="ic"><Icon name={ALBUM_ICON[a.kind]} /></span>
      <span class="label">{a.name}</span>
      {#if a.kind === 0}<span class="count">{a.ids.filter((id) => stats.visible.has(id)).length}</span>{/if}
    </button>
    <button class="more" title={tr("Altre azioni")} aria-label={tr("Azioni per {0}", a.name)} onclick={(e) => albumMenu(e, a)}>
      <Icon name="more" size={15} />
    </button>
  </div>
  {#if a.kind === 1 && open}
    {#each childrenOf(a.id) as child (child.id)}{@render albumRow(child, depth + 1)}{/each}
  {/if}
{/snippet}

<nav>
  <div class="list">
    {#each MAIN as g}{@render group(g)}{/each}

    <h3 class="with-add">
      {tr("Album")}
      <button class="add" title={tr("Nuovo album o cartella")} aria-label={tr("Nuovo album o cartella")} aria-haspopup="menu" onclick={createMenu}>
        <Icon name="plus" size={14} />
      </button>
    </h3>
    {#each childrenOf(null) as a (a.id)}
      {@render albumRow(a, 0)}
    {:else}
      <p class="none">{tr("Nessun album")}</p>
    {/each}

    {#each REST as g}{@render group(g)}{/each}
    <button class="item" onclick={() => (app.dialog = { kind: "import" })}>
      <span class="ic"><Icon name="import" /></span>
      <span class="label">{tr("Importa…")}</span>
    </button>
    <button class="item" onclick={() => (app.dialog = { kind: "phone" })}>
      <span class="ic"><Icon name="screenshots" /></span>
      <span class="label">{tr("Telefono…")}</span>
    </button>
    <button class="item" title={tr("Impostazioni (Ctrl+,)")} onclick={() => (app.dialog = { kind: "settings" })}>
      <span class="ic"><Icon name="gear" /></span>
      <span class="label">{tr("Impostazioni…")}</span>
      {#if updates.version}<span class="badge" role="img" aria-label={tr("Aggiornamento disponibile")} title={tr("Aggiornamento disponibile")}>1</span>{/if}
    </button>
    <button class="item" onclick={() => (app.dialog = { kind: "about" })}>
      <span class="ic"><Icon name="info" /></span>
      <span class="label">{DONATIONS_OPEN ? tr("Informazioni e donazioni…") : tr("Informazioni…")}</span>
    </button>
  </div>

  <div class="footer">
    {#each progress as p}
      <div class="progress">
        <span>{p.label}</span>
        <div class="bar"><div style:width="{p.pct}%"></div></div>
      </div>
    {/each}
    <div class="lib" title={app.lib?.root}>
      <div class="lib-text">
        <strong>{libName}</strong>
        <span>{plural(stats.visible.size, "elemento", "elementi")}</span>
      </div>
      <button class="icon-btn" title={tr("Aggiorna libreria")} aria-label={tr("Aggiorna libreria")} onclick={() => api.rescan()}><Icon name="refresh" size={16} /></button>
      <button class="icon-btn" title={tr("Cambia libreria")} aria-label={tr("Cambia libreria")} onclick={onchangelibrary}><Icon name="folder" size={16} /></button>
    </div>
  </div>
</nav>
{#if menu}
  <ContextMenu {...menu} onclose={() => (menu = null)} />
{/if}

<style>
  nav {
    width: 220px;
    flex: none;
    height: 100%;
    padding: 0 0 10px;
    display: flex;
    flex-direction: column;
    background: var(--bg-sidebar);
    border-right: 1px solid var(--line);
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 14px 10px;
  }
  .list > * {
    flex: none;
  }
  h3 {
    margin: 14px 10px 4px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-3);
  }
  h3:first-child {
    margin-top: 4px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 32px;
    padding: 0 10px;
    border-radius: 7px;
    text-align: left;
  }
  .item:hover {
    background: var(--bg-hover);
  }
  .item.active {
    background: var(--bg-active);
  }
  .item:focus-visible,
  .item button:focus-visible,
  .add:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .with-add {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-right: 4px;
  }
  .add,
  .more {
    display: grid;
    place-items: center;
    flex: none;
    width: 22px;
    height: 22px;
    border-radius: 5px;
    color: var(--text-2);
  }
  .add:hover,
  .more:hover {
    background: var(--bg-active);
    color: var(--text);
  }
  .none {
    margin: 2px 10px;
    font-size: 12.5px;
    color: var(--text-3);
  }
  .album {
    position: relative;
    gap: 0;
    padding: 0;
  }
  .open-album {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: center;
    gap: 9px;
    padding-right: 10px;
    border-radius: 7px;
    text-align: left;
  }
  .fold {
    flex: none;
    width: 18px;
    height: 100%;
    display: grid;
    place-items: center;
    color: var(--text-3);
  }
  .fold.open :global(svg) {
    transform: rotate(90deg);
  }
  .more {
    position: absolute;
    right: 5px;
    opacity: 0;
  }
  .album:hover .more,
  .album:focus-within .more {
    opacity: 1;
  }
  .album:hover .count,
  .album:focus-within .count {
    visibility: hidden;
  }
  .ic {
    color: var(--accent);
    display: grid;
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    font-size: 12px;
    color: var(--text-3);
  }
  .badge {
    flex: none;
    min-width: 18px;
    padding: 0 5px;
    border-radius: 9px;
    background: #d70015;
    color: #fff;
    font-size: 11.5px;
    font-weight: 600;
    line-height: 18px;
    text-align: center;
  }
  .footer {
    padding: 0 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .progress {
    font-size: 12px;
    color: var(--text-2);
    padding: 0 8px;
  }
  .bar {
    margin-top: 5px;
    height: 4px;
    border-radius: 2px;
    background: var(--bg-active);
    overflow: hidden;
  }
  .bar div {
    height: 100%;
    background: var(--accent);
    transition: width 0.2s;
  }
  .lib {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 8px 4px 0 8px;
    border-top: 1px solid var(--line);
  }
  .lib-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .lib-text strong {
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .lib-text span {
    font-size: 11.5px;
    color: var(--text-2);
  }
</style>
