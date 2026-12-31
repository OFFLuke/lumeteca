import { mount } from "svelte";
import "../app.css";
import "./iphone.css";
import { loadLanguage } from "../lib/i18n";

// Safari ignora user-scalable=no: lo zoom della pagina si ferma qui, foto e griglia hanno il loro
for (const type of ["gesturestart", "gesturechange"])
  document.addEventListener(type, (e) => e.preventDefault(), { passive: false });

// l'app si carica dopo i testi: diversi moduli li usano già all'avvio
loadLanguage()
  .then(() => import("./App.svelte"))
  .then(({ default: App }) => mount(App, { target: document.getElementById("app")! }));
