<script lang="ts">
  import { F, faceUrl, type Asset } from "../lib/api";
  import { docs } from "../lib/docs.svelte";
  import { dayLongLabel, duration, timeLabel } from "../lib/format";
  import { focusPhoto, placeOf } from "../lib/places";
  import { app } from "../lib/state.svelte";
  import Icon from "../components/Icon.svelte";
  import { openPerson } from "./lists";
  import { nav } from "./nav.svelte";
  import Sheet from "./Sheet.svelte";
  import { num, tr } from "../lib/i18n";

  let { asset: a, onclose }: { asset: Asset; onclose: () => void } = $props();
  const d = $derived(docs.byId.get(a.id));
  const located = $derived(d?.lat != null && d.lon != null && (d.lat !== 0 || d.lon !== 0));
  const place = $derived(located ? placeOf(d!.lat!, d!.lon!) : null);
  const persons = $derived((docs.persons.get(a.id) ?? []).flatMap((id) => app.persons.find((p) => p.id === id) ?? []));
  const keywords = $derived((d?.keywords ?? "").split(",").map((k) => k.trim()).filter(Boolean));
  const size = $derived(
    [a.w && a.h ? `${a.w} × ${a.h}` : "", a.w && a.h && !a.k ? `${num((a.w * a.h) / 1e6, 1)} MP` : "", a.k ? duration(a.d) : ""]
      .filter(Boolean).join(" · "),
  );

  function toMap() {
    focusPhoto.id = a.id;
    onclose();
    nav.goTab("map");
  }
</script>

<Sheet title={tr("Informazioni")} {onclose}>
  {#if d?.title}<h3>{d.title}</h3>{/if}
  {#if d?.caption}<p class="caption">{d.caption}</p>{/if}
  <dl>
    <div>
      <dt><Icon name="calendar" size={20} /><span class="sr">{tr("Data")}</span></dt>
      <dd>{#if a.f & F.NODATE}{tr("Senza data")}<small>{tr("Data suggerita: {0}", `${dayLongLabel(a.t)}, ${timeLabel(a.t)}`)}</small>{:else}{dayLongLabel(a.t)}<small>{timeLabel(a.t)}</small>{/if}</dd>
    </div>
    {#if located}
      <div>
        <dt><Icon name="map" size={20} /><span class="sr">{tr("Luogo")}</span></dt>
        <dd>{place?.city ?? tr("Posizione registrata")}{#if place?.country}<small>{place.country}</small>{/if}</dd>
        <button onclick={toMap}>{tr("Mostra sulla mappa")}</button>
      </div>
    {/if}
    {#if d?.cam}
      <div><dt>
        <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" aria-hidden="true">
          <path d="M4 7.5h3.2l1.6-2.5h6.4l1.6 2.5H20a1.5 1.5 0 0 1 1.5 1.5v9A1.5 1.5 0 0 1 20 19.5H4A1.5 1.5 0 0 1 2.5 18V9A1.5 1.5 0 0 1 4 7.5z" /><circle cx="12" cy="13" r="3.6" />
        </svg><span class="sr">{tr("Fotocamera")}</span></dt><dd>{d.cam}</dd></div>
    {/if}
    <div>
      <dt><Icon name={a.k ? "video" : "library"} size={20} /><span class="sr">{tr("File")}</span></dt>
      <dd class="file">{d?.n ?? ""}<small>{size}</small></dd>
    </div>
    {#if keywords.length}
      <div><dt><Icon name="tag" size={20} /><span class="sr">{tr("Parole chiave")}</span></dt><dd>{keywords.join(", ")}</dd></div>
    {/if}
  </dl>
  {#if persons.length}
    <h4>{tr("Persone")}</h4>
    <div class="people">
      {#each persons as p (p.id)}
        <button onclick={() => { onclose(); openPerson(p); }} aria-label={p.name ?? tr("Persona senza nome")}>
          <span>{#if p.cover != null}<img src={faceUrl(p.cover)} alt="" />{/if}</span>{p.name ?? ""}
        </button>
      {/each}
    </div>
  {/if}
</Sheet>

<style>
  h3 {
    margin: 0 0 4px;
    font-size: 18px;
  }
  .caption {
    margin: 0 0 10px;
    white-space: pre-line;
  }
  dl {
    margin: 0;
  }
  dl > div {
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 54px;
    border-bottom: 1px solid var(--line);
  }
  dt {
    display: grid;
    color: var(--accent);
  }
  dd {
    flex: 1;
    min-width: 0;
    margin: 0;
    padding: 8px 0;
  }
  .file {
    overflow-wrap: anywhere;
  }
  small {
    display: block;
    font-size: 13px;
    color: var(--text-2);
  }
  dl button {
    min-height: 44px;
    font-size: 15px;
    color: var(--accent);
  }
  h4 {
    margin: 18px 0 8px;
    font-size: 15px;
  }
  .people {
    display: flex;
    gap: 14px;
    overflow-x: auto;
  }
  .people button {
    flex: none;
    width: 68px;
    font-size: 13px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .people span {
    display: block;
    height: 68px;
    margin-bottom: 4px;
    border-radius: 50%;
    overflow: hidden;
    background: var(--tile);
  }
  .people img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
