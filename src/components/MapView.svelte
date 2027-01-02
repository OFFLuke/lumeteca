<script lang="ts" module>
  import { CITIES, type City } from "../lib/places";

  // Coordinate "mondo": Mercatore da 0 a 1, largo 256·2^zoom pixel sullo schermo.
  const mx = (lon: number) => (lon + 180) / 360;
  const my = (lat: number) => {
    const s = Math.sin((Math.max(-85.05, Math.min(85.05, lat)) * Math.PI) / 180);
    return 0.5 - Math.log((1 + s) / (1 - s)) / (4 * Math.PI);
  };
  const latOf = (y: number) => (Math.atan(Math.sinh(Math.PI * (1 - 2 * y))) * 180) / Math.PI;

  interface Label {
    c: City;
    x: number;
    y: number;
    /** mezza larghezza del nome */
    w: number;
  }
  const labelSets = new Map<number, Label[]>();
  const widths = new Map<City, number>();
  const LABEL_FONT = '500 12px "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif';

  /** Nomi che a questo zoom non si toccano, dai più grandi: scelti una volta, così trascinando non cambiano. */
  function labelsAt(level: number, ctx: CanvasRenderingContext2D) {
    let set = labelSets.get(level);
    if (set) return set;
    set = [];
    ctx.font = LABEL_FONT;
    const s = 256 * 2 ** level;
    const cells = new Map<number, Label[]>();
    const CELL = 200; // più largo di ogni nome
    for (const c of CITIES) {
      // i paesini solo da vicino, altrimenti riempiono i vuoti della mappa
      if (level < 9 && c.pop < [1000, 1000, 1000, 1000, 500, 200, 80, 25, 5][level]) break;
      let w = widths.get(c);
      if (!w) widths.set(c, (w = ctx.measureText(c.city).width / 2));
      const l = { c, x: mx(c.lon), y: my(c.lat), w };
      const gx = Math.floor((l.x * s) / CELL);
      const gy = Math.floor((l.y * s) / CELL);
      let free = true;
      for (let i = -1; free && i <= 1; i++)
        for (let j = -1; free && j <= 1; j++)
          for (const o of cells.get((gx + i) * 1e7 + gy + j) ?? [])
            if (Math.abs(o.x - l.x) * s < o.w + w + 14 && Math.abs(o.y - l.y) * s < 30) {
              free = false;
              break;
            }
      if (!free) continue;
      set.push(l);
      const key = gx * 1e7 + gy;
      const list = cells.get(key);
      if (list) list.push(l);
      else cells.set(key, [l]);
    }
    labelSets.set(level, set);
    return set;
  }
</script>

<script lang="ts">
  // Mappa delle foto. Lo sfondo è in lib/basemap.ts; qui foto, gesti ed elenco dei luoghi.
  // Le foto e le loro posizioni non escono dal PC: dalla rete arrivano solo i riquadri della mappa.
  import { onMount, untrack } from "svelte";
  import { thumbUrl, type Asset } from "../lib/api";
  import type { Basemap } from "../lib/basemap";
  import { docs, docsVersion } from "../lib/docs.svelte";
  import { plural } from "../lib/format";
  import { background, CREDITS } from "../lib/mapstyle";
  import { focusPhoto, placeOf } from "../lib/places";
  import { app, shown } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Thumb from "./Thumb.svelte";
  import { language, num, tr } from "../lib/i18n";

  let { onopen }: { onopen: (list: Asset[], index: number) => void } = $props();

  interface Point {
    a: Asset;
    lat: number;
    lon: number;
    x: number;
    y: number;
  }
  interface Group {
    x: number;
    y: number;
    /** indici in `points` */
    ids: number[];
  }
  interface PlaceRow {
    name: string;
    country: string;
    points: Point[];
  }

  const TOP = 52; // barra dell'app
  const PANEL = 300;
  const MAX_Z = 18;
  const THUMB = 54;
  const CELL = 76;
  const NARROW = 720;

  /** foto con posizione, dalla più recente */
  const points = $derived.by(() => {
    docsVersion();
    const out: Point[] = [];
    for (const a of app.assets) {
      if (!shown(a)) continue;
      const d = docs.byId.get(a.id);
      if (!d || d.lat == null || d.lon == null || (d.lat === 0 && d.lon === 0)) continue;
      out.push({ a, lat: d.lat, lon: d.lon, x: mx(d.lon), y: my(d.lat) });
    }
    return out.sort((p, q) => q.a.t - p.a.t);
  });

  const places = $derived.by(() => {
    const rows = new Map<string, PlaceRow>();
    for (const p of points) {
      const place = placeOf(p.lat, p.lon);
      const key = place ? `${place.city}|${place.country}` : "";
      const row = rows.get(key);
      if (row) row.points.push(p);
      else rows.set(key, { name: place?.city ?? tr("Altri luoghi"), country: place?.country ?? "", points: [p] });
    }
    return [...rows.values()].sort((a, b) => b.points.length - a.points.length);
  });

  // ------------------------------------------------------------ inquadratura

  let canvas: HTMLCanvasElement;
  let backdrop: HTMLElement;
  let basemap: Basemap | null = null;
  /** si vede la mappa dettagliata? `null` finché lo sfondo non è pronto */
  let detailed = $state<boolean | null>(null);
  /** mappa dettagliata da Internet: la si sceglie, perché il servizio vede le zone guardate */
  const ONLINE = "foto.onlineMap";
  let online = $state(saved());

  function saved(): boolean | null {
    try {
      const v = localStorage.getItem(ONLINE);
      return v === null ? null : v === "1";
    } catch {
      return null;
    }
  }
  function setOnline(on: boolean) {
    online = on;
    try {
      localStorage.setItem(ONLINE, on ? "1" : "0");
    } catch {}
    basemap?.set(on, dark());
  }
  // alla prima apertura si chiede
  let asking = $state(saved() === null);
  const dark = () => matchMedia("(prefers-color-scheme: dark)").matches;
  let width = $state(0);
  let height = $state(0);
  let cx = 0.5;
  let cy = 0.35;
  let z = 2;
  let placed = false;
  let flight: { from: [number, number, number]; to: [number, number, number]; start: number } | null = null;

  const narrow = $derived(width > 0 && width < NARROW);

  function clamp(x: number, y: number, zoom: number): [number, number, number] {
    zoom = Math.max(Math.log2(Math.max(width, height, 256) / 256), Math.min(MAX_Z, zoom));
    const s = 256 * 2 ** zoom;
    const hx = Math.min(0.5, width / 2 / s);
    const hy = Math.min(0.5, height / 2 / s);
    return [Math.max(hx, Math.min(1 - hx, x)), Math.max(hy, Math.min(1 - hy, y)), zoom];
  }

  function jump(x: number, y: number, zoom: number) {
    flight = null;
    [cx, cy, z] = clamp(x, y, zoom);
    redraw();
  }

  function fly(x: number, y: number, zoom: number) {
    const to = clamp(x, y, zoom);
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return jump(...to);
    flight = { from: [cx, cy, z], to, start: performance.now() };
    redraw();
  }

  /** zoom tenendo fermo il punto dello schermo (px, py) */
  function zoomAt(px: number, py: number, dz: number, smooth: boolean) {
    // pressioni ripetute si sommano alla destinazione, non al punto a metà strada
    const [x, y, z0] = smooth && flight ? flight.to : [cx, cy, z];
    const z1 = clamp(x, y, z0 + dz)[2];
    const k = 1 / (256 * 2 ** z0) - 1 / (256 * 2 ** z1);
    (smooth ? fly : jump)(x + (px - width / 2) * k, y + (py - height / 2) * k, z1);
  }

  const zoomBy = (dz: number) => zoomAt(width / 2, height / 2, dz, true);

  function panBy(dx: number, dy: number) {
    const [x, y, z0] = flight?.to ?? [cx, cy, z];
    const s = 256 * 2 ** z0;
    fly(x + dx / s, y + dy / s, z0);
  }

  /** inquadratura che contiene questi punti nella parte libera della mappa */
  function frame(pts: Point[], maxZ: number): [number, number, number] {
    let x0 = 1, y0 = 1, x1 = 0, y1 = 0;
    for (const p of pts) {
      x0 = Math.min(x0, p.x);
      x1 = Math.max(x1, p.x);
      y0 = Math.min(y0, p.y);
      y1 = Math.max(y1, p.y);
    }
    const right = panel && !narrow ? PANEL + 12 : 0;
    const bottom = panel && narrow ? height * 0.45 : 0;
    const w = Math.max(80, width - right - 120);
    const h = Math.max(80, height - TOP - bottom - 110);
    const zoom = Math.min(maxZ, Math.log2(Math.min(w / Math.max(x1 - x0, 1e-9), h / Math.max(y1 - y0, 1e-9)) / 256));
    const s = 256 * 2 ** zoom;
    return [(x0 + x1) / 2 + right / 2 / s, (y0 + y1) / 2 + (bottom - TOP) / 2 / s, zoom];
  }

  function frameAll(): [number, number, number] {
    const all = frame(points, 13);
    if (all[2] >= 4) return all;
    // foto in mezzo mondo: si parte dalla zona che ne ha più della metà, se c'è
    const main = groupsAt(3).reduce((a, b) => (b.ids.length > a.ids.length ? b : a));
    if (main.ids.length * 2 <= points.length) return all;
    return frame(points.filter((p) => Math.hypot(p.x - main.x, p.y - main.y) < 0.03), 13);
  }

  /** la foto chiesta dal visore ("Mostra sulla mappa"), se ha una posizione */
  function takeFocus() {
    const p = focusPhoto.id == null ? undefined : points.find((p) => p.a.id === focusPhoto.id);
    focusPhoto.id = null;
    return p;
  }

  $effect(() => {
    void width, height;
    basemap?.resize();
  });

  $effect(() => {
    if (!width || !height || !points.length) {
      redraw();
      return;
    }
    untrack(() => {
      groups.clear();
      hits = [];
      if (!placed) {
        placed = true;
        const p = takeFocus();
        jump(...(p ? frame([p], 15) : frameAll()));
      } else jump(cx, cy, z); // rientra nei limiti se la finestra è cambiata
    });
  });

  // la mappa resta sotto il visore: la richiesta può arrivare anche quando si chiude
  $effect(() => {
    if (app.viewer) return;
    untrack(() => {
      if (!placed || focusPhoto.id == null) return;
      const p = takeFocus();
      if (p) fly(...frame([p], 15));
    });
  });

  // ----------------------------------------------------------- raggruppamento

  const groups = new Map<number, Group[]>();

  /** Gruppi per mezzo livello di zoom: si calcolano una volta e trascinando si ridisegnano soltanto. */
  function groupsAt(level: number) {
    let out = groups.get(level);
    if (out) return out;
    const s = 256 * 2 ** level;
    const cells = new Map<number, Group>();
    points.forEach((p, i) => {
      const key = Math.floor((p.x * s) / CELL) * 2 ** 21 + Math.floor((p.y * s) / CELL);
      const g = cells.get(key);
      if (g) {
        g.x += p.x;
        g.y += p.y;
        g.ids.push(i);
      } else cells.set(key, { x: p.x, y: p.y, ids: [i] });
    });
    for (const g of cells.values()) {
      g.x /= g.ids.length;
      g.y /= g.ids.length;
    }
    // due celle vicine possono avere il centro quasi nello stesso punto: la più piccola confluisce
    out = [];
    const near = new Map<number, Group[]>();
    for (const g of [...cells.values()].sort((a, b) => b.ids.length - a.ids.length)) {
      const gx = Math.floor((g.x * s) / CELL);
      const gy = Math.floor((g.y * s) / CELL);
      let into: Group | undefined;
      for (let i = -1; !into && i <= 1; i++)
        for (let j = -1; !into && j <= 1; j++)
          into = near.get((gx + i) * 2 ** 21 + gy + j)?.find((o) => Math.hypot(o.x - g.x, o.y - g.y) * s < THUMB + 8);
      if (into) {
        for (const id of g.ids) into.ids.push(id);
        continue;
      }
      out.push(g);
      const key = gx * 2 ** 21 + gy;
      const list = near.get(key);
      if (list) list.push(g);
      else near.set(key, [g]);
    }
    for (const g of out) g.ids.sort((a, b) => a - b); // la prima è la più recente
    groups.set(level, out);
    return out;
  }

  // --------------------------------------------------------------- miniature

  const images = new Map<number, HTMLImageElement>();

  function image(a: Asset) {
    let img = images.get(a.id);
    if (img) images.delete(a.id); // la rimette in fondo: usata adesso
    else {
      img = new Image();
      img.onload = redraw;
      img.src = thumbUrl(a, THUMB * devicePixelRatio);
    }
    images.set(a.id, img);
    if (images.size > 400) images.delete(images.keys().next().value!);
    return img;
  }

  // ---------------------------------------------------------------- disegno

  const LIGHT = { grid: "rgba(0,0,0,0.07)", text: "#3c3c43", halo: "rgba(255,255,255,0.85)", tile: "#dcdce1", border: "#fff" };
  const DARK = { grid: "rgba(255,255,255,0.07)", text: "#dcdce0", halo: "rgba(20,22,26,0.85)", tile: "#4a4a4e", border: "#f5f5f7" };

  let hits: { g: Group; x: number; y: number }[] = [];
  let raf = 0;

  function redraw() {
    raf ||= requestAnimationFrame(draw);
  }

  function draw(now: number) {
    raf = 0;
    if (!canvas || !width || !height) return;
    if (flight) {
      const { from, to, start } = flight;
      const t = Math.min(1, Math.max(0, (now - start) / 280));
      const e = 1 - (1 - t) ** 3;
      z = from[2] + (to[2] - from[2]) * e;
      // zoomando, la posizione segue la scala: il punto sotto il puntatore resta fermo
      const k = Math.abs(to[2] - from[2]) < 0.01 ? e : (2 ** -z - 2 ** -from[2]) / (2 ** -to[2] - 2 ** -from[2]);
      cx = from[0] + (to[0] - from[0]) * k;
      cy = from[1] + (to[1] - from[1]) * k;
      if (t < 1) redraw();
      else flight = null;
    }

    const dpr = devicePixelRatio;
    const w = Math.round(width * dpr);
    const h = Math.round(height * dpr);
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    const ctx = canvas.getContext("2d")!;
    const c = dark() ? DARK : LIGHT;
    const s = 256 * 2 ** z;
    const left = width / 2 - cx * s;
    const top = height / 2 - cy * s;

    basemap?.view(cx * 360 - 180, latOf(cy), z);
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, w, h);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    // da vicino i contorni della mappa di base, precisi solo a qualche centinaio di metri, sarebbero
    // sbagliati: sfumano in una griglia
    const near = detailed === false ? Math.max(0, Math.min(1, (z - 11.5) / 1.5)) : 0;
    if (near > 0) {
      ctx.globalAlpha = near;
      ctx.fillStyle = background(c === DARK);
      ctx.fillRect(0, 0, width, height);
      const step = 2 ** -(Math.floor(z) + 1);
      ctx.beginPath();
      for (let i = Math.ceil(-left / s / step); i * step * s + left < width; i++) {
        const x = Math.round((i * step * s + left) * dpr) / dpr;
        ctx.moveTo(x, 0);
        ctx.lineTo(x, height);
      }
      for (let i = Math.ceil(-top / s / step); i * step * s + top < height; i++) {
        const y = Math.round((i * step * s + top) * dpr) / dpr;
        ctx.moveTo(0, y);
        ctx.lineTo(width, y);
      }
      ctx.lineWidth = 1;
      ctx.strokeStyle = c.grid;
      ctx.stroke();
      ctx.globalAlpha = 1;
    }

    hits = [];
    for (const g of groupsAt(Math.floor(z * 2) / 2)) {
      const x = g.x * s + left;
      const y = g.y * s + top;
      if (x > -THUMB && y > -THUMB && x < width + THUMB && y < height + THUMB) hits.push({ g, x, y });
    }

    ctx.font = LABEL_FONT;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.lineJoin = "round";
    // la mappa dettagliata ha già i suoi nomi
    for (const l of detailed === false ? labelsAt(Math.floor(z), ctx) : []) {
      const x = l.x * s + left;
      const y = l.y * s + top;
      if (x < -100 || y < -20 || x > width + 100 || y > height + 20) continue;
      if (hits.some((o) => Math.abs(o.x - x) < THUMB / 2 + l.w + 4 && y + 20 > o.y - THUMB / 2 - 8 && y - 4 < o.y + THUMB / 2 + 4)) continue;
      ctx.lineWidth = 3;
      ctx.strokeStyle = c.halo;
      ctx.fillStyle = c.text;
      ctx.beginPath();
      ctx.arc(x, y, 2.2, 0, 7);
      ctx.stroke();
      ctx.fill();
      ctx.strokeText(l.c.city, x, y + 12);
      ctx.fillText(l.c.city, x, y + 12);
    }

    hits.sort((a, b) => a.y - b.y); // quelle più in basso stanno sopra
    for (const { g, x, y } of hits) drawGroup(ctx, c, g, x, y);
    drawScale(ctx, c);
  }

  function drawGroup(ctx: CanvasRenderingContext2D, c: typeof LIGHT, g: Group, x: number, y: number) {
    const r = THUMB / 2;
    ctx.save();
    ctx.shadowColor = "rgba(0,0,0,0.35)";
    ctx.shadowBlur = 7;
    ctx.shadowOffsetY = 2;
    ctx.fillStyle = c.border;
    ctx.beginPath();
    ctx.roundRect(x - r, y - r, THUMB, THUMB, 9);
    ctx.fill();
    ctx.restore();

    const img = image(points[g.ids[0]].a);
    ctx.save();
    ctx.beginPath();
    ctx.roundRect(x - r + 2.5, y - r + 2.5, THUMB - 5, THUMB - 5, 7);
    ctx.clip();
    ctx.fillStyle = c.tile;
    ctx.fillRect(x - r, y - r, THUMB, THUMB);
    if (img.complete && img.naturalWidth) {
      const side = Math.min(img.naturalWidth, img.naturalHeight);
      ctx.drawImage(img, (img.naturalWidth - side) / 2, (img.naturalHeight - side) / 2, side, side, x - r, y - r, THUMB, THUMB);
    }
    ctx.restore();

    if (g.ids.length < 2) return;
    const text = num(g.ids.length);
    ctx.font = '600 11.5px "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif';
    const bw = Math.max(20, ctx.measureText(text).width + 12);
    ctx.fillStyle = "#0071e3";
    ctx.beginPath();
    ctx.roundRect(x + r + 6 - bw, y - r - 7, bw, 20, 10);
    ctx.fill();
    ctx.fillStyle = "#fff";
    ctx.fillText(text, x + r + 6 - bw / 2, y - r + 3.5);
  }

  function drawScale(ctx: CanvasRenderingContext2D, c: typeof LIGHT) {
    if (z < 4) return; // su scala mondiale cambia troppo con la latitudine
    const m = (40075016 * Math.cos((latOf(cy) * Math.PI) / 180)) / (256 * 2 ** z);
    const max = m * 110;
    const unit = 10 ** Math.floor(Math.log10(max));
    const len = unit * (max >= 5 * unit ? 5 : max >= 2 * unit ? 2 : 1);
    const px = len / m;
    const x = 58;
    const y = height - 18;
    ctx.beginPath();
    ctx.moveTo(x, y - 5);
    ctx.lineTo(x, y);
    ctx.lineTo(x + px, y);
    ctx.lineTo(x + px, y - 5);
    ctx.strokeStyle = c.halo;
    ctx.lineWidth = 4;
    ctx.stroke();
    ctx.strokeStyle = c.text;
    ctx.lineWidth = 1.5;
    ctx.stroke();
    ctx.font = LABEL_FONT;
    const text = len >= 1000 ? `${num(len / 1000)} km` : `${len} m`;
    ctx.lineWidth = 3;
    ctx.strokeStyle = c.halo;
    ctx.strokeText(text, x + px / 2, y - 12);
    ctx.fillStyle = c.text;
    ctx.fillText(text, x + px / 2, y - 12);
  }

  // ----------------------------------------------- mouse, dita e tastiera

  /** dita (o mouse) sulla mappa, in ordine di arrivo */
  const pointers = new Map<number, { x: number; y: number }>();
  /** partenza del gesto: il punto del mondo (wx, wy) resta sotto il dito, o a metà tra due */
  let gesture: { x: number; y: number; dist: number; wx: number; wy: number; z: number; moved: boolean } | null = null;
  let openedGroup = false;
  let touch = false;
  let lastTap = { t: 0, x: 0, y: 0 };

  function hit(e: MouseEvent) {
    for (let i = hits.length - 1; i >= 0; i--) {
      const o = hits[i];
      if (Math.abs(e.offsetX - o.x) <= THUMB / 2 + 2 && Math.abs(e.offsetY - o.y) <= THUMB / 2 + 2) return o.g;
    }
  }

  /** punto medio e distanza delle prime due dita; con una sola la distanza è fissa */
  function grip() {
    const [a, b = a] = pointers.values();
    return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, dist: a === b ? 1 : Math.max(20, Math.hypot(a.x - b.x, a.y - b.y)) };
  }

  /** (ri)comincia dalle dita appoggiate adesso; `moved`: non è più un tocco semplice */
  function begin(moved: boolean) {
    if (!pointers.size) {
      gesture = null;
      return;
    }
    const g = grip();
    const s = 256 * 2 ** z;
    gesture = { ...g, wx: cx + (g.x - width / 2) / s, wy: cy + (g.y - height / 2) / s, z, moved };
  }

  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    if (e.isPrimary) pointers.clear(); // nessun altro dito: eventuali resti sono di gesti interrotti
    canvas.setPointerCapture(e.pointerId);
    flight = null;
    touch = e.pointerType === "touch";
    pointers.set(e.pointerId, { x: e.offsetX, y: e.offsetY });
    begin(pointers.size > 1);
  }

  function move(e: PointerEvent) {
    const p = pointers.get(e.pointerId);
    if (!p || !gesture) {
      if (!gesture) canvas.style.cursor = hit(e) ? "pointer" : "";
      return;
    }
    p.x = e.offsetX;
    p.y = e.offsetY;
    const g = grip();
    // un dito che tocca trema più di un mouse
    if (!gesture.moved && Math.hypot(g.x - gesture.x, g.y - gesture.y) < (touch ? 8 : 4)) return;
    gesture.moved = true;
    canvas.style.cursor = "grabbing";
    const zoom = clamp(cx, cy, gesture.z + Math.log2(g.dist / gesture.dist))[2];
    const s = 256 * 2 ** zoom;
    jump(gesture.wx - (g.x - width / 2) / s, gesture.wy - (g.y - height / 2) / s, zoom);
  }

  function up(e: PointerEvent) {
    if (!pointers.delete(e.pointerId) || !gesture) return;
    const { moved } = gesture;
    // finito un pizzico, il dito rimasto continua a trascinare
    begin(true);
    if (gesture) return;
    canvas.style.cursor = "";
    const tap = lastTap;
    lastTap = { t: 0, x: 0, y: 0 };
    if (moved || e.type !== "pointerup") return;
    const g = hit(e);
    openedGroup = !!g;
    if (g) return openGroup(g);
    if (!touch) return;
    // il doppio tocco si riconosce qui: `dblclick` sui telefoni non è affidabile
    if (e.timeStamp - tap.t < 320 && Math.hypot(e.offsetX - tap.x, e.offsetY - tap.y) < 40) zoomAt(e.offsetX, e.offsetY, 1, true);
    else lastTap = { t: e.timeStamp, x: e.offsetX, y: e.offsetY };
  }

  function openGroup(g: Group) {
    const pts = g.ids.map((i) => points[i]);
    if (pts.length === 1) return onopen([pts[0].a], 0);
    const xs = pts.map((p) => p.x);
    const ys = pts.map((p) => p.y);
    const span = Math.max(Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys));
    // nello stesso punto anche allo zoom massimo: si mostrano tutte di fianco
    if (span * 256 * 2 ** MAX_Z < CELL || z >= MAX_Z) showPhotos(placeOf(pts[0].lat, pts[0].lon)?.city ?? tr("Foto in questo punto"), pts);
    else fly(...frame(pts, MAX_Z));
  }

  function wheel(e: WheelEvent) {
    e.preventDefault();
    const d = e.deltaMode ? e.deltaY * 33 : e.deltaY;
    // con il pizzico sul trackpad (ctrl) gli scatti sono molto più piccoli
    zoomAt(e.offsetX, e.offsetY, Math.max(-1, Math.min(1, -d * (e.ctrlKey ? 0.012 : 0.004))), false);
    if (gesture) begin(gesture.moved);
  }

  function key(e: KeyboardEvent) {
    if (app.viewer || e.ctrlKey || e.altKey || e.metaKey) return;
    if (e.key === "ArrowLeft") panBy(-140, 0);
    else if (e.key === "ArrowRight") panBy(140, 0);
    else if (e.key === "ArrowUp") panBy(0, -140);
    else if (e.key === "ArrowDown") panBy(0, 140);
    else if (e.key === "+" || e.key === "=") zoomBy(1);
    else if (e.key === "-") zoomBy(-1);
    else return;
    e.preventDefault();
  }

  // ---------------------------------------------------------------- pannello

  /** "places" = elenco dei luoghi; altrimenti le foto di un luogo */
  let panel = $state.raw<null | "places" | { title: string; ids: Set<number> }>(null);
  let body = $state<HTMLElement>();
  let bodyW = $state(0);
  let bodyH = $state(0);
  let scroll = $state(0);

  // ricalcolate dai punti: le foto eliminate o nascoste nel frattempo spariscono
  const photos = $derived.by(() => {
    if (!panel || panel === "places") return [];
    const { ids } = panel;
    return points.filter((p) => ids.has(p.a.id)).map((p) => p.a);
  });
  const COLS = 3;
  const tile = $derived(Math.max(1, (bodyW - 2 * (COLS - 1)) / COLS));
  const first = $derived(Math.max(0, Math.floor(scroll / (tile + 2)) - 1) * COLS);
  const last = $derived((Math.ceil((scroll + bodyH) / (tile + 2)) + 1) * COLS);

  let section = $state<HTMLElement>();
  let openBtn = $state<HTMLElement>();
  let panelUsed = false;
  // il pulsante appena premuto sparisce col vecchio contenuto: da tastiera si deve restare nel pannello
  $effect(() => {
    if (panel) panelUsed = true;
    if (panelUsed && document.activeElement === document.body) (section ?? openBtn)?.focus({ preventScroll: true });
  });

  function showPhotos(title: string, pts: Point[]) {
    panel = { title, ids: new Set(pts.map((p) => p.a.id)) };
    scroll = 0;
    body?.scrollTo(0, 0);
  }

  function goPlace(row: PlaceRow) {
    showPhotos(row.name, row.points);
    if (row.country) fly(...frame(row.points, 13));
  }

  function panelKey(e: KeyboardEvent) {
    if (e.key !== "Escape" || app.viewer) return;
    e.preventDefault();
    panel = panel === "places" ? null : "places";
  }

  onMount(() => {
    canvas.addEventListener("wheel", wheel, { passive: false });
    const scheme = matchMedia("(prefers-color-scheme: dark)");
    const recolor = () => {
      basemap?.set(!!online, dark());
      redraw();
    };
    scheme.addEventListener("change", recolor);
    let gone = false;
    import("../lib/basemap")
      .then((m) => m.createBasemap(backdrop, language, (d) => ((detailed = d), redraw())))
      .then((b) => {
        if (gone) return b.destroy();
        basemap = b;
        b.set(!!online, dark());
        redraw();
      })
      .catch((e) => {
        console.error(e); // senza WebGL restano nomi e foto
        detailed = false;
        redraw();
      });
    // cambia anche spostando la finestra su uno schermo con un'altra scala
    window.addEventListener("resize", redraw);
    return () => {
      cancelAnimationFrame(raf);
      gone = true;
      basemap?.destroy();
      scheme.removeEventListener("change", recolor);
      window.removeEventListener("resize", redraw);
    };
  });
</script>

<div class="map" bind:clientWidth={width} bind:clientHeight={height}>
  <div class="backdrop" bind:this={backdrop} aria-hidden="true"></div>
  <!-- svelte-ignore a11y_no_interactive_element_to_noninteractive_role -->
  <canvas
    bind:this={canvas}
    tabindex="0"
    role="application"
    aria-label={tr("Mappa delle foto. Frecce per spostarsi, più e meno per lo zoom; le stesse foto sono nell'elenco dei luoghi.")}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={up}
    ondblclick={(e) => !touch && !openedGroup && zoomAt(e.offsetX, e.offsetY, 1, true)}
    onkeydown={key}
  ></canvas>

  {#if detailed}<small class="credits" class:aside={panel && !narrow}>{CREDITS}</small>{/if}

  <div class="controls">
    <button class="icon-btn" class:on={online} title={tr("Mappa dettagliata")} aria-label={tr("Mappa dettagliata")} aria-pressed={!!online} onclick={() => (online === null ? (asking = true) : setOnline(!online))}><Icon name="globe" size={16} /></button>
    <button class="icon-btn" title={tr("Mostra tutte le foto")} aria-label={tr("Mostra tutte le foto")} disabled={!points.length} onclick={() => fly(...frame(points, 13))}><Icon name="map" size={16} /></button>
    <button class="icon-btn" title={tr("Ingrandisci")} aria-label={tr("Ingrandisci")} onclick={() => zoomBy(1)}><Icon name="plus" size={15} /></button>
    <button class="icon-btn" title={tr("Riduci")} aria-label={tr("Riduci")} onclick={() => zoomBy(-1)}><Icon name="minus" size={15} /></button>
  </div>

  {#if asking && points.length}
    <section class="ask" aria-label={tr("Mappa dettagliata")}>
      <strong>{tr("Mappa dettagliata")}</strong>
      <p>{tr("Strade, vie ed edifici si scaricano da OpenFreeMap mentre guardi la mappa. Il servizio vede il tuo indirizzo IP e le zone che apri, mai le tue foto.")}</p>
      <div>
        <button class="btn" onclick={() => (setOnline(false), (asking = false))}>{tr("No, grazie")}</button>
        <button class="btn primary" onclick={() => (setOnline(true), (asking = false))}>{tr("Attiva")}</button>
      </div>
    </section>
  {/if}

  {#if !points.length}
    <div class="none">
      <p>{docsVersion() ? tr("Nessuna foto con la posizione") : tr("Lettura delle posizioni…")}</p>
      {#if docsVersion()}<span>{tr("Qui compaiono le foto scattate con la localizzazione attiva.")}</span>{/if}
    </div>
  {:else if !panel}
    <button class="btn open" bind:this={openBtn} onclick={() => (panel = "places")}><Icon name="map" size={14} />{tr("Luoghi")}</button>
  {:else}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <section class="panel" class:narrow bind:this={section} tabindex="-1" aria-label={tr("Luoghi")} onkeydown={panelKey}>
      <header>
        {#if panel === "places"}
          <h2>{tr("Luoghi")}</h2>
          <span>{plural(points.length, "foto|una", "foto|più")}</span>
        {:else}
          <button class="icon-btn" title={tr("Tutti i luoghi")} aria-label={tr("Tutti i luoghi")} onclick={() => (panel = "places")}><Icon name="back" size={15} /></button>
          <h2 title={panel.title}>{panel.title}</h2>
          <span>{plural(photos.length, "foto|una", "foto|più")}</span>
        {/if}
        <button class="icon-btn" title={tr("Chiudi")} aria-label={tr("Chiudi")} onclick={() => (panel = null)}><Icon name="close" size={14} /></button>
      </header>
      {#if panel === "places"}
        <ul>
          {#each places as row (row)}
            <li>
              <button onclick={() => goPlace(row)}>
                <span class="name">{row.name}<small>{row.country}</small></span>
                <span class="count">{num(row.points.length)}</span>
              </button>
            </li>
          {/each}
        </ul>
      {:else}
        <div class="photos" bind:this={body} bind:clientWidth={bodyW} bind:clientHeight={bodyH} onscroll={() => (scroll = body!.scrollTop)}>
          <div style:height="{Math.ceil(photos.length / COLS) * (tile + 2)}px">
            {#each photos.slice(first, last) as a, i (a.id)}
              <div
                class="cell"
                style:width="{tile}px"
                style:height="{tile}px"
                style:transform="translate({((first + i) % COLS) * (tile + 2)}px, {Math.floor((first + i) / COLS) * (tile + 2)}px)"
              >
                <Thumb asset={a} px={tile} onclick={() => onopen(photos, first + i)} />
              </div>
            {/each}
          </div>
        </div>
      {/if}
    </section>
  {/if}
</div>

<style>
  .map {
    position: absolute;
    inset: 0;
    overflow: hidden;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    overflow: hidden;
  }
  .credits {
    position: absolute;
    right: 8px;
    bottom: 4px;
    font-size: 10px;
    color: var(--text-2);
    pointer-events: none;
  }
  .credits.aside {
    right: 320px;
  }
  .controls .on {
    color: var(--accent);
  }
  .ask {
    left: 50%;
    bottom: 24px;
    transform: translateX(-50%);
    width: min(420px, calc(100% - 24px));
    box-sizing: border-box;
    padding: 14px 16px;
    border-radius: 12px;
    z-index: 1;
  }
  .ask p {
    margin: 4px 0 12px;
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--text-2);
  }
  .ask div {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    touch-action: none;
    outline: none;
  }
  canvas:focus-visible {
    box-shadow: none;
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .panel {
    outline: none;
  }
  .controls,
  .panel,
  .ask,
  .open {
    position: absolute;
    background: var(--toolbar);
    backdrop-filter: blur(24px) saturate(1.8);
    border: 1px solid var(--line);
    box-shadow: var(--shadow);
  }
  .controls {
    left: 12px;
    bottom: 12px;
    display: grid;
    padding: 2px;
    border-radius: var(--radius);
  }
  .open {
    top: 64px;
    right: 14px;
  }
  .panel {
    top: 64px;
    right: 12px;
    bottom: 12px;
    width: 300px;
    display: flex;
    flex-direction: column;
    border-radius: 12px;
    overflow: hidden;
  }
  .panel.narrow {
    top: auto;
    left: 56px;
    width: auto;
    height: 45%;
  }
  header {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 8px 8px 14px;
    border-bottom: 1px solid var(--line);
  }
  header:has(.icon-btn + h2) {
    padding-left: 8px;
  }
  h2 {
    flex: 1;
    min-width: 0;
    margin: 0;
    font-size: 15px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  header span,
  .count {
    font-size: 12.5px;
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  ul {
    flex: 1;
    margin: 0;
    padding: 6px;
    list-style: none;
    overflow-y: auto;
  }
  li button {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 10px;
    border-radius: 7px;
    text-align: left;
  }
  li button:hover {
    background: var(--bg-hover);
  }
  li button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .name {
    flex: 1;
    min-width: 0;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  small {
    display: block;
    font-size: 12px;
    font-weight: 400;
    color: var(--text-2);
  }
  .photos {
    position: relative;
    flex: 1;
    overflow-y: auto;
  }
  .cell {
    position: absolute;
    top: 0;
    left: 0;
  }
  .none {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    max-width: 320px;
    padding: 18px 24px;
    border-radius: 12px;
    background: var(--toolbar);
    backdrop-filter: blur(24px) saturate(1.8);
    box-shadow: var(--shadow);
    text-align: center;
    pointer-events: none;
  }
  .none p {
    margin: 0;
    font-size: 15px;
    font-weight: 500;
  }
  .none span {
    font-size: 12.5px;
    color: var(--text-2);
  }
</style>
