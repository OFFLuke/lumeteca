// Aspetto chiaro o scuro: lo decide la finestra, e la pagina la segue con prefers-color-scheme.
import { getCurrentWindow } from "@tauri-apps/api/window";

export type Theme = "system" | "light" | "dark";
const KEY = "foto.theme";

export function loadTheme(): Theme {
  try {
    const t = localStorage.getItem(KEY);
    return t === "light" || t === "dark" ? t : "system";
  } catch {
    return "system";
  }
}

export async function setTheme(t: Theme) {
  await getCurrentWindow().setTheme(t === "system" ? null : t);
  try {
    localStorage.setItem(KEY, t);
  } catch {}
}
