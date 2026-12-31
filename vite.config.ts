import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// Configurazione pensata per Tauri: porta fissa, nessun clear dello schermo.
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    target: "es2022",
    outDir: "dist",
    emptyOutDir: true,
    // iphone.html: la pagina che il PC serve al telefono
    rollupOptions: { input: ["index.html", "iphone.html"] },
  },
});
