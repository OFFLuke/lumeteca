// Checks the translations: every text used by the app must be in every dictionary, with the
// same placeholders, and no dictionary may keep texts that are no longer used.
// `node scripts/i18n.mjs --keys` prints the texts found in the code.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const root = join(import.meta.dirname, "..");
const files = (dir, ext) =>
  readdirSync(join(root, dir), { recursive: true })
    .filter((f) => ext.test(f) && !f.includes("locales"))
    .map((f) => readFileSync(join(root, dir, f), "utf8"));
const STRING = String.raw`"(?:[^"\\]|\\.)*"`;

/** From `start`, just after "(", to the matching ")". */
function call(text, start) {
  let depth = 1;
  let i = start;
  for (; i < text.length && depth; i++) {
    const string = /^(?:"(?:[^"\\]|\\.)*"|'(?:[^'\\\n]|\\.)*'|`(?:[^`\\]|\\.)*`)/.exec(text.slice(i, i + 2000));
    if (string) i += string[0].length - 1;
    else if ("([{".includes(text[i])) depth++;
    else if (")]}".includes(text[i])) depth--;
  }
  return text.slice(start, i - 1);
}

const used = new Set();
for (const text of files("src", /\.(svelte|ts)$/)) {
  for (const m of text.matchAll(/\b(tr|plural)\(/g)) {
    const args = call(text, m.index + m[0].length);
    const strings = [...args.matchAll(new RegExp(STRING, "g"))].map((s) => JSON.parse(s[0]));
    // tr: the first argument, also as `a ? "x" : "y"`; plural: the two forms
    if (m[1] === "plural") strings.slice(-2).forEach((s) => used.add(s));
    else {
      const first = new RegExp(`^\\s*(?:[^"]*\\?\\s*(${STRING})\\s*:\\s*)?(${STRING})`).exec(args);
      if (first) [first[1], first[2]].filter(Boolean).forEach((s) => used.add(JSON.parse(s)));
    }
  }
  // messages of the Rust side with a variable part
  for (const m of text.matchAll(new RegExp(String.raw`\$/s?, (${STRING})\]`, "g"))) used.add(JSON.parse(m[1]));
}
// fixed messages of the Rust side
const rust = files("src-tauri/src", /\.rs$/).join("\n");
const errors = JSON.parse(readFileSync(join(root, "scripts/rust-messages.json"), "utf8"));
errors.forEach((s) => used.add(s));

if (process.argv.includes("--keys")) {
  console.log([...used].map((s) => JSON.stringify(s)).join("\n"));
  process.exit();
}

let problems = 0;
const report = (...x) => (problems++, console.error(...x));
for (const s of errors) if (!rust.includes(s)) report("Not in the Rust code any more:", s);
const holes = (s) => (s.match(/\{\d\}/g) ?? []).sort().join();
for (const l of ["en", "es", "fr", "de", "pt"]) {
  const { default: d } = await import(pathToFileURL(join(root, `src/lib/i18n/locales/${l}.ts`)));
  for (const k of used) if (!d[k]) report(`${l}: missing`, JSON.stringify(k));
  for (const [k, v] of Object.entries(d)) {
    if (!used.has(k)) report(`${l}: not used`, JSON.stringify(k));
    if (holes(k) !== holes(v)) report(`${l}: placeholders differ`, JSON.stringify(k));
  }
}
if (problems) process.exit(1);
console.log(`${used.size} texts, all translated.`);
