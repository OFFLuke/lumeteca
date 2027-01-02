// Generates THIRD-PARTY-LICENSES.txt, which is installed with the app.
// Run it again when dependencies change: npm run licenses
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const rule = "=".repeat(78);
const text = (p) => readFileSync(p, "utf8").replace(/^\uFEFF/, "").replace(/\r\n/g, "\n").trim();
const isNotice = (n) => /^(licen[sc]e|copying|copyright|notice|unlicense)/i.test(n);
const notices = (dir) =>
  readdirSync(dir, { withFileTypes: true })
    .filter((e) => e.isFile() && isNotice(e.name) && !/\.spdx$/i.test(e.name))
    .map((e) => text(join(dir, e.name)));

// only what ends up in the Windows app: no development or build dependencies
const meta = JSON.parse(
  execFileSync(
    "cargo",
    ["metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc", "--manifest-path", "src-tauri/Cargo.toml"],
    { maxBuffer: 1 << 28, encoding: "utf8" },
  ),
);
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
const wanted = new Set();
const queue = [meta.resolve.root];
while (queue.length) {
  const id = queue.pop();
  if (wanted.has(id)) continue;
  wanted.add(id);
  for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) queue.push(d.pkg);
}
wanted.delete(meta.resolve.root);

const parts = meta.packages
  .filter((p) => wanted.has(p.id))
  .map((p) => {
    const dir = dirname(p.manifest_path);
    const texts = notices(dir);
    if (!texts.length && p.license_file && existsSync(join(dir, p.license_file))) texts.push(text(join(dir, p.license_file)));
    return { name: `${p.name} ${p.version}`, license: p.license ?? "see text", url: p.repository ?? `https://crates.io/crates/${p.name}`, authors: p.authors, texts };
  });
// MapLibre ships its own dependencies inside its bundle
const packages = new Set(["svelte", "@tauri-apps/api", "@tauri-apps/plugin-dialog", "maplibre-gl"]);
for (const n of packages) {
  const dir = join("node_modules", n);
  const p = JSON.parse(text(join(dir, "package.json")));
  if (n === "maplibre-gl" || packages.bundled) {
    packages.bundled = true;
    for (const d of Object.keys(p.dependencies ?? {})) if (!d.startsWith("@types/")) packages.add(d);
  }
  parts.push({ name: `${n} ${p.version}`, license: p.license, url: `https://www.npmjs.com/package/${n}`, authors: [], texts: notices(dir) });
}
parts.sort((a, b) => a.name.localeCompare(b.name, "en"));

// the same text (usually the Apache licence) is written only once
const byText = new Map();
for (const p of parts) for (const t of new Set(p.texts)) byText.set(t, [...(byText.get(t) ?? []), p.name]);
const bare = parts.filter((p) => !p.texts.length);

const out = [
  "THIRD-PARTY LICENSES",
  "Almond Camera Roll uses the components listed below. Each remains under its own licence.",
  "Where a component offers more than one licence (OR), Almond uses it under one of them.",
  "MPL-2.0 components are used unmodified: their source is at the address shown.",
  rule,
  "MODELS AND NATIVE LIBRARIES",
  "- YuNet, face detection (OpenCV Zoo) | MIT | https://github.com/opencv/opencv_zoo",
  "- SFace, face recognition (OpenCV Zoo) | Apache-2.0 | https://github.com/opencv/opencv_zoo",
  "- ONNX Runtime (Microsoft) | MIT | https://github.com/microsoft/onnxruntime",
  "- DirectML.dll (Microsoft) | Microsoft Software License Terms | https://www.nuget.org/packages/Microsoft.AI.DirectML",
  "- Microsoft Visual C++ Runtime | Microsoft Software License Terms | https://visualstudio.microsoft.com/license-terms/",
  "",
  "MAPS",
  "- Natural Earth, built-in map | public domain | https://www.naturalearthdata.com",
  "- OpenStreetMap contributors, optional detailed map | ODbL-1.0 | https://www.openstreetmap.org/copyright",
  "- OpenMapTiles and OpenFreeMap, optional detailed map | https://openmaptiles.org, https://openfreemap.org",
  "",
  "LIBRARIES",
  ...parts.map((p) => `- ${p.name} | ${p.license} | ${p.url}`),
];
if (bare.length) {
  out.push("", "These packages declare a licence but do not include its text. Listed authors:");
  for (const p of bare) out.push(`- ${p.name} | ${p.license} | ${p.authors.map((a) => a.replace(/\s*<[^>]*>/, "")).join(", ") || "not listed"}`);
}
const section = (title, body) => out.push("", rule, title, rule, "", body);
section("YuNet", text("licenses/yunet-LICENSE.txt"));
section("SFace", text("licenses/sface-LICENSE.txt"));
section("ONNX Runtime", text("licenses/onnxruntime-LICENSE.txt"));
for (const [t, names] of byText) section(names.join(", "), t);
section("Components included in ONNX Runtime", text("licenses/onnxruntime-ThirdPartyNotices.txt"));
writeFileSync("THIRD-PARTY-LICENSES.txt", out.join("\n") + "\n");

const kinds = [...new Set(parts.map((p) => p.license))].sort();
console.log(`${parts.length} libraries, ${byText.size} texts, ${bare.length} without text\n${kinds.join("\n")}`);
