<script lang="ts">
  import { onMount } from "svelte";
  import { app } from "../lib/state.svelte";
  import Icon from "../components/Icon.svelte";
  import MapView from "../components/MapView.svelte";
  import AlbumGrid from "./AlbumGrid.svelte";
  import Cards from "./Cards.svelte";
  import Collections from "./Collections.svelte";
  import { data, load, refreshOnReturn } from "./data.svelte";
  import GridScreen from "./GridScreen.svelte";
  import Head from "./Head.svelte";
  import { insets, watchInsets } from "./insets.svelte";
  import Library from "./Library.svelte";
  import { childrenOf } from "./lists";
  import { memories, memorySub, openMemory } from "./memories.svelte";
  import { nav, type Tab } from "./nav.svelte";
  import PeopleGrid from "./PeopleGrid.svelte";
  import Search from "./Search.svelte";
  import Viewer from "./Viewer.svelte";
  import { tr } from "../lib/i18n";

  const TABS: { id: Tab; label: string; icon: string }[] = [
    { id: "library", label: tr("Libreria"), icon: "library" },
    { id: "collections", label: tr("Raccolte"), icon: "album" },
    { id: "map", label: tr("Mappa"), icon: "map" },
    { id: "search", label: tr("Cerca"), icon: "search" },
  ];

  /** le schede già visitate restano pronte, con il loro scorrimento */
  let visited = $state<Tab[]>(["library"]);
  $effect(() => {
    if (!visited.includes(nav.tab)) visited = [...visited, nav.tab];
  });

  const viewing = $derived(nav.stack.at(-1)?.kind === "viewer");

  onMount(() => {
    load();
    const stops = [nav.start(), refreshOnReturn()];
    return () => stops.forEach((f) => f());
  });
</script>

<div class="probe" use:watchInsets></div>

{#if data.status === "locked"}
  <main class="empty">
    <Icon name="screenshots" size={52} />
    <h1>{tr("Collega il telefono")}</h1>
    <span>{tr("In Lumeteca sul PC apri “Telefono…” e inquadra il codice QR con la fotocamera.")}</span>
    <button class="wide soft" onclick={load} disabled={data.busy}>{tr("Riprova")}</button>
  </main>
{:else if !data.loaded}
  <main class="empty">
    {#if data.status === "offline"}
      <Icon name="cloud" size={52} />
      <h1>{tr("PC non raggiungibile")}</h1>
      <ul>
        <li>{tr("Il PC è acceso e non in sospensione")}</li>
        <li>{tr("L'accesso dal telefono è attivo in Lumeteca")}</li>
        <li>{tr("Il telefono è sul Wi-Fi di casa")}</li>
      </ul>
      <button class="wide" onclick={load} disabled={data.busy}>{data.busy ? tr("Provo…") : tr("Riprova")}</button>
    {:else}
      <div class="spin"></div>
      <span role="status">{tr("Carico la libreria…")}</span>
    {/if}
  </main>
{:else}
  {#each TABS as t (t.id)}
    {#if visited.includes(t.id)}
      {@const on = nav.tab === t.id && !nav.stack.length}
      <!-- sotto il visore la schermata resta visibile: chiudendo si vede tornare -->
      <main class="layer" class:off={nav.tab !== t.id || (nav.stack.length > 0 && !(viewing && nav.stack.length === 1))} inert={!on}>
        {#if t.id === "library"}<Library />
        {:else if t.id === "collections"}<Collections />
        {:else if t.id === "search"}<Search />
        {:else}<div class="map"><MapView onopen={nav.openViewer} /></div>{/if}
      </main>
    {/if}
  {/each}

  {#if !viewing || nav.stack.length}
    <nav aria-label={tr("Sezioni")} inert={viewing}>
      {#each TABS as t (t.id)}
        <button class:on={nav.tab === t.id} aria-current={nav.tab === t.id ? "page" : undefined} onclick={() => nav.goTab(t.id)}>
          <Icon name={t.icon} size={23} />{t.label}
        </button>
      {/each}
    </nav>
  {/if}

  {#each nav.stack as s, i (s)}
    {@const top = i === nav.stack.length - 1}
    <main
      class="layer"
      class:pushed={s.kind !== "viewer"}
      class:over={s.kind === "viewer"}
      class:off={!top && !(viewing && i === nav.stack.length - 2)}
      inert={!top}
    >
      {#if s.kind === "viewer"}
        <Viewer list={s.list} start={s.index} />
      {:else if s.kind === "grid"}
        <GridScreen screen={s} />
      {:else if s.kind === "memories"}
        {@const list = memories()}
        <Cards
          cards={list.map((m) => ({ key: m.id, title: m.title, sub: memorySub(m), cover: m.cover }))}
          top={insets.head + 14}
          bottom={insets.bottom}
          onpick={(n) => openMemory(list[n])}
        />
        <Head title={tr("Ricordi")} />
      {:else}
        <div class="scroller page">
          {#if s.kind === "people"}<PeopleGrid persons={app.persons} />{:else}<AlbumGrid albums={childrenOf(s.id)} />{/if}
        </div>
        <Head title={s.kind === "people" ? tr("Persone") : (app.albums.find((a) => a.id === s.id)?.name ?? tr("Cartella"))} />
      {/if}
    </main>
  {/each}

  {#if data.status === "offline"}
    <div class="banner" role="alert">
      <span>{tr("PC non raggiungibile")}</span>
      <button onclick={load} disabled={data.busy}>{data.busy ? tr("Provo…") : tr("Riprova")}</button>
    </div>
  {/if}
{/if}

<style>
  .probe {
    position: absolute;
    visibility: hidden;
    padding-top: env(safe-area-inset-top);
    padding-bottom: env(safe-area-inset-bottom);
  }
  h1 {
    margin: 6px 0 0;
    font-size: 22px;
    color: var(--text);
  }
  .empty ul {
    margin: 4px 0;
    padding-left: 20px;
    text-align: left;
    line-height: 1.7;
  }
  .empty button {
    max-width: 280px;
    margin-top: 14px;
  }
  .spin {
    width: 30px;
    height: 30px;
    border: 3px solid var(--bg-active);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(1turn);
    }
  }
  .layer {
    position: absolute;
    inset: 0;
    overflow: hidden;
  }
  /* visibility, non display: lo scorrimento resta dov'era */
  .off {
    visibility: hidden;
  }
  .pushed {
    z-index: 3;
    background: var(--bg);
    animation: push 0.28s cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  @keyframes push {
    from {
      transform: translateX(40px);
      opacity: 0;
    }
  }
  .over {
    z-index: 6;
  }
  .page {
    padding: calc(var(--head) + 18px) 0 calc(var(--bottom) + 20px);
  }
  .map {
    position: absolute;
    inset: var(--safe-t) 0 var(--bottom);
  }
  .map :global(.icon-btn) {
    width: 44px;
    height: 44px;
  }
  .map :global(.btn) {
    min-height: 44px;
  }
  .map :global(li button) {
    min-height: 44px;
  }
  nav {
    position: absolute;
    z-index: 5;
    inset: auto 0 0;
    height: var(--bottom);
    padding-bottom: var(--safe-b);
    display: flex;
    background: var(--toolbar);
    -webkit-backdrop-filter: blur(24px) saturate(1.8);
    backdrop-filter: blur(24px) saturate(1.8);
    border-top: 1px solid var(--line);
  }
  nav button {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    font-size: 11px;
    font-weight: 500;
    color: var(--text-2);
  }
  nav .on {
    color: var(--accent);
  }
  nav button:focus-visible {
    outline-offset: -3px;
  }
  .banner {
    position: absolute;
    z-index: 20;
    top: calc(var(--safe-t) + 60px);
    left: 16px;
    right: 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-left: 16px;
    border-radius: 14px;
    background: #2c2c2e;
    color: #fff;
    box-shadow: var(--shadow);
  }
  .banner button {
    min-height: 48px;
    padding: 0 16px;
    font-weight: 600;
    color: #64b5ff;
  }
</style>
