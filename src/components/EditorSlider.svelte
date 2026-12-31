<script lang="ts">
  import { tr } from "../lib/i18n";
  // Cursore dell'editor: barra piena a partire dallo zero, doppio clic = zero.
  let {
    label,
    value,
    min = -1,
    max = 1,
    step = 0.01,
    format = (v: number) => String(Math.round(v * 100)),
    oninput,
    oncommit,
  }: {
    label: string;
    value: number;
    min?: number;
    max?: number;
    step?: number;
    format?: (v: number) => string;
    /** a ogni movimento */
    oninput: (v: number) => void;
    /** a movimento finito */
    oncommit: () => void;
  } = $props();

  const pct = (v: number) => ((v - min) / (max - min)) * 100;
  const from = $derived(Math.min(pct(0), pct(value)));
  const to = $derived(Math.max(pct(0), pct(value)));
</script>

<label title={tr("Doppio clic per azzerare")} class:changed={value !== 0}>
  <span class="name">{label}</span>
  <span class="value">{format(value)}</span>
  <input
    type="range"
    {min}
    {max}
    {step}
    {value}
    aria-label={label}
    aria-valuetext={format(value)}
    style:--from="{from}%"
    style:--to="{to}%"
    oninput={(e) => oninput(e.currentTarget.valueAsNumber)}
    onchange={oncommit}
    ondblclick={() => {
      oninput(0);
      oncommit();
    }}
  />
</label>

<style>
  label {
    position: relative;
    display: block;
    height: 28px;
    font-size: 12.5px;
  }
  .name,
  .value {
    position: absolute;
    top: 0;
    line-height: 28px;
    pointer-events: none;
    z-index: 1;
  }
  .name { left: 9px; }
  .value {
    right: 9px;
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
  }
  .changed .value { color: var(--text); }
  input {
    appearance: none;
    display: block;
    width: 100%;
    height: 28px;
    margin: 0;
    border-radius: 6px;
    background: linear-gradient(
      to right,
      var(--bg-hover) var(--from),
      rgba(255, 255, 255, 0.2) var(--from) var(--to),
      var(--bg-hover) var(--to)
    );
  }
  input:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  input::-webkit-slider-thumb {
    appearance: none;
    width: 3px;
    height: 28px;
    border-radius: 2px;
    background: var(--text-2);
  }
  input:hover::-webkit-slider-thumb,
  .changed input::-webkit-slider-thumb { background: var(--accent); }
</style>
