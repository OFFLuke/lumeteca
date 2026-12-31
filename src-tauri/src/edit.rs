//! Modifiche non distruttive: l'originale non cambia, si salvano solo i parametri.
//!
//! Ordine: rotazione di 90° → specchio → raddrizzamento (con ritaglio automatico al
//! rettangolo più grande con le stesse proporzioni) → ritaglio → luce e colore.

use crate::thumbs::Rgb;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Crop {
    /// 0..1 sull'immagine già ruotata e raddrizzata
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// I valori di luce e colore vanno da -1 a 1, 0 = nessuna modifica.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Edits {
    /// quarti di giro in senso orario, 0..3
    pub rot: u8,
    pub flip: bool,
    /// gradi, -45..45, positivo = senso orario
    pub angle: f32,
    pub crop: Option<Crop>,
    pub exposure: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub black: f32,
    pub saturation: f32,
    pub vibrance: f32,
    pub warmth: f32,
    pub tint: f32,
    pub sharpness: f32,
    pub vignette: f32,
    /// "" | vivid | vivid-warm | vivid-cool | dramatic | dramatic-warm | dramatic-cool | mono | silvertone | noir
    pub filter: String,
}

impl Edits {
    pub fn is_empty(&self) -> bool {
        *self == Edits::default()
    }
}

/// Valore bloccato nell'intervallo; un NaN vale 0.
fn lim(v: f32, a: f32, b: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(a, b)
    }
}

fn unit(v: f32) -> f32 {
    lim(v, -1.0, 1.0)
}

// -------------------------------------------------------------------- geometria

/// Come si passa dai pixel del risultato a quelli dell'originale.
struct Geometry {
    w: u32,
    h: u32,
    /// posizione nell'originale = o + x·dx + y·dy (coordinate continue, centro del pixel a ,5)
    o: [f64; 2],
    dx: [f64; 2],
    dy: [f64; 2],
    /// senza raddrizzamento ogni pixel corrisponde a uno solo: niente interpolazione
    exact: bool,
}

/// L'angolo positivo gira l'immagine in senso orario, come `rotate()` nei CSS.
fn geometry(w: u32, h: u32, e: &Edits) -> Geometry {
    let rot = e.rot % 4;
    let (rw, rh) = if rot % 2 == 1 { (h, w) } else { (w, h) };
    let angle = lim(e.angle, -45.0, 45.0);
    let (sin, cos) = (angle as f64).to_radians().sin_cos();
    let (fw, fh) = (rw as f64, rh as f64);
    // rettangolo più grande, con le stesse proporzioni, che sta tutto nell'immagine inclinata
    let k = (fw / (fw * cos + fh * sin.abs())).min(fh / (fw * sin.abs() + fh * cos));
    let (sw, sh) = if angle == 0.0 {
        (rw, rh)
    } else {
        (((fw * k).round() as u32).max(1), ((fh * k).round() as u32).max(1))
    };
    let crop = e.crop.unwrap_or(Crop { x: 0.0, y: 0.0, w: 1.0, h: 1.0 });
    let (x0, x1) = span(crop.x, crop.w, sw);
    let (y0, y1) = span(crop.y, crop.h, sh);

    let to_src = |x: f64, y: f64| -> [f64; 2] {
        let (cx, cy) = (x - sw as f64 / 2.0, y - sh as f64 / 2.0);
        let mut u = cx * cos + cy * sin + fw / 2.0;
        let v = cy * cos - cx * sin + fh / 2.0;
        if e.flip {
            u = fw - u;
        }
        match rot {
            0 => [u, v],
            1 => [v, fw - u],
            2 => [fw - u, fh - v],
            _ => [fh - v, u],
        }
    };
    let (x, y) = (x0 as f64 + 0.5, y0 as f64 + 0.5);
    let (o, px, py) = (to_src(x, y), to_src(x + 1.0, y), to_src(x, y + 1.0));
    Geometry {
        w: x1 - x0,
        h: y1 - y0,
        o,
        dx: [px[0] - o[0], px[1] - o[1]],
        dy: [py[0] - o[0], py[1] - o[1]],
        exact: angle == 0.0,
    }
}

/// Tratto `start`,`len` (0..1) in pixel interi su un lato lungo `side`, mai vuoto.
fn span(start: f32, len: f32, side: u32) -> (u32, u32) {
    if !start.is_finite() || !len.is_finite() {
        return (0, side);
    }
    let at = |v: f64| (v.clamp(0.0, 1.0) * side as f64).round() as u32;
    let a = at(start as f64).min(side.saturating_sub(1));
    (a, at(start as f64 + len as f64).clamp(a + 1, side.max(a + 1)))
}

impl Geometry {
    fn is_identity(&self, img: &Rgb) -> bool {
        self.exact
            && (self.w, self.h) == (img.w, img.h)
            && self.o == [0.5, 0.5]
            && self.dx == [1.0, 0.0]
            && self.dy == [0.0, 1.0]
    }

    /// Riempie la riga `y` del risultato.
    fn row(&self, img: &Rgb, y: u32, out: &mut [u8]) {
        let ox = self.o[0] + y as f64 * self.dy[0];
        let oy = self.o[1] + y as f64 * self.dy[1];
        if self.exact {
            let stride = img.w as isize * 3;
            let mut at = oy.floor() as isize * stride + ox.floor() as isize * 3;
            let step = self.dx[1].round() as isize * stride + self.dx[0].round() as isize * 3;
            for p in out.chunks_exact_mut(3) {
                p.copy_from_slice(&img.px[at as usize..at as usize + 3]);
                at += step;
            }
            return;
        }
        let (mx, my) = (img.w as i32 - 1, img.h as i32 - 1);
        let stride = img.w as usize * 3;
        for (i, p) in out.chunks_exact_mut(3).enumerate() {
            let sx = (ox + i as f64 * self.dx[0] - 0.5) as f32;
            let sy = (oy + i as f64 * self.dx[1] - 0.5) as f32;
            let (fx, fy) = (sx.floor(), sy.floor());
            let (tx, ty) = (sx - fx, sy - fy);
            let (ix, iy) = (fx as i32, fy as i32);
            let xa = ix.clamp(0, mx) as usize * 3;
            let xb = (ix + 1).clamp(0, mx) as usize * 3;
            let ya = iy.clamp(0, my) as usize * stride;
            let yb = (iy + 1).clamp(0, my) as usize * stride;
            for c in 0..3 {
                let s = |at: usize| img.px[at + c] as f32;
                let top = s(ya + xa) + (s(ya + xb) - s(ya + xa)) * tx;
                let bot = s(yb + xa) + (s(yb + xb) - s(yb + xa)) * tx;
                p[c] = (top + (bot - top) * ty + 0.5) as u8;
            }
        }
    }
}

// ---------------------------------------------------------------- luce e colore

/// Regolazioni aggiunte dal filtro, applicate dopo quelle dell'utente.
fn filter_look(name: &str) -> Edits {
    let vivid = |warmth| Edits { contrast: 0.25, saturation: 0.12, vibrance: 0.4, warmth, ..Edits::default() };
    let dramatic = |warmth| Edits {
        contrast: 0.4,
        highlights: -0.45,
        brightness: -0.08,
        black: 0.1,
        saturation: -0.25,
        warmth,
        ..Edits::default()
    };
    let bw = Edits { saturation: -1.0, ..Edits::default() };
    match name {
        "vivid" => vivid(0.0),
        "vivid-warm" => vivid(0.35),
        "vivid-cool" => vivid(-0.35),
        "dramatic" => dramatic(0.0),
        "dramatic-warm" => dramatic(0.35),
        "dramatic-cool" => dramatic(-0.35),
        "mono" => Edits { contrast: 0.08, ..bw },
        "silvertone" => Edits { contrast: 0.25, brightness: 0.1, shadows: 0.25, highlights: 0.25, ..bw },
        "noir" => Edits { contrast: 0.75, brightness: -0.05, black: 0.3, shadows: -0.2, ..bw },
        _ => Edits::default(),
    }
}

const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

fn luma(p: [f32; 3]) -> f32 {
    p[0] * LUMA[0] + p[1] * LUMA[1] + p[2] * LUMA[2]
}

fn to_linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn to_gamma(v: f32) -> f32 {
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

/// Curva che schiarisce (g > 1) o scurisce i mezzi toni lasciando fermi nero e bianco.
fn bend(v: f32, g: f32) -> f32 {
    v * g / (1.0 + (g - 1.0) * v)
}

/// Stop di `exposure` = 1 e di `brightness` = 1.
const EXPOSURE_STOPS: f32 = 2.0;
const BRIGHTNESS_STOPS: f32 = 1.5;
/// Spostamento del punto di nero con `black` = 1.
const BLACK_RANGE: f32 = 0.15;

/// Moltiplicatori lineari di R, G, B per calore e tinta, a luminosità costante.
fn white_balance(e: &Edits) -> [f32; 3] {
    let (w, t) = (unit(e.warmth) * 0.5, unit(e.tint));
    let g = [(w + t * 0.12).exp2(), (-t * 0.3).exp2(), (-w + t * 0.12).exp2()];
    let l = luma(g);
    g.map(|v| v / l)
}

/// Le regolazioni che dipendono da un canale solo; `v` 0..1.
fn curve(v: f32, e: &Edits, gain: f32) -> f32 {
    let mut v = v;
    let gain = gain * (unit(e.exposure) * EXPOSURE_STOPS).exp2();
    if gain != 1.0 {
        v = to_gamma(to_linear(v) * gain).min(1.0);
    }
    let b = unit(e.black) * BLACK_RANGE;
    v = if b > 0.0 { ((v - b) / (1.0 - b)).max(0.0) } else { v - b * (1.0 - v) };
    v = bend(v, (unit(e.brightness) * BRIGHTNESS_STOPS).exp2());
    let c = unit(e.contrast);
    if c < 0.0 {
        v = 0.5 + (v - 0.5) * (1.0 + 0.6 * c);
    } else if c > 0.0 {
        let p = 1.0 + c;
        v = if v < 0.5 { 0.5 * (2.0 * v).powf(p) } else { 1.0 - 0.5 * (2.0 - 2.0 * v).powf(p) };
    }
    v.clamp(0.0, 1.0)
}

/// Ombre e luci sulla luminanza: nero e bianco restano fermi, la curva resta crescente.
fn tone(y: f32, shadows: f32, highlights: f32) -> f32 {
    let k = |v: f32, open: f32| if v > 0.0 { v * open } else { v * 0.9 };
    let s = k(shadows, 2.0) * y * (1.0 - y).powi(4);
    // per le luci è l'inverso: è abbassarle che recupera dettaglio
    let h = -k(-highlights, 2.0) * (1.0 - y) * y.powi(4);
    (y + s + h).clamp(0.0, 1.0)
}

const TONE_STEPS: usize = 1024;

struct Color {
    lut: [[f32; 256]; 3],
    /// moltiplicatore per luminanza, `None` se ombre e luci sono a zero
    tone: Option<Vec<f32>>,
    saturation: f32,
    vibrance: f32,
    vignette: f32,
}

impl Color {
    /// `None` se non c'è niente da cambiare.
    fn new(e: &Edits) -> Option<Color> {
        let f = filter_look(&e.filter);
        let (we, wf) = (white_balance(e), white_balance(&f));
        let lut = std::array::from_fn(|c| {
            std::array::from_fn(|i| curve(curve(i as f32 / 255.0, e, we[c]), &f, wf[c]))
        });
        let (sh, hi) = (unit(e.shadows) + f.shadows, unit(e.highlights) + f.highlights);
        let (sh, hi) = (unit(sh), unit(hi));
        let tone = (sh != 0.0 || hi != 0.0).then(|| {
            (0..=TONE_STEPS)
                .map(|i| {
                    // a zero il rapporto è 0/0: vale il limite, preso poco sopra
                    let y = (i as f32 / TONE_STEPS as f32).max(1e-3);
                    tone(y, sh, hi) / y
                })
                .collect()
        });
        let c = Color {
            lut,
            tone,
            saturation: (1.0 + unit(e.saturation)) * (1.0 + f.saturation),
            vibrance: unit(e.vibrance) + f.vibrance,
            vignette: unit(e.vignette),
        };
        let flat = |v: f32| unit(v) == 0.0;
        let neutral = [e.exposure, e.black, e.brightness, e.contrast, e.warmth, e.tint].into_iter().all(flat)
            && f.is_empty()
            && c.tone.is_none()
            && c.saturation == 1.0
            && c.vibrance == 0.0
            && c.vignette == 0.0;
        (!neutral).then_some(c)
    }

    /// `y`, `w`, `h`: posizione della riga nel risultato, per la vignettatura.
    fn row(&self, px: &mut [u8], y: u32, w: u32, h: u32) {
        let recolor = self.saturation != 1.0 || self.vibrance != 0.0;
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let ry = (y as f32 + 0.5 - cy) / cy;
        for (x, p) in px.chunks_exact_mut(3).enumerate() {
            let mut c = [self.lut[0][p[0] as usize], self.lut[1][p[1] as usize], self.lut[2][p[2] as usize]];
            if let Some(tone) = &self.tone {
                let k = tone[(luma(c) * TONE_STEPS as f32 + 0.5) as usize];
                // schiarendo, il canale più alto si ferma al bianco: la tinta non cambia
                let k = if k > 1.0 { k.min((1.0 / c[0].max(c[1]).max(c[2]).max(1e-3)).max(1.0)) } else { k };
                c = c.map(|v| v * k);
            }
            if recolor {
                let l = luma(c);
                let mut s = self.saturation;
                if self.vibrance != 0.0 {
                    // la vividezza agisce sui colori spenti, meno su quelli già saturi e sulla pelle
                    let hi = c[0].max(c[1]).max(c[2]);
                    let sat = (hi - c[0].min(c[1]).min(c[2])) / hi.max(1e-3);
                    let skin = if c[0] > c[1] && c[1] > c[2] { 0.6 } else { 1.0 };
                    s *= 1.0 + self.vibrance * (1.0 - sat) * skin;
                }
                c = c.map(|v| l + (v - l) * s);
            }
            if self.vignette != 0.0 {
                let rx = (x as f32 + 0.5 - cx) / cx;
                // 0 al centro, 1 negli angoli
                let r = ((rx * rx + ry * ry) * 0.5).min(1.0);
                let t = r * r * (3.0 - 2.0 * r);
                c = if self.vignette > 0.0 {
                    c.map(|v| v * (1.0 - 0.8 * self.vignette * t))
                } else {
                    c.map(|v| v - (1.0 - v) * 0.8 * self.vignette * t)
                };
            }
            for (d, v) in p.iter_mut().zip(c) {
                *d = (v * 255.0 + 0.5) as u8;
            }
        }
    }
}

// -------------------------------------------------------------------- nitidezza

/// Maschera di contrasto sulla sola luminanza; valori negativi ammorbidiscono.
struct Sharpen {
    kernel: Vec<f32>,
    amount: f32,
}

impl Sharpen {
    fn new(e: &Edits, img: &Rgb) -> Option<Sharpen> {
        let s = unit(e.sharpness);
        // raggio proporzionale all'immagine: l'anteprima somiglia al risultato a piena risoluzione
        let sigma = (img.w.max(img.h) as f32 / 1600.0).min(6.0);
        if s == 0.0 || sigma < 0.3 {
            return None;
        }
        let r = (sigma * 2.0).ceil() as i32;
        let mut kernel: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
        let sum: f32 = kernel.iter().sum();
        kernel.iter_mut().for_each(|k| *k /= sum);
        Some(Sharpen { kernel, amount: if s > 0.0 { s * 1.5 } else { s } })
    }

    fn radius(&self) -> usize {
        self.kernel.len() / 2
    }

    /// `src` contiene le righe del risultato da `first`; `out` comincia dalla riga `y0`.
    fn run(&self, src: &[u8], first: usize, y0: usize, w: usize, out: &mut [u8]) {
        let r = self.radius();
        let rows = src.len() / (w * 3);
        let y_plane: Vec<f32> = src.chunks_exact(3).map(|p| luma([p[0] as f32, p[1] as f32, p[2] as f32])).collect();
        let mut line = vec![0f32; w + 2 * r];
        for (i, dst) in out.chunks_exact_mut(w * 3).enumerate() {
            let at = y0 + i - first;
            line.fill(0.0);
            for (j, k) in self.kernel.iter().enumerate() {
                let row = (at + j).saturating_sub(r).min(rows - 1) * w;
                for (d, s) in line[r..r + w].iter_mut().zip(&y_plane[row..row + w]) {
                    *d += s * k;
                }
            }
            let (a, b) = (line[r], line[r + w - 1]);
            line[..r].fill(a);
            line[r + w..].fill(b);
            let (own, px) = (&y_plane[at * w..], &src[at * w * 3..]);
            for (x, d) in dst.chunks_exact_mut(3).enumerate() {
                let blur: f32 = self.kernel.iter().zip(&line[x..]).map(|(k, v)| k * v).sum();
                let diff = own[x] - blur;
                // le differenze minime sono rumore: accentuarle sporca cieli e pelle
                let diff = if self.amount > 0.0 { diff - diff.clamp(-1.5, 1.5) } else { diff };
                for c in 0..3 {
                    d[c] = (px[x * 3 + c] as f32 + diff * self.amount + 0.5) as u8;
                }
            }
        }
    }
}

// ----------------------------------------------------------------- applicazione

/// Dimensioni del risultato partendo da un'immagine dritta `w`×`h`.
pub fn output_size(w: u32, h: u32, e: &Edits) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (w, h);
    }
    let g = geometry(w, h, e);
    (g.w, g.h)
}

pub fn apply(img: Rgb, e: &Edits) -> Rgb {
    if img.w == 0 || img.h == 0 || img.px.len() < img.w as usize * img.h as usize * 3 {
        return img;
    }
    let geo = geometry(img.w, img.h, e);
    let color = Color::new(e);
    let sharpen = Sharpen::new(e, &img);
    if color.is_none() && sharpen.is_none() && geo.is_identity(&img) {
        return img;
    }
    let (w, h) = (geo.w as usize, geo.h as usize);
    let mut px = vec![0u8; w * h * 3];
    let margin = sharpen.as_ref().map_or(0, Sharpen::radius);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    // sotto qualche decina di righe avviare un thread costa più del lavoro
    let band = h.div_ceil(threads).max(32);
    std::thread::scope(|s| {
        for (i, out) in px.chunks_mut(band * w * 3).enumerate() {
            let (img, geo, color, sharpen) = (&img, &geo, &color, &sharpen);
            s.spawn(move || {
                let y0 = i * band;
                let render = |first: usize, rows: &mut [u8]| {
                    for (j, row) in rows.chunks_exact_mut(w * 3).enumerate() {
                        let y = (first + j) as u32;
                        geo.row(img, y, row);
                        if let Some(c) = color {
                            c.row(row, y, geo.w, geo.h);
                        }
                    }
                };
                let Some(sh) = sharpen else { return render(y0, out) };
                // la sfocatura legge anche qualche riga delle fasce vicine
                let first = y0.saturating_sub(margin);
                let last = (y0 + out.len() / (w * 3) + margin).min(h);
                let mut tmp = vec![0u8; (last - first) * w * 3];
                render(first, &mut tmp);
                sh.run(&tmp, first, y0, w, out);
            });
        }
    });
    Rgb { w: geo.w, h: geo.h, px }
}

/// "Migliora": sceglie luce e colore guardando l'istogramma (niente geometria).
pub fn auto(img: &Rgb) -> Edits {
    let mut e = Edits::default();
    let mut hist = [0u32; 256];
    let (mut n, mut sat) = (0u32, 0f32);
    // un campione ogni qualche pixel basta per l'istogramma
    let step = (img.px.len() / 3 / 200_000).max(1);
    for p in img.px.chunks_exact(3).step_by(step) {
        hist[luma([p[0] as f32, p[1] as f32, p[2] as f32]).round() as usize] += 1;
        let hi = p[0].max(p[1]).max(p[2]);
        sat += (hi - p[0].min(p[1]).min(p[2])) as f32 / hi.max(1) as f32;
        n += 1;
    }
    if n == 0 {
        return e;
    }
    let percentile = |q: f32| {
        let mut left = (n as f32 * q) as i64;
        let i = hist.iter().position(|c| {
            left -= *c as i64;
            left < 0
        });
        i.unwrap_or(255) as f32 / 255.0
    };
    let (lo, mid, hi) = (percentile(0.005), percentile(0.5), percentile(0.995));
    // immagine quasi uniforme (cielo, foglio bianco, buio): non c'è niente da stirare
    if hi - lo < 0.1 {
        return e;
    }
    let round = |v: f32| (v * 100.0).round() / 100.0;
    let share = |a: usize, b: usize| hist[a..b].iter().sum::<u32>() as f32 / n as f32;

    // le luci arrivano vicino al bianco, senza trasformare una notte in giorno
    if hi < 0.95 {
        let stops = (to_linear(0.96) / to_linear(hi.max(0.05))).log2();
        e.exposure = round((stops * 0.7 / EXPOSURE_STOPS).min(0.35));
    }
    let look = |v: f32, e: &Edits| curve(v, e, 1.0);
    e.black = round((((look(lo, &e) - 0.02) / BLACK_RANGE) * 0.8).clamp(0.0, 0.6));
    // mezzi toni a metà strada verso il grigio medio; una foto chiara (neve, cielo) resta chiara
    let m = look(mid, &e).clamp(0.05, 0.95);
    let target = m + (0.46 - m) * 0.5;
    let g = target * (1.0 - m) / (m * (1.0 - target));
    e.brightness = round((g.log2() / BRIGHTNESS_STOPS).clamp(-0.08, 0.4));
    e.shadows = round((share(0, 64) * 0.7).min(0.35));
    e.highlights = 0.0 - round((share(225, 256) * 1.5).min(0.4));
    e.contrast = round(((0.85 - (look(hi, &e) - look(lo, &e))) * 0.4).clamp(0.05, 0.2));
    let sat = sat / n as f32;
    // le foto quasi in bianco e nero restano tali
    if sat > 0.04 {
        e.vibrance = round(((0.5 - sat) * 0.6).clamp(0.05, 0.25));
    }
    e
}

/// Decodifica il file e applica le modifiche. `max` = lato massimo del risultato, 0 = piena.
pub fn render(path: &Path, e: &Edits, max: i32) -> Result<Rgb, String> {
    Ok(apply(crate::wic::decode_with(path, |w, h| source_size(w, h, e, max))?, e))
}

/// Lato a cui decodificare un'immagine `w`×`h` perché il risultato, dopo il ritaglio,
/// arrivi a `max` senza superarlo. 0 = piena risoluzione.
fn source_size(w: u32, h: u32, e: &Edits, max: i32) -> i32 {
    let long = |w, h| {
        let (a, b) = output_size(w, h, e);
        a.max(b) as i32
    };
    let full = long(w, h);
    if max <= 0 || full <= max {
        return 0;
    }
    let mut n = (w.max(h) as f64 * max as f64 / full as f64).ceil() as i32;
    // gli arrotondamenti possono dare un pixel di troppo
    while n > 1 && {
        let (a, b) = crate::wic::fit(w, h, n);
        long(a, b) > max
    } {
        n -= 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pixel tutti diversi, per riconoscere le posizioni.
    fn sample(w: u32, h: u32) -> Rgb {
        let px = (0..h).flat_map(|y| (0..w).flat_map(move |x| [x as u8, y as u8, (x * 7 + y * 13) as u8])).collect();
        Rgb { w, h, px }
    }

    fn at(i: &Rgb, x: u32, y: u32) -> [u8; 3] {
        let p = ((y * i.w + x) * 3) as usize;
        [i.px[p], i.px[p + 1], i.px[p + 2]]
    }

    fn flat(w: u32, h: u32, c: [u8; 3]) -> Rgb {
        Rgb { w, h, px: c.repeat((w * h) as usize) }
    }

    #[test]
    fn neutral_is_identity() {
        let src = sample(90, 70);
        for e in [
            Edits::default(),
            Edits { crop: Some(Crop { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }), ..Default::default() },
            Edits { exposure: f32::NAN, angle: f32::NAN, filter: "sconosciuto".into(), ..Default::default() },
        ] {
            assert_eq!(apply(sample(90, 70), &e).px, src.px);
        }
        // passando davvero dalla LUT i valori neutri tornano gli stessi
        for i in 0..=255u8 {
            let v = i as f32 / 255.0;
            assert_eq!((curve(v, &Edits::default(), 1.0) * 255.0 + 0.5) as u8, i);
        }
    }

    #[test]
    fn quarter_turns_and_flip() {
        let (w, h) = (50, 30);
        let src = sample(w, h);
        let r = |rot, flip| apply(sample(w, h), &Edits { rot, flip, ..Default::default() });
        let cw = r(1, false);
        assert_eq!((cw.w, cw.h), (h, w));
        // in senso orario l'angolo in basso a sinistra finisce in alto a sinistra
        assert_eq!(at(&cw, 0, 0), at(&src, 0, h - 1));
        assert_eq!(at(&cw, h - 1, 0), at(&src, 0, 0));
        assert_eq!(at(&r(2, false), 0, 0), at(&src, w - 1, h - 1));
        assert_eq!(at(&r(3, false), 0, 0), at(&src, w - 1, 0));
        assert_eq!(at(&r(0, true), 0, 4), at(&src, w - 1, 4));
        // prima si ruota, poi si specchia
        assert_eq!(at(&r(1, true), 0, 0), at(&src, 0, 0));
        assert_eq!(at(&r(1, true), 3, 8), at(&cw, h - 1 - 3, 8));
        // quattro quarti di giro riportano all'inizio
        let mut i = sample(w, h);
        for _ in 0..4 {
            i = apply(i, &Edits { rot: 1, ..Default::default() });
        }
        assert_eq!(i.px, src.px);
    }

    #[test]
    fn crop_is_exact() {
        let src = sample(100, 80);
        let e = Edits { crop: Some(Crop { x: 0.25, y: 0.5, w: 0.5, h: 0.25 }), ..Default::default() };
        let r = apply(sample(100, 80), &e);
        assert_eq!((r.w, r.h), (50, 20));
        assert_eq!(at(&r, 0, 0), at(&src, 25, 40));
        assert_eq!(at(&r, 49, 19), at(&src, 74, 59));
    }

    #[test]
    fn straighten_direction_and_no_borders() {
        // croce: una riga scura orizzontale al centro, che girando in senso orario scende a destra
        let (w, h) = (400u32, 300u32);
        let mut img = flat(w, h, [200; 3]);
        for y in 148..152 {
            for x in 0..w {
                let p = ((y * w + x) * 3) as usize;
                img.px[p..p + 3].fill(0);
            }
        }
        let r = apply(img, &Edits { angle: 10.0, ..Default::default() });
        let dark = |x: u32| (0..r.h).filter(|y| at(&r, x, *y)[0] < 100).sum::<u32>() as f32
            / (0..r.h).filter(|y| at(&r, x, *y)[0] < 100).count() as f32;
        let (left, right) = (dark(0), dark(r.w - 1));
        let slope = (right - left) / (r.w - 1) as f32;
        assert!((slope - 10f32.to_radians().tan()).abs() < 0.02, "pendenza {slope}");
        assert!((r.w as f32 / r.h as f32 - 4.0 / 3.0).abs() < 0.02);
        // il ritaglio automatico non esce mai dall'originale
        for (w, h) in [(400, 300), (300, 400), (1000, 100), (7, 5)] {
            for angle in [-45.0, -12.5, -0.3, 0.01, 3.0, 30.0, 45.0] {
                for rot in 0..4 {
                    let g = geometry(w, h, &Edits { angle, rot, flip: rot == 1, ..Default::default() });
                    for (x, y) in [(0, 0), (g.w - 1, 0), (0, g.h - 1), (g.w - 1, g.h - 1)] {
                        let p = |c: usize| g.o[c] + x as f64 * g.dx[c] + y as f64 * g.dy[c];
                        assert!(p(0) > -0.1 && p(0) < w as f64 + 0.1, "{w}x{h} {angle} {rot}: x {}", p(0));
                        assert!(p(1) > -0.1 && p(1) < h as f64 + 0.1, "{w}x{h} {angle} {rot}: y {}", p(1));
                    }
                }
            }
        }
    }

    #[test]
    fn sizes_agree() {
        for (w, h) in [(1, 1), (2, 1), (33, 47), (640, 480), (301, 7)] {
            for angle in [0.0, 1.5, -20.0, 45.0, 1e9, f32::NEG_INFINITY] {
                for rot in [0, 1, 2, 3, 7, 255] {
                    for crop in [
                        None,
                        Some(Crop { x: 0.1, y: 0.2, w: 0.333, h: 0.777 }),
                        Some(Crop { x: 1.0, y: 1.0, w: 0.0, h: 0.0 }),
                        Some(Crop { x: -3.0, y: 0.5, w: 9.0, h: -1.0 }),
                        Some(Crop { x: f32::NAN, y: 0.0, w: f32::INFINITY, h: 1.0 }),
                    ] {
                        let e = Edits { angle, rot, crop, ..Default::default() };
                        let r = apply(sample(w, h), &e);
                        assert_eq!((r.w, r.h), output_size(w, h, &e), "{w}x{h} {e:?}");
                        assert_eq!(r.px.len(), (r.w * r.h * 3) as usize);
                        assert!(r.w > 0 && r.h > 0);
                    }
                }
            }
        }
        assert_eq!(output_size(0, 0, &Edits::default()), (0, 0));
        apply(Rgb { w: 0, h: 0, px: vec![] }, &Edits { rot: 1, sharpness: 1.0, ..Default::default() });
    }

    #[test]
    fn extremes_do_not_panic() {
        for v in [-1.0, 1.0, -1e30, 1e30, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for filter in
                ["", "vivid", "vivid-warm", "vivid-cool", "dramatic", "dramatic-warm", "dramatic-cool", "mono", "silvertone", "noir"]
            {
                let e = Edits {
                    angle: v,
                    exposure: v,
                    brightness: v,
                    contrast: v,
                    highlights: v,
                    shadows: v,
                    black: v,
                    saturation: v,
                    vibrance: v,
                    warmth: v,
                    tint: v,
                    sharpness: v,
                    vignette: v,
                    filter: filter.into(),
                    ..Default::default()
                };
                apply(sample(700, 90), &e);
            }
        }
        for i in [flat(1, 1, [0; 3]), flat(40, 40, [255; 3]), sample(200, 200), Rgb { w: 0, h: 0, px: vec![] }] {
            let e = auto(&i);
            apply(i, &e);
        }
    }

    #[test]
    fn adjustments_go_the_right_way() {
        let mid = [110u8, 100, 90];
        let run = |c: [u8; 3], e: Edits| at(&apply(flat(64, 64, c), &e), 32, 32);
        let y = |c: [u8; 3]| luma(c.map(|v| v as f32));
        let d = Edits::default;
        assert!(y(run(mid, Edits { exposure: 0.5, ..d() })) > y(mid) + 20.0);
        assert!(y(run(mid, Edits { brightness: -0.5, ..d() })) < y(mid) - 10.0);
        assert!(y(run([40; 3], Edits { shadows: 1.0, ..d() })) > 60.0);
        assert!(y(run([225; 3], Edits { highlights: -1.0, ..d() })) < 210.0);
        assert!(y(run([30; 3], Edits { black: 1.0, ..d() })) < 5.0);
        assert!(y(run([60; 3], Edits { contrast: 0.5, ..d() })) < 50.0);
        let warm = run(mid, Edits { warmth: 1.0, ..d() });
        assert!(warm[0] > mid[0] && warm[2] < mid[2]);
        assert!(run(mid, Edits { tint: 1.0, ..d() })[1] < mid[1]);
        for grey in [Edits { saturation: -1.0, ..d() }, Edits { filter: "mono".into(), ..d() }] {
            let c = run([200, 60, 30], grey);
            assert!(c[0].abs_diff(c[1]) <= 1 && c[1].abs_diff(c[2]) <= 1);
        }
        // nero e bianco non si spostano con ombre, luci, contrasto e luminosità
        let e = Edits { shadows: 1.0, highlights: -1.0, contrast: 1.0, brightness: 1.0, ..d() };
        assert_eq!((run([0; 3], e.clone()), run([255; 3], e)), ([0; 3], [255; 3]));
        // la vignettatura scurisce gli angoli, non il centro
        let v = apply(flat(101, 101, [200; 3]), &Edits { vignette: 1.0, ..d() });
        assert!(at(&v, 0, 0)[0] < 60 && at(&v, 50, 50)[0] == 200);
        for i in 0..1000 {
            for (s, h) in [(1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
                let t = |i: i32| tone(i as f32 / 1000.0, s, h);
                assert!(t(i + 1) >= t(i) - 1e-6, "curva non crescente in {i} con {s} {h}");
            }
        }
    }

    #[test]
    fn sharpen_bands_are_seamless() {
        // un bordo verticale uguale su tutte le righe: ogni fascia deve dare lo stesso risultato
        let (w, h) = (1600u32, 700u32);
        let px = (0..h).flat_map(|_| (0..w).flat_map(|x| [if x < 800 { 80u8 } else { 160 }; 3])).collect();
        let r = apply(Rgb { w, h, px }, &Edits { sharpness: 1.0, ..Default::default() });
        assert!(at(&r, 799, 9)[0] < 80 && at(&r, 800, 9)[0] > 160 && at(&r, 100, 9)[0] == 80);
        let row = (w * 3) as usize;
        assert!(r.px.chunks_exact(row).all(|l| l == &r.px[..row]));
    }

    #[test]
    fn source_size_reaches_max() {
        let crop = Some(Crop { x: 0.3, y: 0.3, w: 0.25, h: 0.2 });
        for (w, h) in [(4032, 3024), (3024, 4032), (8064, 6048)] {
            for angle in [0.0, 7.0] {
                for max in [256, 512, 1000] {
                    for rot in [0, 1] {
                        let e = Edits { crop, angle, rot, ..Default::default() };
                        let n = source_size(w, h, &e, max);
                        let (a, b) = crate::wic::fit(w, h, n);
                        let long = { let (a, b) = output_size(a, b, &e); a.max(b) as i32 };
                        let full = { let (a, b) = output_size(w, h, &e); a.max(b) as i32 };
                        assert!(long <= max && long >= max.min(full) - 2, "{w}x{h} {max}: {long}");
                    }
                }
            }
        }
    }

    #[test]
    fn auto_improves_a_dull_image() {
        // grigio spento tra 60 e 140: dopo deve usare più gamma
        let px = (0..300u32).flat_map(|y| (0..300u32).flat_map(move |x| [(60 + (x + y) * 80 / 600) as u8; 3])).collect();
        let img = Rgb { w: 300, h: 300, px };
        let e = auto(&img);
        assert!(e.exposure > 0.0 && e.black > 0.0 && e.crop.is_none() && e.angle == 0.0 && e.filter.is_empty());
        let r = apply(img, &e);
        assert!(r.px.iter().max().unwrap() - r.px.iter().min().unwrap() > 100);
        assert!(auto(&flat(50, 50, [250; 3])).is_empty());
    }

    /// Tempi dell'anteprima: `cargo test --lib preview_speed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn preview_speed() {
        let all = Edits {
            angle: 3.0,
            exposure: 0.2,
            contrast: 0.2,
            highlights: -0.3,
            shadows: 0.3,
            saturation: 0.1,
            vibrance: 0.2,
            warmth: 0.1,
            sharpness: 0.5,
            vignette: 0.3,
            filter: "vivid".into(),
            ..Default::default()
        };
        let light = Edits { exposure: 0.2, ..Default::default() };
        for (w, h) in [(1600, 1200), (4032, 3024)] {
            for (name, e) in [("solo esposizione", &light), ("tutto", &all)] {
                let mut t: Vec<_> = (0..9)
                    .map(|_| {
                        let img = sample(w, h);
                        let t = std::time::Instant::now();
                        std::hint::black_box(apply(img, e));
                        t.elapsed()
                    })
                    .collect();
                t.sort();
                println!("{w}x{h} {name}: mediana {:?}, massimo {:?}", t[4], t[8]);
            }
        }
    }

    /// Prova a mano sui file veri, in sola lettura:
    /// `WIC_TEST="a.heic;b.dng" WIC_OUT=dir cargo test --lib real_edits -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_edits() {
        crate::thumbs::init_thread();
        let out = std::path::PathBuf::from(std::env::var("WIC_OUT").unwrap());
        let filter = |f: &str| Edits { filter: f.into(), ..Default::default() };
        for (i, p) in std::env::var("WIC_TEST").unwrap().split(';').enumerate() {
            let path = Path::new(p);
            let improve = auto(&crate::wic::decode(path, 1600).unwrap());
            println!("{i} auto: {improve:?}");
            let crop = Some(Crop { x: 0.4, y: 0.4, w: 0.15, h: 0.15 });
            for (name, e) in [
                ("0-originale", Edits::default()),
                ("1-auto", improve),
                ("2-raddrizza", Edits { angle: 8.0, rot: 1, ..Default::default() }),
                ("3-ritaglio", Edits { crop, sharpness: 0.6, ..Default::default() }),
                ("4-vivid", filter("vivid")),
                ("5-vivid-warm", filter("vivid-warm")),
                ("6-vivid-cool", filter("vivid-cool")),
                ("7-dramatic", filter("dramatic")),
                ("8-dramatic-warm", filter("dramatic-warm")),
                ("9-mono", filter("mono")),
                ("a-silvertone", filter("silvertone")),
                ("b-noir", filter("noir")),
                ("c-ombre-luci", Edits { shadows: 0.8, highlights: -0.8, ..Default::default() }),
                ("d-caldo-vignetta", Edits { warmth: 0.6, vignette: 0.7, ..Default::default() }),
            ] {
                let r = render(path, &e, 480).unwrap();
                assert!(r.w.max(r.h) <= 480);
                std::fs::write(out.join(format!("e{i}-{name}.jpg")), crate::thumbs::encode_jpeg(&r, 90).unwrap())
                    .unwrap();
            }
        }
    }
}
