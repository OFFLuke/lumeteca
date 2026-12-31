<script lang="ts">
  // Accesso dall'iPhone: accende il server di questo PC e mostra il codice da inquadrare.
  import { onMount, tick } from "svelte";
  import { api, type PhoneStatus } from "../lib/api";
  import { qr } from "../lib/qr";

  let { onclose }: { onclose: () => void } = $props();

  let status = $state.raw<PhoneStatus | null>(null);
  // ciò che si è scelto: precede lo stato vero finché il PC non risponde
  let enabled = $state(false);
  let wifi = $state(false);
  let busy = $state(false);
  let error = $state("");
  /** l'ultima lettura dello stato non è riuscita */
  let unread = $state("");
  let asking = $state(false);
  let copied = $state(false);
  let revoked = $state(false);

  // `url` contiene la chiave: finisce solo nel codice e negli appunti, mai scritto a schermo
  const url = $derived(status?.enabled ? status.url : null);
  const code = $derived.by(() => {
    if (!url) return null;
    try {
      const rows = qr(url);
      let path = "";
      rows.forEach((row, y) => row.forEach((on, x) => on && (path += `M${x} ${y}h1v1h-1z`)));
      return { path, side: rows.length + 8 };
    } catch {
      return null;
    }
  });
  const seen = $derived(
    status?.last_seen
      ? new Date(status.last_seen * 1000).toLocaleString("it-IT", { day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" })
      : "",
  );

  const readable = (e: unknown) =>
    /command .*not found/i.test(String(e)) ? "Questa versione di Lumeteca non ha ancora l'accesso da iPhone: chiudi e riapri l'app." : String(e);

  function show(s: PhoneStatus) {
    status = s;
    enabled = s.enabled;
    wifi = s.wifi;
    unread = "";
  }

  // Una richiesta alla volta: le letture partite prima di una modifica si scartano.
  let changes = 0;
  async function read() {
    if (busy) return;
    const at = changes;
    try {
      const s = await api.phoneStatus();
      if (at === changes) show(s);
    } catch (e) {
      if (at === changes) unread = readable(e);
    }
  }

  async function change(call: () => Promise<PhoneStatus>) {
    changes++;
    busy = true;
    error = "";
    revoked = false;
    try {
      show(await call());
      return true;
    } catch (e) {
      error = readable(e);
      if (status) show(status); // torna a com'è davvero
      return false;
    } finally {
      changes++;
      busy = false;
    }
  }

  function apply() {
    if (busy) return; // ci pensa il ciclo già in corso
    change(async () => {
      for (;;) {
        const [on, home] = [enabled, wifi];
        const s = await api.phoneSet(on, home);
        if (on === enabled && home === wifi) return s;
        status = s; // scelta cambiata nel frattempo: si manda anche quella
      }
    });
  }

  onMount(() => {
    read();
    const timer = setInterval(read, 3000);
    return () => clearInterval(timer);
  });

  let revokeBtn = $state<HTMLButtonElement>();
  let keepBtn = $state<HTMLButtonElement>();
  async function ask(on: boolean) {
    asking = on;
    revoked = false;
    await tick();
    (on ? keepBtn : revokeBtn)?.focus();
  }
  async function revoke() {
    if (busy) return;
    const ok = await change(api.phoneRevoke);
    await ask(false);
    revoked = ok;
  }

  async function copy() {
    if (!url) return;
    try {
      await navigator.clipboard.writeText(url);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      error = "Non riesco a copiare il link: inquadra il codice.";
    }
  }
</script>

<h2 id="dialog-title">Foto su iPhone</h2>
<button
  type="button"
  class="switch"
  role="switch"
  aria-checked={enabled}
  aria-disabled={!status}
  onclick={() => {
    if (!status) return;
    enabled = !enabled;
    apply();
  }}
>
  <span>Vedi le foto su iPhone</span>
  <span class="track"></span>
</button>

<fieldset disabled={!status}>
  <legend>Da dove</legend>
  <label>
    <input type="radio" name="phone-net" value={false} bind:group={wifi} onchange={apply} />
    <span>
      <b>Ovunque, con Tailscale</b> (consigliato)
      <small>Cifrato, in casa e fuori. Tailscale dev'essere attivo anche sull'iPhone.</small>
    </span>
  </label>
  <label>
    <input type="radio" name="phone-net" value={true} bind:group={wifi} onchange={apply} />
    <span>
      <b>Solo sul Wi-Fi di casa</b>
      <small>Non cifrato: usalo solo su una rete privata di cui ti fidi.</small>
    </span>
  </label>
</fieldset>

{#if status && !status.tailscale && !wifi}
  <p class="warn" role="status">Tailscale non è attivo su questo PC: aprilo e collegati, oppure scegli il Wi-Fi di casa.</p>
{/if}
{#if error || unread || status?.error}
  <p class="error" role="alert">{error || unread || status?.error}</p>
{/if}

{#if enabled && code}
  <div class="connect" class:busy>
    <svg
      role="img"
      aria-label="Codice QR da inquadrare con l'iPhone"
      viewBox="-4 -4 {code.side} {code.side}"
      width={code.side * (code.side > 50 ? 3 : 4)}
      shape-rendering="crispEdges"
    >
      <rect x="-4" y="-4" width={code.side} height={code.side} fill="#fff" />
      <path d={code.path} fill="#000" />
    </svg>
    <div>
      <ol>
        <li>Inquadra il codice con la fotocamera dell'iPhone.</li>
        <li>Tocca il link per aprire le foto in Safari.</li>
        <li>Scegli Condividi → Aggiungi alla schermata Home.</li>
      </ol>
      <button type="button" class="btn" title="Il link contiene la chiave di accesso: non condividerlo" onclick={copy}>
        <span aria-live="polite">{copied ? "Copiato" : "Copia link"}</span>
      </button>
    </div>
  </div>
  <p class="note">
    {#if status?.address}Indirizzo: <span class="address">{status.address}</span><br />{/if}
    {#if seen}Ultimo accesso: {seen}{:else}Se Windows chiede di consentire a Lumeteca l'accesso alla rete, accetta. Se l'hai rifiutato, consenti Lumeteca sulle reti private nelle impostazioni del firewall.{/if}
  </p>
{:else if enabled && busy}
  <p class="note" role="status">Attivazione…</p>
{/if}
<p class="note">Il PC dev'essere acceso, ma Lumeteca può restare chiusa: questo accesso parte da solo con Windows. Le foto nascoste ed eliminate non si vedono mai sul telefono.</p>

{#if asking}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="ask"
    role="group"
    aria-label="Scollega tutti i telefoni"
    onkeydown={(e) => {
      if (e.key !== "Escape") return;
      e.preventDefault(); // Esc annulla solo la domanda
      ask(false);
    }}
  >
    <p>Per rivedere le foto, ogni telefono dovrà inquadrare il nuovo codice.</p>
    <div class="actions">
      <button type="button" class="btn" bind:this={keepBtn} onclick={() => ask(false)}>Annulla</button>
      <button type="button" class="btn danger" onclick={revoke}>{busy ? "Attendi…" : "Scollega tutti"}</button>
    </div>
  </div>
{:else}
  {#if revoked}<p class="note" role="status">Telefoni scollegati{url ? ": il codice qui sopra è nuovo" : ""}.</p>{/if}
  <div class="actions">
    {#if status && (status.enabled || status.last_seen)}
      <button type="button" class="btn revoke" bind:this={revokeBtn} onclick={() => ask(true)}>Scollega tutti i telefoni…</button>
    {/if}
    <button type="button" class="btn primary" onclick={onclose}>Fine</button>
  </div>
{/if}

<style>
  .switch {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    padding: 6px 0;
    border-radius: 7px;
    font-weight: 500;
  }
  .switch:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 3px;
  }
  .switch[aria-disabled="true"] {
    opacity: 0.45;
  }
  .track {
    width: 40px;
    height: 24px;
    padding: 2px;
    border-radius: 12px;
    background: var(--text-3);
    transition: background 0.15s;
  }
  .track::after {
    content: "";
    display: block;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: #fff;
    transition: translate 0.15s;
  }
  [aria-checked="true"] .track {
    background: var(--accent);
  }
  [aria-checked="true"] .track::after {
    translate: 16px;
  }
  @media (prefers-reduced-motion: reduce) {
    .track,
    .track::after {
      transition: none;
    }
  }
  fieldset {
    min-width: 0;
    margin: 10px 0 0;
    padding: 0;
    border: 0;
  }
  legend {
    padding: 0;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--text-2);
  }
  label {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    padding: 7px 0;
    font-size: 13px;
  }
  label input {
    flex: none;
    margin: 2px 0 0;
    accent-color: var(--accent);
  }
  b {
    font-weight: 500;
  }
  small {
    display: block;
    font-size: 12.5px;
    color: var(--text-2);
  }
  .warn {
    margin: 8px 0 0;
    padding: 8px 10px;
    border-radius: 7px;
    background: var(--bg-elev);
    color: var(--text);
  }
  .connect {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-top: 14px;
  }
  .connect.busy {
    opacity: 0.4;
  }
  svg {
    flex: none;
    max-width: 55%;
    height: auto;
    border-radius: 8px;
  }
  ol {
    display: grid;
    gap: 6px;
    margin: 0 0 12px;
    padding-left: 18px;
    font-size: 13px;
  }
  .note {
    margin: 12px 0 0;
    font-size: 12.5px;
  }
  .address {
    user-select: text;
    overflow-wrap: anywhere;
  }
  .ask {
    margin-top: 16px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  .ask p {
    margin: 0;
    color: var(--text);
  }
  .ask .actions {
    margin-top: 12px;
  }
  .revoke {
    margin-right: auto;
  }
</style>
