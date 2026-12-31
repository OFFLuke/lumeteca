import { mount } from "svelte";
import "../app.css";
import "./iphone.css";
import App from "./App.svelte";

// Safari ignora user-scalable=no: lo zoom della pagina si ferma qui, foto e griglia hanno il loro
for (const type of ["gesturestart", "gesturechange"])
  document.addEventListener(type, (e) => e.preventDefault(), { passive: false });

export default mount(App, { target: document.getElementById("app")! });
