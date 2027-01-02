// Builds src/lib/basemap.json, the map drawn without Internet, from Natural Earth (public domain).
// Download the files below from https://github.com/nvkelso/natural-earth-vector/tree/master/geojson
// into a folder, then: node scripts/basemap.mjs <folder>
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const dir = process.argv[2];
if (!dir) throw new Error("usage: node scripts/basemap.mjs <folder with the ne_10m_*.geojson files>");
const features = (name) => JSON.parse(readFileSync(join(dir, `ne_10m_${name}.geojson`), "utf8")).features.filter((f) => f.geometry);

const SCALE = 500; // 0.002 degrees, finer than the data itself

/** Douglas-Peucker, without recursion. */
function simplify(pts, tolerance) {
  const keep = new Uint8Array(pts.length);
  keep[0] = keep[pts.length - 1] = 1;
  const stack = [[0, pts.length - 1]];
  while (stack.length) {
    const [a, b] = stack.pop();
    const [ax, ay] = pts[a];
    const dx = pts[b][0] - ax;
    const dy = pts[b][1] - ay;
    const len = dx * dx + dy * dy;
    let far = 0;
    let at = -1;
    for (let i = a + 1; i < b; i++) {
      const t = len ? Math.max(0, Math.min(1, ((pts[i][0] - ax) * dx + (pts[i][1] - ay) * dy) / len)) : 0;
      const d = Math.hypot(pts[i][0] - ax - t * dx, pts[i][1] - ay - t * dy);
      if (d > far) [far, at] = [d, i];
    }
    if (far > tolerance) {
      keep[at] = 1;
      stack.push([a, at], [at, b]);
    }
  }
  return pts.filter((_, i) => keep[i]);
}

/** Integers: the first point, then the steps from one point to the next. */
function pack(pts, tolerance, min) {
  const out = [];
  let px = 0;
  let py = 0;
  let n = 0;
  for (const [lon, lat] of simplify(pts, tolerance)) {
    const x = Math.round(lon * SCALE);
    const y = Math.round(lat * SCALE);
    if (n && x === px && y === py) continue;
    out.push(x - px, y - py);
    [px, py] = [x, y];
    n++;
  }
  return n >= min ? out : null;
}

const polygons = (list, tolerance) =>
  list
    .flatMap(({ geometry: g }) => (g.type === "Polygon" ? [g.coordinates] : g.coordinates))
    .map((rings) => rings.map((r) => pack(r, tolerance, 4)))
    .filter((rings) => rings[0])
    .map((rings) => rings.filter(Boolean));
/** The source cuts lines into tiny pieces: joins them where exactly two ends meet. */
function stitch(pieces) {
  const key = ([x, y]) => `${Math.round(x * SCALE)},${Math.round(y * SCALE)}`;
  const ends = new Map();
  const at = (p) => ends.get(key(p)) ?? ends.set(key(p), new Set()).get(key(p));
  for (const l of pieces) at(l[0]).add(l), at(l.at(-1)).add(l);
  const left = new Set(pieces);
  const out = [];
  for (const start of pieces) {
    if (!left.delete(start)) continue;
    let line = start;
    for (let turn = 0; turn < 2; turn++) {
      for (let last = start; ; ) {
        const near = at(line.at(-1));
        const next = near.size === 2 && [...near].find((l) => l !== last);
        if (!next || !left.delete(next)) break;
        const same = key(next[0]) === key(line.at(-1));
        line = line.concat((same ? next : [...next].reverse()).slice(1));
        last = next;
      }
      line = [...line].reverse();
    }
    out.push(line);
  }
  return out;
}
const lines = (list, tolerance) =>
  stitch(list.flatMap(({ geometry: g }) => (g.type === "LineString" ? [g.coordinates] : g.coordinates)))
    .map((l) => pack(l, tolerance, 2))
    .filter(Boolean);

const rank = (f) => f.properties.scalerank ?? f.properties.SCALERANK ?? 9;
const rivers = features("rivers_lake_centerlines").filter((f) => f.properties.featurecla !== "Lake Centerline");
const data = {
  scale: SCALE,
  land: polygons([...features("land"), ...features("minor_islands")], 0.0025),
  lakes: polygons([...features("lakes"), ...features("lakes_europe")], 0.003),
  borders: lines(features("admin_0_boundary_lines_land"), 0.003),
  regions: lines(features("admin_1_states_provinces_lines").filter((f) => rank(f) <= 8), 0.008),
  rivers: lines(rivers.filter((f) => rank(f) <= 7), 0.008),
};
const json = JSON.stringify(data);
writeFileSync(join(import.meta.dirname, "../src/lib/basemap.json"), json);
for (const [k, v] of Object.entries(data)) if (k !== "scale") console.log(k, v.length, JSON.stringify(v).length);
console.log(`${(json.length / 1e6).toFixed(2)} MB`);
