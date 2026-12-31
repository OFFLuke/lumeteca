// Testi dell'interfaccia: la frase italiana è la chiave, le traduzioni stanno in `locales/`.
// La lingua si sceglie una volta sola, prima di montare l'app: cambiarla ricarica la pagina.
import type en from "./locales/en";

export type Key = keyof typeof en;
export type Dictionary = Record<Key, string>;

export const LANGUAGES = {
  en: "English",
  it: "Italiano",
  es: "Español",
  fr: "Français",
  de: "Deutsch",
  pt: "Português (Brasil)",
} as const;
export type Language = keyof typeof LANGUAGES;

const LOADERS: Record<Exclude<Language, "it">, () => Promise<{ default: Dictionary }>> = {
  en: () => import("./locales/en"),
  es: () => import("./locales/es"),
  fr: () => import("./locales/fr"),
  de: () => import("./locales/de"),
  pt: () => import("./locales/pt"),
};
/** variante per date e numeri, se il sistema non ne indica una */
const LOCALES: Record<Language, string> = { en: "en-US", it: "it-IT", es: "es-ES", fr: "fr-FR", de: "de-DE", pt: "pt-BR" };

const STORAGE = "foto.language";
const isLanguage = (x: string | null): x is Language => !!x && Object.hasOwn(LANGUAGES, x);

/** Lingua scelta a mano, `null` = quella del sistema. */
export function chosenLanguage(): Language | null {
  try {
    const saved = localStorage.getItem(STORAGE);
    return isLanguage(saved) ? saved : null;
  } catch {
    return null;
  }
}

export function chooseLanguage(l: Language | null) {
  try {
    if (l) localStorage.setItem(STORAGE, l);
    else localStorage.removeItem(STORAGE);
  } catch {}
  location.reload();
}

const system = navigator.languages?.length ? navigator.languages : [navigator.language];
const base = (tag: string) => tag.toLowerCase().split("-")[0];

export const language: Language = chosenLanguage() ?? system.map(base).find(isLanguage) ?? "en";
export const locale: string = system.find((l) => base(l) === language) ?? LOCALES[language];

let dictionary: Partial<Dictionary> = {};

/** Da attendere prima di caricare l'app: i moduli usano `tr` già all'avvio. */
export async function loadLanguage() {
  document.documentElement.lang = locale;
  if (language === "it") return;
  try {
    dictionary = (await LOADERS[language]()).default;
  } catch (e) {
    console.error(e); // meglio l'app in italiano che nessuna app
  }
}

/** Testo nella lingua scelta. `{0}`, `{1}`… sono i parametri; quello che segue `|` nella chiave
 *  distingue frasi italiane uguali con traduzioni diverse e non si vede mai. */
export function tr(key: Key, ...params: (string | number)[]): string {
  const text = dictionary[key] ?? key.split("|")[0];
  return params.length ? text.replace(/\{(\d)\}/g, (_, i) => String(params[+i] ?? "")) : text;
}

/** Numero scritto secondo la lingua, con le cifre decimali indicate. */
export const num = (n: number, digits = 0) =>
  n.toLocaleString(locale, { minimumFractionDigits: digits, maximumFractionDigits: digits });

const rules = new Intl.PluralRules(locale);
/** "1 elemento", "12 elementi" */
export const plural = (n: number, one: Key, many: Key) => `${num(n)} ${tr(rules.select(n) === "one" ? one : many)}`;

// ---------------------------------------------------------------- errori del programma

/** Messaggi del programma con una parte variabile. */
const PATTERNS: [RegExp, Key][] = [
  [/^(\d+) file non sono stati spostati nel Cestino \(.*\)$/, "{0} file non sono stati spostati nel Cestino (pieno, non disponibile, oppure file in uso)"],
  [/^Disco \((.+)\)$/, "Disco ({0})"],
  [/^La cartella (.+) non esiste$/, "La cartella {0} non esiste"],
  [/^Non riesco a salvare le impostazioni: (.*)$/s, "Non riesco a salvare le impostazioni: {0}"],
  [/^La porta (\d+) è già usata da un altro programma$/, "La porta {0} è già usata da un altro programma"],
  [/^Non riesco ad avviare il server delle foto: (.*)$/s, "Non riesco ad avviare il server delle foto: {0}"],
  [/^Non riesco a impostare l'avvio con Windows: (.*)$/s, "Non riesco a impostare l'avvio con Windows: {0}"],
];

/** Errore del programma (scritto in italiano nel codice Rust) nella lingua scelta. */
export function trError(e: unknown): string {
  const text = e instanceof Error ? e.message : String(e);
  if (Object.hasOwn(dictionary, text)) return tr(text as Key);
  for (const [pattern, key] of PATTERNS) {
    const m = pattern.exec(text);
    if (m) return tr(key, ...m.slice(1));
  }
  return text;
}
