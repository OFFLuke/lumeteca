// Lo sfondo della mappa delle foto. Con Internet: strade, vie ed edifici da OpenFreeMap. Senza, o se
// non lo si è scelto: la mappa di base inclusa nell'app. Le foto le disegna MapView, sopra.
import type { Map as GlMap } from "maplibre-gl";
import type { Geometry } from "geojson";
import workerUrl from "maplibre-gl/dist/maplibre-gl-worker.mjs?url";
import { offlineStyle, onlineStyle, TILES, type BasePart } from "./mapstyle";

/** numeri interi: il primo punto, poi gli spostamenti da uno all'altro (scripts/basemap.mjs) */
type Packed = { scale: number; land: number[][][]; lakes: number[][][] } & Record<"borders" | "regions" | "rivers", number[][]>;
let base: Promise<Record<BasePart, Geometry>> | null = null;

async function loadBase(): Promise<Record<BasePart, Geometry>> {
  const d = (await import("./basemap.json")).default as unknown as Packed;
  const unpack = (n: number[]) => {
    const out: [number, number][] = [];
    for (let i = 0, x = 0, y = 0; i < n.length; i += 2) out.push([(x += n[i]) / d.scale, (y += n[i + 1]) / d.scale]);
    return out;
  };
  const areas = (list: number[][][]) => ({ type: "MultiPolygon" as const, coordinates: list.map((rings) => rings.map(unpack)) });
  const lines = (list: number[][]) => ({ type: "MultiLineString" as const, coordinates: list.map(unpack) });
  // una linea troppo lunga non entra in un solo blocco della scheda grafica: coste a pezzi
  const coast = d.land.flat().flatMap((ring) => {
    const points = unpack(ring);
    return Array.from({ length: Math.ceil(points.length / 2000) }, (_, i) => points.slice(i * 2000, (i + 1) * 2000 + 1)).filter((p) => p.length > 1);
  });
  return { coast: { type: "MultiLineString", coordinates: coast }, land: areas(d.land), lakes: areas(d.lakes), borders: lines(d.borders), regions: lines(d.regions), rivers: lines(d.rivers) };
}

const RETRY = 20_000;

export interface Basemap {
  /** inquadratura in coordinate mondo (0-1) e zoom da 256 pixel; disegna subito */
  view(lon: number, lat: number, z: number): void;
  resize(): void;
  set(online: boolean, dark: boolean): void;
  destroy(): void;
}

/** `onmode`: true quando si vede la mappa dettagliata, false con quella di base. */
export async function createBasemap(el: HTMLElement, language: string, onmode: (detailed: boolean) => void): Promise<Basemap> {
  const gl = await import("maplibre-gl");
  gl.setWorkerUrl(workerUrl);
  let online = false;
  let dark = false;
  let started = false;
  let closed = false;
  let detailed: boolean | null = null;
  let checking = false;
  let timer = 0;

  const map: GlMap = new gl.Map({
    container: el,
    interactive: false,
    attributionControl: false,
    renderWorldCopies: false,
    trackResize: false,
    // l'inquadratura la decide MapView: senza, da lontano MapLibre la sposterebbe da sola
    transformConstrain: (center, zoom) => ({ center, zoom }),
    minZoom: -2,
    fadeDuration: matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : 200,
    maxZoom: 20,
  });

  const reachable = () => fetch(`${TILES}/planet`, { cache: "no-store", signal: AbortSignal.timeout(8000) }).then((r) => r.ok, () => false);

  async function show(next: boolean) {
    clearTimeout(timer);
    if (detailed !== next || !started) {
      started = true;
      detailed = next;
      onmode(next);
    }
    if (next) return void map.setStyle(onlineStyle(dark, language), { diff: false });
    if (online) timer = window.setTimeout(retry, RETRY);
    const data = await (base ??= loadBase());
    if (!closed && detailed === false) map.setStyle(offlineStyle(dark, data), { diff: false });
  }
  /** la rete è tornata? */
  async function retry() {
    clearTimeout(timer);
    if (closed || checking || !online || detailed) return;
    checking = true;
    const ok = await reachable();
    checking = false;
    if (closed || !online || detailed) return;
    if (ok) show(true);
    else timer = window.setTimeout(retry, RETRY);
  }
  // un riquadro non arrivato può essere un caso: si passa alla mappa di base solo se manca il servizio
  map.on("error", async (e) => {
    if (!detailed || checking) return void (detailed || console.warn(e.error));
    checking = true;
    const ok = await reachable();
    checking = false;
    if (!closed && !ok && detailed) show(false);
  });
  window.addEventListener("online", retry);

  return {
    view(lon, lat, z) {
      // MapLibre conta lo zoom su riquadri da 512 pixel
      map.jumpTo({ center: [lon, lat], zoom: z - 1 });
      map.redraw(); // nello stesso fotogramma delle foto, così non scivolano
    },
    resize: () => void map.resize(),
    set(o, d) {
      if (started && o === online && d === dark) return;
      [online, dark] = [o, d];
      show(online);
    },
    destroy() {
      closed = true;
      clearTimeout(timer);
      window.removeEventListener("online", retry);
      map.remove();
    },
  };
}
