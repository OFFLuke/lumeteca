import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";

const app = mount(App, { target: document.getElementById("app")! });

export default app;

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
