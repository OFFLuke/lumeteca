// Codici QR senza dipendenze: testo UTF-8, correzione M, versioni da 1 a 10 (fino a 213 byte).

/** Per versione: codici di correzione per blocco, poi coppie [blocchi, dati per blocco]. */
const BLOCKS: [number, ...[number, number][]][] = [
  [10, [1, 16]], [16, [1, 28]], [26, [1, 44]], [18, [2, 32]], [24, [2, 43]],
  [16, [4, 27]], [18, [4, 31]], [22, [2, 38], [2, 39]], [22, [3, 36], [2, 37]], [26, [4, 43], [1, 44]],
];
const ALIGN = [[], [6, 18], [6, 22], [6, 26], [6, 30], [6, 34], [6, 22, 38], [6, 24, 42], [6, 26, 46], [6, 28, 50]];

const MASKS: ((r: number, c: number) => boolean)[] = [
  (r, c) => (r + c) % 2 === 0,
  (r) => r % 2 === 0,
  (_, c) => c % 3 === 0,
  (r, c) => (r + c) % 3 === 0,
  (r, c) => (Math.floor(r / 2) + Math.floor(c / 3)) % 2 === 0,
  (r, c) => ((r * c) % 2) + ((r * c) % 3) === 0,
  (r, c) => (((r * c) % 2) + ((r * c) % 3)) % 2 === 0,
  (r, c) => (((r + c) % 2) + ((r * c) % 3)) % 2 === 0,
];

// ------------------------------------------------------- Reed-Solomon in GF(256)

const EXP = new Uint8Array(510);
const LOG = new Uint8Array(256);
for (let i = 0, x = 1; i < 255; i++) {
  EXP[i] = EXP[i + 255] = x;
  LOG[x] = i;
  x = (x << 1) ^ (x & 0x80 ? 0x11d : 0);
}
const mul = (a: number, b: number) => (a && b ? EXP[LOG[a] + LOG[b]] : 0);

function correction(data: number[], n: number): number[] {
  // polinomio generatore (senza il primo coefficiente, che è 1)
  let gen = [1];
  for (let i = 0; i < n; i++) {
    const next = [...gen, 0];
    gen.forEach((g, j) => (next[j + 1] ^= mul(g, EXP[i])));
    gen = next;
  }
  const rest = new Array<number>(n).fill(0);
  for (const d of data) {
    const lead = d ^ rest.shift()!;
    rest.push(0);
    for (let j = 0; j < n; j++) rest[j] ^= mul(gen[j + 1], lead);
  }
  return rest;
}

// ------------------------------------------------------------------------- dati

function codewords(bytes: Uint8Array, version: number): number[] {
  const [ecc, ...groups] = BLOCKS[version - 1];
  const capacity = groups.reduce((n, [count, size]) => n + count * size, 0);
  const bits: number[] = [];
  const put = (value: number, len: number) => {
    for (let i = len - 1; i >= 0; i--) bits.push((value >> i) & 1);
  };
  put(4, 4); // modalità byte
  put(bytes.length, version < 10 ? 8 : 16);
  for (const b of bytes) put(b, 8);
  put(0, Math.min(4, capacity * 8 - bits.length));
  while (bits.length % 8) bits.push(0);
  const data: number[] = [];
  for (let i = 0; i < bits.length; i += 8) data.push(bits.slice(i, i + 8).reduce((n, b) => n * 2 + b, 0));
  for (let pad = 0xec; data.length < capacity; pad ^= 0xec ^ 0x11) data.push(pad);

  // i blocchi si intrecciano: un graffio ne rovina un pezzetto ciascuno
  const blocks: number[][] = [];
  let at = 0;
  for (const [count, size] of groups) for (let i = 0; i < count; i++) blocks.push(data.slice(at, (at += size)));
  const checks = blocks.map((b) => correction(b, ecc));
  const out: number[] = [];
  const longest = Math.max(...blocks.map((b) => b.length));
  for (let i = 0; i < longest; i++) for (const b of blocks) if (i < b.length) out.push(b[i]);
  for (let i = 0; i < ecc; i++) for (const c of checks) out.push(c[i]);
  return out;
}

// --------------------------------------------------------------------- disegno

/** Aggiunge a `value` il resto della divisione per `poly` (di grado `degree`). */
function bch(value: number, degree: number, poly: number) {
  let rest = value << degree;
  for (let i = 31 - Math.clz32(rest); i >= degree; i = 31 - Math.clz32(rest)) rest ^= poly << (i - degree);
  return (value << degree) | rest;
}

/** Penalità della norma: file di moduli uguali, quadrati 2×2, finti mirini, squilibrio tra chiari e scuri. */
function penalty(m: boolean[][]): number {
  const n = m.length;
  let score = 0;
  let dark = 0;
  for (let a = 0; a < n; a++) {
    for (const at of [(i: number) => m[a][i], (i: number) => m[i][a]]) {
      let run = 1;
      let line = at(0) ? "1" : "0";
      for (let i = 1; i <= n; i++) {
        if (i < n) line += at(i) ? "1" : "0";
        if (i < n && at(i) === at(i - 1)) run++;
        else {
          if (run >= 5) score += run - 2;
          run = 1;
        }
      }
      for (const p of ["10111010000", "00001011101"])
        for (let i = line.indexOf(p); i >= 0; i = line.indexOf(p, i + 1)) score += 40;
    }
    for (let b = 0; b < n; b++) {
      if (m[a][b]) dark++;
      if (a && b && m[a][b] === m[a - 1][b] && m[a][b] === m[a][b - 1] && m[a][b] === m[a - 1][b - 1]) score += 3;
    }
  }
  return score + 10 * Math.floor(Math.abs((dark * 100) / (n * n) - 50) / 5);
}

/** Moduli del codice, riga per riga (true = nero), senza il margine bianco di 4 moduli. */
export function qr(text: string): boolean[][] {
  const bytes = new TextEncoder().encode(text);
  const version =
    1 + BLOCKS.findIndex(([, ...groups], i) => {
      const capacity = groups.reduce((n, [count, size]) => n + count * size, 0);
      return bytes.length + (i < 9 ? 2 : 3) <= capacity;
    });
  if (!version) throw new Error("Testo troppo lungo per un codice QR");

  const n = 17 + 4 * version;
  const base = Array.from({ length: n }, () => new Array<boolean>(n).fill(false));
  const fixed = Array.from({ length: n }, () => new Array<boolean>(n).fill(false));
  const set = (m: boolean[][], r: number, c: number, on: boolean) => {
    if (r < 0 || c < 0 || r >= n || c >= n) return;
    m[r][c] = on;
    fixed[r][c] = true;
  };

  for (let i = 0; i < n; i++) {
    set(base, 6, i, i % 2 === 0);
    set(base, i, 6, i % 2 === 0);
  }
  for (const [r, c] of [[3, 3], [3, n - 4], [n - 4, 3]])
    for (let y = -4; y <= 4; y++)
      for (let x = -4; x <= 4; x++) {
        const d = Math.max(Math.abs(x), Math.abs(y));
        set(base, r + y, c + x, d !== 2 && d !== 4);
      }
  const centers = ALIGN[version - 1];
  const far = centers.at(-1);
  for (const r of centers)
    for (const c of centers) {
      if ((r === 6 && c === 6) || (r === 6 && c === far) || (r === far && c === 6)) continue; // lì ci sono i mirini
      for (let y = -2; y <= 2; y++)
        for (let x = -2; x <= 2; x++) set(base, r + y, c + x, Math.max(Math.abs(x), Math.abs(y)) !== 1);
    }
  if (version >= 7) {
    const bits = bch(version, 12, 0x1f25);
    for (let i = 0; i < 18; i++) {
      const on = !!((bits >> i) & 1);
      const a = Math.floor(i / 3);
      const b = n - 11 + (i % 3);
      set(base, a, b, on);
      set(base, b, a, on);
    }
  }
  const format = (m: boolean[][], mask: number) => {
    const bits = bch(mask, 10, 0x537) ^ 0x5412; // i due bit della correzione M sono 00
    for (let i = 0; i < 15; i++) {
      const on = !!((bits >> i) & 1);
      set(m, i < 6 ? i : i < 8 ? i + 1 : n - 15 + i, 8, on);
      set(m, 8, i < 8 ? n - 1 - i : i === 8 ? 7 : 14 - i, on);
    }
    set(m, n - 8, 8, true);
  };
  format(base, 0); // prenota il posto

  // colonne a coppie da destra, in su e in giù, saltando quella della sincronia
  const words = codewords(bytes, version);
  let bit = 0;
  for (let right = n - 1, up = true; right > 0; right -= 2, up = !up) {
    if (right === 6) right--;
    for (let i = 0; i < n; i++) {
      const r = up ? n - 1 - i : i;
      for (const c of [right, right - 1]) {
        if (fixed[r][c]) continue;
        base[r][c] = !!((words[bit >> 3] >> (7 - (bit & 7))) & 1); // finiti i dati restano pochi bit a zero
        bit++;
      }
    }
  }

  let best = base;
  let least = Infinity;
  MASKS.forEach((mask, k) => {
    const m = base.map((row, r) => row.map((on, c) => (fixed[r][c] ? on : on !== mask(r, c))));
    format(m, k);
    const score = penalty(m);
    if (score < least) [best, least] = [m, score];
  });
  return best;
}
