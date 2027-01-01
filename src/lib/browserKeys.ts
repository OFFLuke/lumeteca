// La finestra è un motore da browser: senza questo blocco Ctrl+P stampa, F5 ricarica,
// Ctrl+J apre i download e il tasto destro offre «Stampa» e «Ricarica».
// Si annulla solo l'azione del browser: l'evento prosegue, così le scorciatoie dell'app funzionano.

const WITH_CTRL = new Set(["p", "r", "f", "g", "j", "h", "u", "s", "o", "d", "n", "t", "w", "f5"]);
const ALONE = new Set(["f3", "f5", "f7", "browserback", "browserforward", "browserrefresh"]);

export function isBrowserKey(e: Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "altKey">) {
  const k = e.key?.toLowerCase();
  if (!k) return false;
  if (e.altKey) return !e.ctrlKey && (k === "arrowleft" || k === "arrowright");
  return e.ctrlKey || e.metaKey ? WITH_CTRL.has(k) : ALONE.has(k);
}

export function blockBrowserKeys() {
  addEventListener("keydown", (e) => isBrowserKey(e) && e.preventDefault(), true);
  addEventListener("contextmenu", (e) => {
    // nei campi di testo e sul testo selezionato resta il menu con Copia e Incolla
    const editable = e.target instanceof Element && e.target.closest("input, textarea, [contenteditable]");
    if (!editable && !getSelection()?.toString()) e.preventDefault();
  });
}
