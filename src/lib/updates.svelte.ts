// Aggiornamenti dell'app: il controllo è automatico, l'installazione parte solo da un clic.
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { trError } from "./i18n";
import { app, loadFlag, saveFlag } from "./state.svelte";

const AUTO = "foto.updates";
const DAY = 24 * 60 * 60 * 1000;

export const updates = $state({
  auto: loadFlag(AUTO, true),
  /** versione nuova disponibile */
  version: null as string | null,
  step: "idle" as "idle" | "checking" | "latest" | "downloading" | "ready",
  /** parte scaricata, da 0 a 1 */
  part: 0,
  error: "",
});

export async function checkUpdates(quiet = false) {
  if (updates.step !== "idle" && updates.step !== "latest") return;
  updates.step = "checking";
  if (!quiet) updates.error = "";
  try {
    updates.version = await api.updateCheck();
    updates.step = updates.version ? "idle" : "latest";
  } catch (e) {
    updates.step = "idle";
    // senza Internet il controllo automatico non disturba
    if (!quiet) updates.error = trError(e);
  }
}

export async function downloadUpdate() {
  if (updates.step !== "idle") return;
  updates.step = "downloading";
  updates.part = 0;
  updates.error = "";
  try {
    await api.updateDownload();
    updates.step = "ready";
    // chi è rimasto a guardare non deve premere altro; chi è tornato alle foto decide quando
    if (app.dialog?.kind === "settings") await installUpdate();
  } catch (e) {
    updates.step = "idle";
    updates.error = trError(e);
  }
}

/** Chiude l'app: mai a metà di un'importazione o di un'esportazione. */
export async function installUpdate() {
  if (app.job) return;
  try {
    await api.updateInstall();
  } catch (e) {
    updates.step = "idle";
    updates.error = trError(e);
  }
}

export function setAutoUpdates(on: boolean) {
  updates.auto = on;
  saveFlag(AUTO, on);
  if (on) checkUpdates(true);
}

/** Un controllo all'apertura e poi uno al giorno. */
export function watchUpdates() {
  const check = () => updates.auto && checkUpdates(true);
  const first = setTimeout(check, 4000);
  const daily = setInterval(check, DAY);
  const un = listen<{ done: number; total: number }>("update-progress", ({ payload: p }) => (updates.part = p.done / p.total));
  return () => {
    clearTimeout(first);
    clearInterval(daily);
    un.then((f) => f());
  };
}
