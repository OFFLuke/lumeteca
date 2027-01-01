import { mount } from "svelte";
import "./app.css";
import { loadLanguage } from "./lib/i18n";
import { blockBrowserKeys } from "./lib/browserKeys";

blockBrowserKeys();

// l'app si carica dopo i testi: diversi moduli li usano già all'avvio
loadLanguage()
  .then(() => import("./App.svelte"))
  .then(({ default: App }) => mount(App, { target: document.getElementById("app")! }));

// L'effetto Mica esiste da Windows 11 (platformVersion 13 o più): prima la finestra resterebbe
// trasparente sul desktop, quindi le si dà uno sfondo pieno.
type UaData = { getHighEntropyValues(hints: string[]): Promise<{ platformVersion?: string }> };
(navigator as Navigator & { userAgentData?: UaData }).userAgentData
  ?.getHighEntropyValues(["platformVersion"])
  .then(({ platformVersion }) => {
    const major = parseInt(platformVersion ?? "", 10);
    if (major < 13) document.documentElement.classList.add("no-mica");
  })
  .catch(() => {});
