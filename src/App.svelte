<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { open } from "@tauri-apps/plugin-dialog";
  import { onMount, untrack } from "svelte";
  import {
    albumAssets, clearSelection, copyFiles, fail, importDropped, inSelection, photoActions, purge, refreshAlbums, trash,
  } from "./lib/actions";
  import { api, type Asset, type FaceProgress, type JobProgress, type Progress } from "./lib/api";
  import { refreshDocs } from "./lib/docs.svelte";
  import { closePerson, refreshPersons, renamePerson } from "./lib/people";
  import { searchAssets } from "./lib/search";
  import { app, saveFlag, SECTIONS, selected, shown, ZOOM_TILES, type View } from "./lib/state.svelte";
  import { loadTheme, setTheme } from "./lib/theme";
  import { watchUpdates } from "./lib/updates.svelte";
  import CardsView from "./components/CardsView.svelte";
  import ContextMenu from "./components/ContextMenu.svelte";
  import DaysView from "./components/DaysView.svelte";
  import Dialogs from "./components/Dialogs.svelte";
  import DuplicatesView from "./components/DuplicatesView.svelte";
  import Editor from "./components/Editor.svelte";
  import GridAll from "./components/GridAll.svelte";
  import MapView from "./components/MapView.svelte";
  import MemoriesView from "./components/MemoriesView.svelte";
  import PeopleView from "./components/PeopleView.svelte";
  import Icon from "./components/Icon.svelte";
  import SearchBox from "./components/SearchBox.svelte";
  import SelectionBar from "./components/SelectionBar.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import Slideshow from "./components/Slideshow.svelte";
  import Toast from "./components/Toast.svelte";
  import Viewer from "./components/Viewer.svelte";
  import Welcome from "./components/Welcome.svelte";
  import { tr, trError } from "./lib/i18n";

  const VIEWS: { id: View; label: string }[] = [
    { id: "years", label: tr("Anni") },
    { id: "months", label: tr("Mesi") },
    { id: "days", label: tr("Giorni") },
    { id: "all", label: tr("Tutte le foto") },
  ];

  const album = $derived(app.section === "album" ? app.albums.find((a) => a.id === app.album) : undefined);
  // elenco stabile tra una lettera e l'altra: la ricerca ci tiene sopra la sua cache
  const all = $derived(app.assets.filter(shown));
  const items = $derived.by(() => {
    switch (app.section) {
      case "people":
        return app.personIds ? all.filter((a) => app.personIds!.has(a.id)) : [];
      case "album":
        return album ? albumAssets(album, all) : [];
      case "search":
        return searchAssets(app.query, all);
      default:
        return app.assets.filter(SECTIONS[app.section].test);
    }
  });
  const person = $derived(app.section === "people" ? app.persons.find((p) => p.id === app.person) : undefined);
  const title = $derived(person ? (person.name ?? "") : (album?.name ?? SECTIONS[app.section].label));
  // le viste Anni/Mesi/Giorni esistono solo per la Libreria
  const view = $derived<View>(app.section === "library" ? app.view : "all");

  /** sezioni con una vista propria al posto della griglia */
  const special = $derived(
    ["places", "memories", "duplicates"].includes(app.section) || (app.section === "people" && app.person == null),
  );
  const grid = $derived(!special && (view === "all" || view === "days"));

  let mainW = $state(0);
  // la barra della Libreria (viste + ricerca + zoom) va su due righe prima di accavallarsi
  const twoRows = $derived(app.section === "library" && mainW < 900);
  const slider = $derived(mainW > (app.section === "library" ? 1040 : 760));
  const topH = $derived(twoRows || (app.section === "trash" && items.length > 0) ? 96 : 52);

  // cambiando raccolta la selezione si svuota (tra Giorni e Tutte le foto resta)
  const place = $derived(grid ? `${app.section}|${app.album}|${app.person}` : "");
  $effect(() => {
    place;
    untrack(clearSelection);
  });
  // le foto sparite dalla griglia (eliminate, tolte dall'album…) escono dalla selezione
  $effect(() => {
    const list = items;
    untrack(() => {
      if (!selected.size) return;
      const ids = new Set(list.map((a) => a.id));
      for (const id of [...selected]) if (!ids.has(id)) selected.delete(id);
    });
  });

  async function refresh() {
    app.lib = await api.libraryInfo();
    if (app.lib) app.assets = await api.listAssets();
    app.ready = true;
    if (!app.lib) return;
    refreshPersons();
    refreshAlbums().catch(fail);
    refreshDocs().catch(fail);
  }

  async function pickLibrary() {
    const dir = await open({ directory: true, title: tr("Scegli la cartella della libreria") });
    if (typeof dir !== "string") return;
    try {
      app.error = null;
      await api.openLibrary(dir);
      app.assets = [];
      app.albums = [];
      app.album = null;
      app.section = "library";
      await refresh();
    } catch (e) {
      app.error = trError(e);
    }
  }

  function openViewer(index: number) {
    app.viewer = { list: items, index };
  }

  function openFrom(list: Asset[], index: number) {
    app.viewer = { list, index };
  }

  function onKey(e: KeyboardEvent) {
    if (e.ctrlKey && !e.altKey && e.key === "," && app.lib && !app.dialog && !app.editing && !app.slideshow) {
      e.preventDefault();
      app.dialog = { kind: "settings" };
      return;
    }
    if (!grid || !app.lib || app.viewer || app.editing || app.slideshow || app.dialog || app.menu) return;
    const t = e.target as HTMLElement;
    if (t.isContentEditable || t.matches?.("textarea, select, input:not([type=range])")) return;
    const ids = [...selected];
    if (e.key === "Escape" && inSelection()) clearSelection();
    else if (e.key === "Delete" && ids.length) (app.section === "trash" ? purge : trash)(ids);
    else if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "a") for (const a of items) selected.add(a.id);
    else if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "c" && ids.length) copyFiles(ids);
    else return;
    e.preventDefault();
  }

  // ------------------------------------------- file trascinati da Esplora file

  let dropping = $state(false);
  /** Le foto trascinate fuori da qui e lasciate di nuovo nella finestra non sono da importare. */
  const external = (paths: string[]) => {
    const root = `${app.lib?.root.replace(/[\\/]+$/, "").toLowerCase()}\\`;
    return paths.filter((p) => !p.replaceAll("/", "\\").toLowerCase().startsWith(root));
  };
  const canDrop = () => !!app.lib && !app.dialog && !app.editing && !app.slideshow;

  onMount(() => {
    if (loadTheme() !== "system") setTheme(loadTheme()).catch(fail);
    refresh();
    const stopUpdates = watchUpdates();
    const un = [
      listen<Progress>("scan-progress", (e) => (app.progress = e.payload)),
      listen("library-updated", () => refresh()),
      listen<string>("scan-error", (e) => {
        app.error = trError(e.payload);
        fail(e.payload);
      }),
      listen<FaceProgress>("faces-progress", (e) => (app.faceProgress = e.payload)),
      listen("faces-updated", () => {
        refreshPersons();
        refreshDocs().catch(fail);
      }),
      listen<{ done: number; total: number }>("analysis-progress", (e) => (app.analysis = e.payload.total ? e.payload : null)),
      listen("analysis-updated", () => refreshDocs().catch(fail)),
      listen<JobProgress>("job-progress", (e) => (app.job = e.payload.total ? e.payload : null)),
      getCurrentWebview().onDragDropEvent(({ payload: p }) => {
        if (p.type === "enter") dropping = canDrop() && external(p.paths).length > 0;
        else if (p.type === "leave") dropping = false;
        else if (p.type === "drop") {
          dropping = false;
          const paths = external(p.paths);
          if (canDrop() && paths.length) importDropped(paths);
        }
      }),
    ];
    return () => {
      stopUpdates();
      un.forEach((p) => p.then((f) => f()));
    };
  });
</script>

<svelte:window onkeydown={onKey} />

{#if !app.ready}
  <div class="blank"></div>
{:else if !app.lib}
  <Welcome onpick={pickLibrary} error={app.error} />
{:else}
  <div class="shell">
    <Sidebar onchangelibrary={pickLibrary} />
    <main bind:clientWidth={mainW} style:--top="{topH}px">
      {#key `${app.section}|${view}|${app.person}|${app.album}`}
        {#if app.section === "people" && app.person == null}
          <PeopleView />
        {:else if app.section === "places"}
          <MapView onopen={openFrom} />
        {:else if app.section === "memories"}
          <MemoriesView onopen={openFrom} />
        {:else if app.section === "duplicates"}
          <DuplicatesView onopen={openFrom} />
        {:else if items.length === 0}
          <div class="empty">
            {#if app.progress && app.progress.phase !== "done"}
              <p>{tr("Analisi della libreria in corso…")}</p>
            {:else}
              <p>
                {#if app.section === "search"}
            {tr("Nessun risultato per “{0}”.", app.query)}
                {:else if album?.kind === 0}
            {tr("Album vuoto. Seleziona le foto e scegli “Aggiungi ad album”.")}
                {:else}
            {tr("Nessun elemento in “{0}”.", title)}
          {/if}
              </p>
            {/if}
          </div>
        {:else if view === "all"}
          <GridAll {items} onopen={openViewer} />
        {:else if view === "days"}
          <DaysView {items} onopen={openViewer} />
        {:else}
          <CardsView {items} mode={view} />
        {/if}
      {/key}

      <div class="toolbar" class:wide={app.section === "places"} class:two={twoRows}>
        {#if person}
          <button class="icon-btn" title={tr("Tutte le persone")} aria-label={tr("Tutte le persone")} onclick={closePerson}><Icon name="back" size={17} /></button>
          <input
            class="person-name"
            value={person.name ?? ""}
            placeholder={tr("Aggiungi nome")}
            aria-label={tr("Nome della persona")}
            onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()}
            onchange={(e) => renamePerson(person.id, e.currentTarget.value)}
          />
        {:else}
          <h1 {title}>{title}</h1>
        {/if}
        {#if app.section === "library"}
          <div class="segmented" role="tablist" aria-label={tr("Vista")}>
            {#each VIEWS as v}
              <button role="tab" aria-selected={app.view === v.id} class:on={app.view === v.id} onclick={() => (app.view = v.id)}>{v.label}</button>
            {/each}
          </div>
        {/if}
        <div class="spacer"></div>
        <div class="search"><SearchBox /></div>
        {#if grid && items.length}
          <button
            class="btn select"
            class:primary={app.selecting}
            aria-pressed={app.selecting}
            onclick={() => (app.selecting ? clearSelection() : (app.selecting = true))}
          >
            {app.selecting ? tr("Fine") : tr("Seleziona")}
          </button>
        {/if}
        {#if view === "all" && grid}
          <div class="tools">
          <button
            class="icon-btn"
            class:on={app.aspect}
            title={app.aspect ? tr("Mostra quadrati") : tr("Mostra proporzioni originali")}
            aria-label={app.aspect ? tr("Mostra quadrati") : tr("Mostra proporzioni originali")}
            onclick={() => { app.aspect = !app.aspect; saveFlag("foto.aspect", app.aspect); }}
          >
            <Icon name={app.aspect ? "aspect" : "square"} size={16} />
          </button>
          <div class="zoom">
            <button class="icon-btn" title={tr("Riduci")} aria-label={tr("Riduci")} onclick={() => (app.zoom = Math.max(0, app.zoom - 1))}><Icon name="minus" size={15} /></button>
            {#if slider}<input type="range" min="0" max={ZOOM_TILES.length - 1} bind:value={app.zoom} aria-label={tr("Zoom")} />{/if}
            <button class="icon-btn" title={tr("Ingrandisci")} aria-label={tr("Ingrandisci")} onclick={() => (app.zoom = Math.min(ZOOM_TILES.length - 1, app.zoom + 1))}><Icon name="plus" size={15} /></button>
          </div>
          </div>
        {/if}
      </div>
      {#if app.section === "trash" && items.length}
        <div class="note">
          <span>{tr("I file restano sul disco finché non li elimini definitivamente.")}</span>
          <button class="btn" onclick={() => purge(items.map((a) => a.id))}>{tr("Elimina tutto…")}</button>
        </div>
      {/if}
      {#if grid && inSelection()}<SelectionBar />{/if}
    </main>
  </div>
  {#if app.viewer}
    <Viewer list={app.viewer.list} bind:index={app.viewer.index} />
  {/if}
  {#if app.editing}
    {#key app.editing.id}
      <Editor asset={app.editing} onclose={() => (app.editing = null)} />
    {/key}
  {/if}
  {#if app.slideshow}
    <Slideshow list={app.slideshow.list} index={app.slideshow.index} />
  {/if}
  {#if app.menu}
    <ContextMenu x={app.menu.x} y={app.menu.y} entries={photoActions(app.menu.ids)} onclose={() => (app.menu = null)} />
  {/if}
  {#if dropping}<div class="drop">{tr("Rilascia per importare")}</div>{/if}
  <Dialogs onchangelibrary={pickLibrary} />
  <Toast />
{/if}

<style>
  .blank {
    height: 100%;
    background: var(--bg);
  }
  .shell {
    display: flex;
    height: 100%;
  }
  main {
    position: relative;
    flex: 1;
    min-width: 0;
    background: var(--bg);
  }
  /* la mappa non ha la barra di scorrimento */
  .toolbar.wide {
    right: 0;
  }
  .toolbar {
    position: absolute;
    top: 0;
    left: 0;
    right: 10px;
    height: 52px;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 14px 0 20px;
    background: var(--toolbar);
    backdrop-filter: blur(24px) saturate(1.8);
    border-bottom: 1px solid var(--line);
    z-index: 5;
  }
  /* seconda riga: viste a sinistra, griglia e zoom a destra */
  .toolbar.two {
    height: 96px;
    display: grid;
    grid-template: 52px 44px / minmax(0, 1fr) auto auto;
    row-gap: 0;
    align-items: center;
  }
  .two .spacer {
    display: none;
  }
  .two .segmented {
    grid-area: 2 / 1;
    justify-self: start;
    margin-bottom: 8px;
  }
  .two .search {
    grid-area: 1 / 2;
  }
  .two .select {
    grid-area: 1 / 3;
  }
  .two .tools {
    grid-area: 2 / 2 / 3 / 4;
    justify-self: end;
    margin-bottom: 8px;
  }
  .search {
    min-width: 0;
    flex: 0 1 auto;
  }
  .select {
    flex: none;
    padding: 4px 12px;
    font-size: 13px;
  }
  .tools {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
  }
  .note {
    position: absolute;
    top: 52px;
    left: 0;
    right: 10px;
    height: 44px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 0 14px 0 20px;
    background: var(--toolbar);
    backdrop-filter: blur(24px) saturate(1.8);
    border-bottom: 1px solid var(--line);
    font-size: 12.5px;
    line-height: 1.25;
    color: var(--text-2);
    z-index: 4;
  }
  .note .btn {
    flex: none;
    padding: 3px 10px;
    font-size: 12.5px;
    color: var(--danger);
  }
  .drop {
    position: fixed;
    inset: 10px;
    z-index: 200;
    display: grid;
    place-items: center;
    border: 3px dashed var(--accent);
    border-radius: 14px;
    background: var(--toolbar);
    font: 600 22px var(--font-display);
    pointer-events: none;
  }
  h1 {
    margin: 0;
    font: 700 19px var(--font-display);
    letter-spacing: -0.015em;
    min-width: 0;
    flex: 0 1 auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .person-name {
    min-width: 60px;
    width: 260px;
    margin-left: -10px;
    padding: 3px 6px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: 700 19px var(--font-display);
    letter-spacing: -0.015em;
    outline: none;
  }
  .person-name:hover {
    border-color: var(--line);
  }
  .person-name:focus {
    border-color: var(--accent);
    background: var(--bg);
  }
  .person-name::placeholder {
    color: var(--accent);
    font-weight: 600;
  }
  .segmented {
    flex: none;
    display: flex;
    padding: 2px;
    border-radius: 8px;
    background: var(--bg-active);
  }
  .segmented button {
    padding: 4px 14px;
    border-radius: 6px;
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
    color: var(--text-2);
  }
  .segmented button.on {
    background: var(--bg);
    color: var(--text);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.15);
  }
  .spacer {
    flex: 1;
  }
  .icon-btn.on { color: var(--accent); }
  .zoom {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .zoom input {
    width: 110px;
    accent-color: var(--accent);
  }
  .empty {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    padding: 0 24px;
    text-align: center;
    overflow-wrap: anywhere;
    color: var(--text-2);
    font-size: 15px;
  }
</style>
