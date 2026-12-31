<script lang="ts">
  // Gruppi di foto uguali o quasi: si sceglie quale tenere, le altre vanno in Eliminati di recente.
  import { untrack } from "svelte";
  import { SvelteMap } from "svelte/reactivity";
  import { fail, refreshAlbums, restore, run } from "../lib/actions";
  import { api, F, type Asset, type AssetDetail } from "../lib/api";
  import { docs, docsVersion, refreshDocs } from "../lib/docs.svelte";
  import { bytes, dayLabel, plural, timeLabel } from "../lib/format";
  import { refreshPersons } from "../lib/people";
  import { app, shown } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Thumb from "./Thumb.svelte";

  let { onopen }: { onopen: (list: Asset[], index: number) => void } = $props();

  interface Group {
    key: string;
    list: Asset[];
  }

  const STORE = "foto.notDuplicates";
  const BLOCK = 20;

  let raw = $state.raw<number[][] | null>(null);
  let error = $state<string | null>(null);
  let ignored = $state.raw(loadIgnored());
  /** gruppo → foto scelta al posto di quella proposta */
  const chosen = new SvelteMap<string, number>();
  const details = new SvelteMap<number, AssetDetail>();
  let limit = $state(BLOCK);
  let busy = $state(false);
  let merged = $state(0);

  const running = $derived(!!app.analysis && app.analysis.total > 0);
  const byId = $derived(new Map(app.assets.map((a) => [a.id, a])));
  const groups = $derived.by(() => {
    const out: Group[] = [];
    for (const ids of raw ?? []) {
      const key = [...ids].sort((a, b) => a - b).join("-");
      if (ignored.has(key)) continue;
      const list = ids.map((id) => byId.get(id)).filter((a): a is Asset => !!a && shown(a));
      if (list.length > 1) out.push({ key, list });
    }
    return out;
  });
  const extra = $derived(groups.reduce((n, g) => n + g.list.length - 1, 0));

  // all'apertura e ogni volta che l'analisi o una modifica aggiorna i dati
  let request = 0;
  $effect(() => {
    docsVersion();
    untrack(load);
  });

  async function load() {
    // durante "Unisci tutti" l'elenco si ricarica una volta sola, alla fine
    if (busy) return;
    const mine = ++request;
    try {
      const res = await api.duplicateGroups();
      if (mine !== request) return;
      raw = res;
      error = null;
    } catch (e) {
      if (mine === request) error = String(e);
    }
  }

  function loadIgnored(): Set<string> {
    try {
      return new Set(JSON.parse(localStorage.getItem(STORE) ?? "[]"));
    } catch {
      return new Set();
    }
  }

  function setIgnored(key: string, on: boolean) {
    const next = new Set(ignored);
    if (on) next.add(key);
    else next.delete(key);
    ignored = next;
    try {
      localStorage.setItem(STORE, JSON.stringify([...next]));
    } catch {}
  }

  function notDuplicates(g: Group) {
    setIgnored(g.key, true);
    app.toast = { text: "Il gruppo non comparirà più tra i duplicati", undo: () => setIgnored(g.key, false) };
  }

  const keepOf = (g: Group) => g.list.find((a) => a.id === chosen.get(g.key)) ?? g.list[0];

  /** Unisce un gruppo e aggiorna subito i flag. Restituisce le foto eliminate. */
  async function mergeOne(g: Group): Promise<number[]> {
    const keep = keepOf(g);
    const others = g.list.filter((a) => a !== keep);
    const ids = others.map((a) => a.id);
    await api.mergeDuplicates(keep.id, ids);
    // la foto tenuta eredita il preferito, come nel catalogo
    if (others.some((a) => a.f & F.FAV)) keep.f |= F.FAV;
    for (const a of others) a.f |= F.TRASHED;
    return ids;
  }

  async function merge(list: Group[]) {
    if (busy) return;
    busy = true;
    merged = 0;
    const gone: number[] = [];
    let failure: unknown = null;
    for (const g of list) {
      try {
        gone.push(...(await mergeOne(g)));
        merged++;
      } catch (e) {
        failure = e;
        break;
      }
    }
    busy = false;
    if (gone.length) {
      refreshPersons();
      await run(() => Promise.all([refreshAlbums(), refreshDocs()]));
      app.toast = {
        text: `${plural(gone.length, "copia", "copie")} in Eliminati di recente`,
        undo: async () => {
          await restore(gone);
          await run(refreshDocs);
        },
      };
    }
    if (failure) fail(failure);
  }

  function mergeAll() {
    const list = groups;
    app.dialog = {
      kind: "confirm",
      title: `Unire ${plural(list.length, "gruppo", "gruppi")} di duplicati?`,
      text: `Di ogni gruppo resta la foto indicata come “Da tenere”, che riceve album, preferito e testi delle altre. ${plural(extra, "copia va", "copie vanno")} in Eliminati di recente, da dove si possono recuperare.`,
      action: "Unisci tutti",
      run: () => merge(list),
    };
  }

  /** Chiama `fn` la prima volta che l'elemento sta per entrare nello schermo. */
  function near(el: HTMLElement, fn: () => void) {
    const io = new IntersectionObserver(
      (entries) => {
        if (!entries.some((e) => e.isIntersecting)) return;
        io.disconnect();
        fn();
      },
      { rootMargin: "400px" },
    );
    io.observe(el);
    return { destroy: () => io.disconnect() };
  }

  function loadDetails(g: Group) {
    for (const { id } of g.list) {
      // senza il peso la scheda resta comunque utilizzabile
      if (!details.has(id)) api.assetDetail(id).then((d) => details.set(id, d), () => {});
    }
  }
</script>

<div class="scroller">
  {#if error && !raw}
    <div class="empty">
      <Icon name="duplicates" size={44} />
      <p>Impossibile leggere i duplicati</p>
      <span>{error}</span>
      <button class="btn" onclick={load}>Riprova</button>
    </div>
  {:else if !raw}
    <div class="empty" role="status"><p>Ricerca dei duplicati…</p></div>
  {:else if !groups.length}
    <div class="empty">
      <Icon name="duplicates" size={44} />
      {#if running}
        <p>Analisi delle foto in corso…</p>
        <span>{app.analysis?.done.toLocaleString("it-IT")} di {app.analysis?.total.toLocaleString("it-IT")} foto analizzate</span>
      {:else}
        <p>Nessun duplicato</p>
        <span>Le foto uguali o quasi uguali compaiono qui dopo l'analisi della libreria.</span>
      {/if}
    </div>
  {:else}
    <div class="intro">
      <p>
        Unendo un gruppo resta solo la foto da tenere, con album, preferito e testi delle altre.
        Le copie vanno in Eliminati di recente.
        {#if running}
          <br />Analisi in corso: {app.analysis?.done.toLocaleString("it-IT")} di {app.analysis?.total.toLocaleString("it-IT")} foto.
        {/if}
      </p>
      <span role="status">{busy ? `Unione in corso… ${merged.toLocaleString("it-IT")}` : plural(groups.length, "gruppo", "gruppi")}</span>
      <button class="btn" disabled={busy} onclick={mergeAll}>Unisci tutti</button>
    </div>
    {#each groups.slice(0, limit) as g (g.key)}
      {@const keep = keepOf(g)}
      <section aria-label="Gruppo di {g.list.length} foto simili" use:near={() => loadDetails(g)}>
        <div class="photos">
          {#each g.list as a, i (a.id)}
            {@const d = details.get(a.id)}
            {@const name = docs.byId.get(a.id)?.n ?? d?.name ?? ""}
            <div class="photo" class:keep={a === keep}>
              <div class="pic"><Thumb asset={a} px={240} fit onclick={() => onopen(g.list, i)} /></div>
              <label>
                <input
                  type="radio"
                  name="keep-{g.key}"
                  checked={a === keep}
                  disabled={busy}
                  onchange={() => chosen.set(g.key, a.id)}
                />
                {a === keep ? "Da tenere" : "Tieni questa"}
              </label>
              <span class="name" title={name}>{name}</span>
              <span>{a.w} × {a.h}{#if d}&nbsp;· {bytes(d.size)}{/if}</span>
              <span>{a.f & F.NODATE ? "Senza data" : `${dayLabel(a.t)}, ${timeLabel(a.t)}`}</span>
            </div>
          {/each}
        </div>
        <div class="actions">
          <button class="btn" disabled={busy} onclick={() => notDuplicates(g)}>Non sono duplicati</button>
          <button class="btn primary" disabled={busy} onclick={() => merge([g])}>Unisci</button>
        </div>
      </section>
    {/each}
    {#if groups.length > limit}
      <!-- la chiave ricrea la sentinella a ogni blocco, così torna a osservare -->
      {#key limit}
        <div class="sentinel" use:near={() => (limit += BLOCK)}></div>
      {/key}
    {/if}
  {/if}
</div>

<style>
  .scroller {
    position: absolute;
    inset: 0;
    overflow-y: auto;
    padding: 68px 28px 40px;
  }
  .intro {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-bottom: 8px;
    font-size: 13px;
    color: var(--text-2);
  }
  .intro p {
    flex: 1;
    margin: 0;
    max-width: 620px;
  }
  .intro span {
    margin-left: auto;
    white-space: nowrap;
  }
  .btn {
    white-space: nowrap;
  }
  .btn:disabled {
    opacity: 0.45;
  }
  section {
    display: flex;
    align-items: flex-end;
    gap: 20px;
    padding: 18px 0;
    border-top: 1px solid var(--line);
  }
  .photos {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 18px;
  }
  .photo {
    width: 190px;
    display: flex;
    flex-direction: column;
    gap: 1px;
    font-size: 12px;
    color: var(--text-2);
  }
  .pic {
    height: 190px;
    border-radius: 8px;
    overflow: hidden;
    background: var(--bg-elev);
    border: 2px solid transparent;
  }
  .keep .pic {
    border-color: var(--accent);
  }
  label {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 0 3px;
    font-size: 13px;
    font-weight: 500;
    color: var(--text);
  }
  label input {
    margin: 0;
    accent-color: var(--accent);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .actions .btn {
    justify-content: center;
  }
  .sentinel {
    height: 1px;
  }
  .empty {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    color: var(--text-3);
    text-align: center;
  }
  .empty p {
    margin: 10px 0 0;
    font-size: 15px;
    color: var(--text-2);
  }
  .empty span {
    font-size: 12.5px;
    max-width: 340px;
  }
</style>
