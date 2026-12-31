// Genera LICENZE-TERZE-PARTI.txt, che viene installato insieme all'app.
// Da rilanciare quando cambiano le dipendenze: npm run licenze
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

// solo ciò che finisce nell'app per Windows: niente dipendenze di sviluppo o di compilazione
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
    return { name: `${p.name} ${p.version}`, license: p.license ?? "vedi testo", url: p.repository ?? `https://crates.io/crates/${p.name}`, authors: p.authors, texts };
  });
for (const n of ["svelte", "@tauri-apps/api", "@tauri-apps/plugin-dialog"]) {
  const dir = join("node_modules", n);
  const p = JSON.parse(text(join(dir, "package.json")));
  parts.push({ name: `${n} ${p.version}`, license: p.license, url: `https://www.npmjs.com/package/${n}`, authors: [], texts: notices(dir) });
}
parts.sort((a, b) => a.name.localeCompare(b.name, "en"));

// lo stesso testo (di solito la licenza Apache) si scrive una volta sola
const byText = new Map();
for (const p of parts) for (const t of new Set(p.texts)) byText.set(t, [...(byText.get(t) ?? []), p.name]);
const bare = parts.filter((p) => !p.texts.length);

const out = [
  "LICENZE DEI COMPONENTI DI TERZE PARTI",
  "Lumeteca usa i componenti elencati qui sotto. Ognuno resta soggetto alla propria licenza.",
  "Dove una licenza ne propone più d'una (OR), Lumeteca usa il componente secondo una di esse.",
  "I componenti con licenza MPL-2.0 sono usati senza modifiche: i sorgenti sono all'indirizzo indicato.",
  rule,
  "MODELLI E LIBRERIE NATIVE",
  "- YuNet, rilevamento dei volti (OpenCV Zoo) | MIT | https://github.com/opencv/opencv_zoo",
  "- SFace, riconoscimento dei volti (OpenCV Zoo) | Apache-2.0 | https://github.com/opencv/opencv_zoo",
  "- ONNX Runtime (Microsoft) | MIT | https://github.com/microsoft/onnxruntime",
  "- DirectML.dll (Microsoft) | Microsoft Software License Terms | https://www.nuget.org/packages/Microsoft.AI.DirectML",
  "- Microsoft Visual C++ Runtime | Microsoft Software License Terms | https://visualstudio.microsoft.com/license-terms/",
  "",
  "LIBRERIE",
  ...parts.map((p) => `- ${p.name} | ${p.license} | ${p.url}`),
];
if (bare.length) {
  out.push("", "Questi pacchetti dichiarano la licenza ma non ne includono il testo. Autori indicati:");
  for (const p of bare) out.push(`- ${p.name} | ${p.license} | ${p.authors.map((a) => a.replace(/\s*<[^>]*>/, "")).join(", ") || "non indicati"}`);
}
const section = (title, body) => out.push("", rule, title, rule, "", body);
section("YuNet", text("licenze/yunet-LICENSE.txt"));
section("SFace", text("licenze/sface-LICENSE.txt"));
section("ONNX Runtime", text("licenze/onnxruntime-LICENSE.txt"));
for (const [t, names] of byText) section(names.join(", "), t);
section("Componenti inclusi in ONNX Runtime", text("licenze/onnxruntime-ThirdPartyNotices.txt"));
writeFileSync("LICENZE-TERZE-PARTI.txt", out.join("\n") + "\n");

const kinds = [...new Set(parts.map((p) => p.license))].sort();
console.log(`${parts.length} librerie, ${byText.size} testi, ${bare.length} senza testo\n${kinds.join("\n")}`);
