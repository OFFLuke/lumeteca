// Aspetto della mappa: colori, strade e nomi, sui dati OpenStreetMap di OpenFreeMap oppure sulla
// mappa di base inclusa nell'app.
import type { ExpressionSpecification, FilterSpecification, LayerSpecification, StyleSpecification } from "maplibre-gl";
import type { Geometry } from "geojson";

export const TILES = "https://tiles.openfreemap.org";
export const CREDITS = "© OpenStreetMap · OpenMapTiles · OpenFreeMap";

const LIGHT = {
  land: "#f5f2ea", sea: "#a2d5ef", shore: "#86c0de", wood: "#c8e3b6", grass: "#d9ecc6", park: "#c2e5ac", sand: "#f5e8c4", ice: "#ffffff",
  town: "#ebe7de", campus: "#eee7da", hospital: "#f6e2df", sport: "#bfe3b0", airport: "#e2e2ea", runway: "#cfcfda",
  building: "#e6e0d5", buildingEdge: "#d8d1c4", border: "#a49eab", region: "#bdb7c3",
  casing: "#d9d2c6", street: "#ffffff", main: "#ffffff", trunk: "#ffe7a3", trunkEdge: "#e9c976", motorway: "#ffd071", motorwayEdge: "#e3ac4b",
  path: "#cfc6b6", rail: "#c2bdc4", text: "#33333a", soft: "#6c6a74", country: "#54505f", water: "#3b7ea6", green: "#3f7a3a", halo: "#ffffff", relief: 0.28,
};
const DARK: typeof LIGHT = {
  land: "#2a2b2f", sea: "#142638", shore: "#2b4459", wood: "#27352b", grass: "#2b352d", park: "#263a2b", sand: "#3a362c", ice: "#4a5057",
  town: "#313237", campus: "#35343a", hospital: "#3d3133", sport: "#2a4030", airport: "#35363f", runway: "#474955",
  building: "#3a3b41", buildingEdge: "#46474e", border: "#85818f", region: "#5d5b66",
  casing: "#222327", street: "#46484f", main: "#54565f", trunk: "#6f6442", trunkEdge: "#2a2721", motorway: "#8a7340", motorwayEdge: "#2a2721",
  path: "#4a4b51", rail: "#55565e", text: "#ececf0", soft: "#a9a9b3", country: "#c9c7d2", water: "#7fb2d3", green: "#8dbb89", halo: "#1b1c1f", relief: 0,
};

/** valore che cresce con lo zoom: zoom, valore, zoom, valore… */
const grow = (...stops: number[]): ExpressionSpecification => ["interpolate", ["exponential", 1.5], ["zoom"], ...stops] as unknown as ExpressionSpecification;
const among = (key: string, ...values: string[]): ExpressionSpecification => ["in", ["get", key], ["literal", values]];
const all = (...f: unknown[]) => ["all", ...f] as FilterSpecification;

export const background = (dark: boolean) => (dark ? DARK : LIGHT).land;

/** Mappa con strade, vie ed edifici. `language`: lingua preferita per i nomi. */
export function onlineStyle(dark: boolean, language: string): StyleSpecification {
  const c = dark ? DARK : LIGHT;
  const name: ExpressionSpecification = ["coalesce", ["get", `name:${language}`], ["get", "name:latin"], ["get", "name"]];
  const halo = { "text-halo-color": c.halo, "text-halo-width": 1.3, "text-halo-blur": 0.4 };
  const layers: LayerSpecification[] = [{ id: "background", type: "background", paint: { "background-color": c.land } }];

  const fill = (id: string, layer: string, color: string, filter?: unknown, more: object = {}, minzoom = 0) =>
    layers.push({ id, type: "fill", source: "osm", "source-layer": layer, minzoom, ...(filter ? { filter: filter as FilterSpecification } : {}), paint: { "fill-color": color, ...more } });
  const line = (id: string, layer: string, color: string, width: ExpressionSpecification | number, filter: unknown, minzoom = 0, more: object = {}, cap: "round" | "butt" = "round") =>
    layers.push({ id, type: "line", source: "osm", "source-layer": layer, minzoom, filter: filter as FilterSpecification, layout: { "line-cap": cap, "line-join": "round" }, paint: { "line-color": color, "line-width": width, ...more } });

  fill("town", "landuse", c.town, among("class", "residential", "suburb", "neighbourhood", "commercial", "industrial", "retail"), { "fill-opacity": grow(4, 0.5, 9, 1) });
  fill("ice", "landcover", c.ice, among("class", "ice"));
  fill("sand", "landcover", c.sand, among("class", "sand"));
  fill("grass", "landcover", c.grass, among("class", "grass", "farmland", "wetland"), { "fill-opacity": grow(6, 0.5, 11, 0.85) });
  fill("wood", "landcover", c.wood, among("class", "wood"), { "fill-opacity": grow(0, 0.45, 9, 0.7, 13, 0.95) });
  fill("park", "park", c.park, undefined, { "fill-opacity": grow(5, 0.35, 12, 0.5) });
  fill("garden", "landcover", c.park, among("subclass", "park", "garden", "golf_course", "recreation_ground", "village_green"), {}, 9);
  fill("campus", "landuse", c.campus, among("class", "school", "university", "college", "kindergarten"), {}, 12);
  fill("hospital", "landuse", c.hospital, ["==", ["get", "class"], "hospital"], {}, 12);
  fill("sport", "landuse", c.sport, among("class", "pitch", "playground", "stadium", "track", "cemetery", "zoo"), {}, 12);
  if (c.relief) layers.push({ id: "relief", type: "raster", source: "relief", maxzoom: 9, paint: { "raster-opacity": ["interpolate", ["linear"], ["zoom"], 0, c.relief, 5, c.relief, 8, 0], "raster-saturation": -0.3 } });

  line("stream", "waterway", c.sea, grow(8, 0.6, 14, 2.5, 18, 10), ["!=", ["get", "brunnel"], "tunnel"], 7);
  fill("water", "water", c.sea, ["!=", ["get", "brunnel"], "tunnel"], { "fill-outline-color": c.shore });
  fill("airport", "aeroway", c.airport, ["==", ["geometry-type"], "Polygon"], {}, 11);
  line("runway", "aeroway", c.runway, grow(11, 2, 17, 50), ["==", ["geometry-type"], "LineString"], 11, {}, "butt");
  fill("building", "building", c.building, undefined, { "fill-outline-color": c.buildingEdge, "fill-opacity": ["interpolate", ["linear"], ["zoom"], 13, 0, 14.5, 1] }, 13);

  // ------------------------------------------------------------------ strade
  const road = (f: unknown) => all(["==", ["geometry-type"], "LineString"], f);
  const tunnel: ExpressionSpecification = ["case", ["==", ["get", "brunnel"], "tunnel"], 0.45, 1];
  line("rail", "transportation", c.rail, grow(9, 0.6, 14, 1.6, 18, 4), road(among("class", "rail", "transit")), 9, { "line-opacity": tunnel });
  line("ferry", "transportation", c.water, 1, road(["==", ["get", "class"], "ferry"]), 7, { "line-opacity": 0.35, "line-dasharray": [4, 4] }, "butt");
  line("path", "transportation", c.path, grow(13, 0.8, 18, 3), road(among("class", "path", "track")), 13.5, { "line-dasharray": [2, 1.4] }, "butt");

  const link = (n: number): ExpressionSpecification => ["case", ["==", ["get", "ramp"], 1], n * 0.55, n];
  const wide = (...s: number[]) => ["interpolate", ["exponential", 1.5], ["zoom"], ...s.map((v, i) => (i % 2 ? link(v) : v))] as unknown as ExpressionSpecification;
  const kinds: [id: string, classes: string[], min: number, color: string, edge: string, widths: number[]][] = [
    ["service", ["service"], 14, c.street, c.casing, [14, 0.8, 16, 3, 18, 9]],
    ["minor", ["minor", "busway", "pedestrian"], 12, c.street, c.casing, [12, 0.5, 14, 2.4, 16, 7, 18, 20]],
    ["tertiary", ["tertiary"], 10, c.main, c.casing, [10, 0.5, 13, 2, 16, 10, 18, 26]],
    ["secondary", ["secondary"], 8.5, c.main, c.casing, [8, 0.4, 12, 2, 16, 13, 18, 30]],
    ["primary", ["primary"], 7, c.main, c.casing, [7, 0.4, 11, 2, 16, 15, 18, 34]],
    ["trunk", ["trunk"], 5, c.trunk, c.trunkEdge, [5, 0.4, 10, 2, 16, 17, 18, 36]],
    ["motorway", ["motorway"], 4, c.motorway, c.motorwayEdge, [4, 0.4, 8, 1.6, 12, 4.5, 16, 19, 18, 38]],
  ];
  // prima tutti i bordi, poi le strade: agli incroci non resta nessuna linea in mezzo
  for (const [id, classes, min, , edge, w] of kinds)
    line(`${id}-edge`, "transportation", edge, wide(...w.map((v, i) => (i % 2 ? v + 0.7 + v * 0.07 : v))), road(among("class", ...classes)), Math.max(min, 7.5), { "line-opacity": tunnel }, "butt");
  // da lontano le grandi strade restano in sottofondo
  const far = { "line-opacity": ["interpolate", ["linear"], ["zoom"], 5, 0.35, 8.5, 1] };
  for (const [id, classes, min, color, , w] of kinds) line(id, "transportation", color, wide(...w), road(among("class", ...classes)), min, min < 7 ? far : {});

  // ------------------------------------------------------------------ confini
  const land = ["!=", ["get", "maritime"], 1];
  line("region-border", "boundary", c.region, grow(3, 0.5, 10, 1.4), all(["==", ["get", "admin_level"], 4], land), 3.5, { "line-dasharray": [3, 2] }, "butt");
  line("border", "boundary", c.border, grow(0, 0.6, 5, 1.1, 10, 2.2), all(["==", ["get", "admin_level"], 2], land, ["!=", ["get", "disputed"], 1]));
  line("disputed", "boundary", c.border, grow(0, 0.6, 5, 1.1, 10, 2.2), all(["==", ["get", "admin_level"], 2], land, ["==", ["get", "disputed"], 1]), 0, { "line-dasharray": [2, 2] }, "butt");

  // -------------------------------------------------------------------- nomi
  type Text = { layer: string; filter: unknown; min?: number; max?: number; color: string; font?: "Regular" | "Bold" | "Italic"; size: ExpressionSpecification | number; layout?: object; paint?: object };
  const text = (id: string, o: Text) =>
    layers.push({
      id, type: "symbol", source: "osm", "source-layer": o.layer, minzoom: o.min ?? 0, maxzoom: o.max ?? 24, filter: o.filter as FilterSpecification,
      layout: { "text-field": name, "text-font": [`Noto Sans ${o.font ?? "Regular"}`], "text-size": o.size, "text-max-width": 8, ...o.layout },
      paint: { "text-color": o.color, ...halo, ...o.paint },
    });
  const along = { "symbol-placement": "line", "symbol-spacing": 320, "text-max-angle": 35 };
  const isLine = ["==", ["geometry-type"], "LineString"];

  text("water-line", { layer: "waterway", min: 11, filter: isLine, color: c.water, font: "Italic", size: 12, layout: { ...along, "text-letter-spacing": 0.08 }, paint: { "text-halo-width": 0.8 } });
  text("street", { layer: "transportation_name", min: 14.5, filter: all(isLine, among("class", "minor", "service", "track", "path")), color: c.soft, size: grow(14, 10.5, 18, 14), layout: along });
  text("road", { layer: "transportation_name", min: 12, filter: all(isLine, among("class", "primary", "secondary", "tertiary", "trunk")), color: c.text, size: grow(12, 10.5, 18, 15), layout: along });
  text("shield", { layer: "transportation_name", min: 8, filter: all(isLine, among("class", "motorway", "trunk"), ["<=", ["coalesce", ["get", "ref_length"], 9], 6]), color: c.soft, font: "Bold", size: 9.5,
    layout: { "symbol-placement": ["step", ["zoom"], "point", 11, "line"], "symbol-spacing": 420, "text-field": ["to-string", ["get", "ref"]], "text-rotation-alignment": "viewport", "text-padding": 18 } });

  const icon = (size: number) => ({
    "icon-image": ["coalesce", ["image", ["get", "subclass"]], ["image", ["get", "class"]], ["image", "dot_10"]],
    "icon-size": size, "text-anchor": "top", "text-offset": [0, 0.75], "text-optional": true, "text-padding": 4,
  });
  const point = ["==", ["geometry-type"], "Point"];
  const faded = { "icon-opacity": dark ? 0.75 : 0.85 };
  const dull = ["!", among("class", "parking", "bus", "atm", "bicycle_rental", "toilets", "drinking_water", "recycling", "waste_basket", "gate", "office")];
  text("poi-3", { layer: "poi", min: 17, filter: all(point, dull, [">=", ["get", "rank"], 20]), color: c.soft, size: 11, layout: icon(0.8), paint: faded });
  text("poi-2", { layer: "poi", min: 16, filter: all(point, dull, [">=", ["get", "rank"], 7], ["<", ["get", "rank"], 20]), color: c.soft, size: 11, layout: icon(0.85), paint: faded });
  text("poi-1", { layer: "poi", min: 14.5, filter: all(point, dull, ["<", ["get", "rank"], 7]), color: c.soft, size: 11.5, layout: icon(0.9), paint: faded });
  text("poi-park", { layer: "park", min: 9, filter: point, color: c.green, size: 11.5 });
  text("peak", { layer: "mountain_peak", min: 11, filter: all(["has", "name"]), color: c.soft, size: 10.5, layout: { "text-field": ["concat", name, "\n", ["get", "ele"], " m"] } });
  text("airport-name", { layer: "aerodrome_label", min: 10, filter: ["has", "iata"], color: c.soft, size: 11.5, layout: { ...icon(0.9), "icon-image": "airport_11" } });

  const kind = (...v: string[]) => among("class", ...v);
  text("quarter", { layer: "place", min: 12, max: 17, filter: kind("suburb", "quarter", "neighbourhood"), color: c.soft, size: grow(12, 10.5, 16, 14), layout: { "text-letter-spacing": 0.06, "text-transform": "uppercase" } });
  text("hamlet", { layer: "place", min: 12.5, filter: kind("hamlet", "isolated_dwelling", "island"), color: c.soft, size: 11 });
  text("village", { layer: "place", min: 10, filter: kind("village"), color: c.text, size: grow(10, 10.5, 16, 17) });
  text("town-name", { layer: "place", min: 7, filter: kind("town"), color: c.text, size: grow(7, 10.5, 15, 20) });
  text("state", { layer: "place", min: 4.5, max: 8, filter: kind("state"), color: c.soft, size: grow(4, 9, 7, 12.5), layout: { "text-letter-spacing": 0.12, "text-transform": "uppercase" }, paint: { "text-opacity": 0.8 } });
  text("sea", { layer: "water_name", filter: point, color: c.water, font: "Italic", size: grow(0, 10, 8, 15), layout: { "text-letter-spacing": 0.12, "text-max-width": 6 }, paint: { "text-halo-width": 0 } });
  text("sea-line", { layer: "water_name", filter: isLine, color: c.water, font: "Italic", size: 13, layout: { ...along, "text-letter-spacing": 0.15 }, paint: { "text-halo-width": 0 } });
  text("city", { layer: "place", min: 3, filter: all(kind("city"), ["!=", ["get", "capital"], 2]), color: c.text, size: grow(3, 10.5, 8, 15, 14, 24), layout: { "symbol-sort-key": ["get", "rank"] } });
  text("capital", { layer: "place", min: 3, filter: all(kind("city"), ["==", ["get", "capital"], 2]), color: c.text, font: "Bold", size: grow(3, 11, 8, 16.5, 14, 25) });
  text("country", { layer: "place", max: 8, filter: kind("country"), color: c.country, font: "Bold", size: grow(0, 9, 3, 11.5, 6, 18), layout: { "symbol-sort-key": ["get", "rank"], "text-max-width": 7 } });

  return {
    version: 8,
    sources: {
      osm: { type: "vector", url: `${TILES}/planet` },
      ...(c.relief && { relief: { type: "raster", tiles: [`${TILES}/natural_earth/ne2sr/{z}/{x}/{y}.png`], tileSize: 256, maxzoom: 6 } }),
    } as StyleSpecification["sources"],
    sprite: `${TILES}/sprites/ofm_f384/ofm`,
    glyphs: `${TILES}/fonts/{fontstack}/{range}.pbf`,
    layers,
  };
}

/** Mappa di base, senza Internet: coste, confini, laghi e fiumi. I nomi li scrive MapView. */
export function offlineStyle(dark: boolean, data: Record<BasePart, Geometry>): StyleSpecification {
  const c = dark ? DARK : LIGHT;
  const line = (id: BasePart, color: string, width: ExpressionSpecification, more: object = {}): LayerSpecification => ({
    id, type: "line", source: id, layout: { "line-join": "round", "line-cap": more && "line-dasharray" in more ? "butt" : "round" }, paint: { "line-color": color, "line-width": width, ...more },
  });
  return {
    version: 8,
    sources: Object.fromEntries(Object.entries(data).map(([k, v]) => [k, { type: "geojson", data: v, maxzoom: 9, tolerance: 0.3 }])) as StyleSpecification["sources"],
    layers: [
      { id: "background", type: "background", paint: { "background-color": c.sea } },
      { id: "land", type: "fill", source: "land", paint: { "fill-color": c.land } },
      { ...line("rivers", c.sea, grow(3, 0.4, 7, 1.2, 11, 3)), minzoom: 3.5 } as LayerSpecification,
      { id: "lakes", type: "fill", source: "lakes", paint: { "fill-color": c.sea } },
      { ...line("regions", c.region, grow(3, 0.5, 10, 1.3), { "line-dasharray": [3, 2] }), minzoom: 3.5 } as LayerSpecification,
      line("borders", c.border, grow(0, 0.6, 5, 1.1, 10, 2)),
line("coast", c.shore, grow(0, 0.4, 6, 1, 11, 1.8)),
    ],
  };
}

export type BasePart = "land" | "coast" | "lakes" | "borders" | "regions" | "rivers";
