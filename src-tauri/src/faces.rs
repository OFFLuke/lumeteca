//! Riconoscimento dei volti, tutto in locale.
//!
//! - YuNet trova i volti e i 5 punti di riferimento (occhi, naso, angoli della bocca);
//! - il volto viene raddrizzato su un modello fisso di 112×112 px;
//! - SFace ne ricava un'impronta di 128 numeri: due volti della stessa persona hanno
//!   impronte vicine (similarità del coseno alta);
//! - le impronte vengono raggruppate in persone.
//!
//! I modelli (ONNX) vengono da OpenCV Zoo: YuNet (MIT) e SFace (Apache 2.0).

use crate::thumbs::{self, Rgb};
use crate::Library;
use ort::session::Session;
use ort::value::Tensor;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const DET_MODEL: &str = "face_detection_yunet_2023mar.onnx";
pub const REC_MODEL: &str = "face_recognition_sface_2021dec.onnx";

/// Versione dell'analisi: cambiarla fa rianalizzare tutte le foto.
pub const FACES_V: i64 = 1;

/// Lato lungo dell'immagine analizzata.
const RENDER: i32 = 1280;
/// Lato dell'ingresso di YuNet (fisso nel modello).
const DET_IN: u32 = 640;
const SCORE_MIN: f32 = 0.88;
const NMS_IOU: f32 = 0.3;
/// Volti più piccoli (in px sull'immagine analizzata) danno impronte poco affidabili.
const MIN_FACE_PX: f32 = 40.0;
/// Similarità minima per unire un volto a un gruppo.
const JOIN: f32 = 0.45;
/// Similarità minima tra i centri di due gruppi per considerarli la stessa persona.
/// Volutamente alta: una persona divisa in due si unisce a mano, due persone diverse
/// nello stesso gruppo non si separano più.
const MERGE: f32 = 0.6;
/// Lato del ritaglio salvato per la sezione Persone.
const CROP_PX: u32 = 192;

/// Posizione dei 5 punti nel volto raddrizzato (modello ArcFace, 112×112).
const TEMPLATE: [[f32; 2]; 5] = [
    [38.2946, 51.6963],
    [73.5318, 51.5014],
    [56.0252, 71.7366],
    [41.5493, 92.3655],
    [70.7299, 92.2041],
];

#[derive(Clone, Debug)]
pub struct Det {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub score: f32,
    /// occhio a sinistra nell'immagine, occhio a destra, naso, bocca sinistra, bocca destra
    pub lm: [[f32; 2]; 5],
}

pub struct Engine {
    det: Session,
    rec: Session,
    _env: ort::environment::Environment,
}

impl Engine {
    pub fn new(models: &Path) -> Result<Self, String> {
        let env = ort::init().with_name("lumeteca").build().map_err(|e| e.to_string())?;
        let open = |f: &str| -> Result<Session, String> {
            let path = models.join(f);
            if !path.is_file() {
                return Err(format!("modello mancante: {}", path.display()));
            }
            Session::builder(&env)
                .map_err(|e| e.to_string())?
                // due thread: l'analisi gira in sottofondo e non deve rubare la CPU all'interfaccia
                .with_intra_threads(2)
                .map_err(|e| e.to_string())?
                .commit_from_file(&path)
                .map_err(|e| e.to_string())
        };
        Ok(Engine { det: open(DET_MODEL)?, rec: open(REC_MODEL)?, _env: env })
    }

    /// Volti nell'immagine, in pixel dell'immagine.
    pub fn detect(&mut self, img: &Rgb) -> Result<Vec<Det>, String> {
        if img.w == 0 || img.h == 0 {
            return Ok(Vec::new());
        }
        // ridimensiona dentro 640×640 e riempie di nero il resto
        let scale = DET_IN as f32 / img.w.max(img.h) as f32;
        let nw = ((img.w as f32 * scale).round() as u32).clamp(1, DET_IN);
        let nh = ((img.h as f32 * scale).round() as u32).clamp(1, DET_IN);
        let src = image::RgbImage::from_raw(img.w, img.h, img.px.clone()).ok_or("immagine non valida")?;
        let small = image::imageops::resize(&src, nw, nh, image::imageops::FilterType::Triangle);
        let plane = (DET_IN * DET_IN) as usize;
        let mut input = vec![0f32; plane * 3];
        for (x, y, p) in small.enumerate_pixels() {
            let i = (y * DET_IN + x) as usize;
            // YuNet vuole BGR, valori 0–255
            input[i] = p[2] as f32;
            input[plane + i] = p[1] as f32;
            input[2 * plane + i] = p[0] as f32;
        }
        let tensor = Tensor::from_array(([1usize, 3, DET_IN as usize, DET_IN as usize], input))
            .map_err(|e| e.to_string())?;
        let out = self.det.run(ort::inputs!["input" => tensor]).map_err(|e| e.to_string())?;
        let mut dets = Vec::new();
        for stride in [8u32, 16, 32] {
            let get = |name: &str| -> Result<&[f32], String> {
                out[format!("{name}_{stride}").as_str()]
                    .try_extract_tensor::<f32>()
                    .map(|(_, d)| d)
                    .map_err(|e| e.to_string())
            };
            let (cls, obj, bbox, kps) = (get("cls")?, get("obj")?, get("bbox")?, get("kps")?);
            decode(stride, cls, obj, bbox, kps, &mut dets);
        }
        let mut dets = nms(dets, NMS_IOU);
        for d in &mut dets {
            d.x /= scale;
            d.y /= scale;
            d.w /= scale;
            d.h /= scale;
            for p in &mut d.lm {
                p[0] /= scale;
                p[1] /= scale;
            }
        }
        Ok(dets)
    }

    /// Impronta del volto, normalizzata (lunghezza 1).
    pub fn embed(&mut self, img: &Rgb, d: &Det) -> Result<Vec<f32>, String> {
        let face = align(img, &d.lm);
        let plane = 112 * 112;
        let mut input = vec![0f32; plane * 3];
        for i in 0..plane {
            // SFace vuole RGB, valori 0–255
            input[i] = face[i * 3] as f32;
            input[plane + i] = face[i * 3 + 1] as f32;
            input[2 * plane + i] = face[i * 3 + 2] as f32;
        }
        let tensor = Tensor::from_array(([1usize, 3, 112, 112], input)).map_err(|e| e.to_string())?;
        let out = self.rec.run(ort::inputs!["data" => tensor]).map_err(|e| e.to_string())?;
        let (_, v) = out[0].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        let mut v = v.to_vec();
        normalize(&mut v);
        Ok(v)
    }
}

/// Decodifica le uscite di YuNet per una scala (`stride` px per cella).
fn decode(stride: u32, cls: &[f32], obj: &[f32], bbox: &[f32], kps: &[f32], out: &mut Vec<Det>) {
    let cols = (DET_IN / stride) as usize;
    let s = stride as f32;
    for idx in 0..cls.len().min(obj.len()) {
        let score = (cls[idx].clamp(0.0, 1.0) * obj[idx].clamp(0.0, 1.0)).sqrt();
        if score < SCORE_MIN {
            continue;
        }
        let (r, c) = ((idx / cols) as f32, (idx % cols) as f32);
        let b = &bbox[idx * 4..idx * 4 + 4];
        let cx = (c + b[0]) * s;
        let cy = (r + b[1]) * s;
        let w = b[2].exp() * s;
        let h = b[3].exp() * s;
        let k = &kps[idx * 10..idx * 10 + 10];
        let mut lm = [[0f32; 2]; 5];
        for (n, p) in lm.iter_mut().enumerate() {
            *p = [(k[2 * n] + c) * s, (k[2 * n + 1] + r) * s];
        }
        out.push(Det { x: cx - w / 2.0, y: cy - h / 2.0, w, h, score, lm });
    }
}

fn iou(a: &Det, b: &Det) -> f32 {
    let x1 = a.x.max(b.x);
    let y1 = a.y.max(b.y);
    let x2 = (a.x + a.w).min(b.x + b.w);
    let y2 = (a.y + a.h).min(b.y + b.h);
    let inter = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
    let union = a.w * a.h + b.w * b.h - inter;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

fn nms(mut dets: Vec<Det>, thr: f32) -> Vec<Det> {
    dets.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut keep: Vec<Det> = Vec::new();
    for d in dets {
        if keep.iter().all(|k| iou(k, &d) <= thr) {
            keep.push(d);
        }
    }
    keep
}

/// Trasformazione di similitudine (rotazione + scala + traslazione) che porta `src` su
/// `dst` ai minimi quadrati: x' = a·x − b·y + tx, y' = b·x + a·y + ty.
fn similarity(src: &[[f32; 2]; 5], dst: &[[f32; 2]; 5]) -> [f32; 4] {
    let n = src.len() as f32;
    let (mut sx, mut sy, mut dx, mut dy) = (0f32, 0f32, 0f32, 0f32);
    for i in 0..5 {
        sx += src[i][0];
        sy += src[i][1];
        dx += dst[i][0];
        dy += dst[i][1];
    }
    let (sx, sy, dx, dy) = (sx / n, sy / n, dx / n, dy / n);
    let (mut na, mut nb, mut den) = (0f32, 0f32, 0f32);
    for i in 0..5 {
        let (x, y) = (src[i][0] - sx, src[i][1] - sy);
        let (u, v) = (dst[i][0] - dx, dst[i][1] - dy);
        na += x * u + y * v;
        nb += x * v - y * u;
        den += x * x + y * y;
    }
    if den <= f32::EPSILON {
        return [1.0, 0.0, dx - sx, dy - sy];
    }
    let (a, b) = (na / den, nb / den);
    [a, b, dx - (a * sx - b * sy), dy - (b * sx + a * sy)]
}

/// Volto raddrizzato 112×112, RGB.
fn align(img: &Rgb, lm: &[[f32; 2]; 5]) -> Vec<u8> {
    let [a, b, tx, ty] = similarity(lm, &TEMPLATE);
    let k = a * a + b * b;
    let mut out = vec![0u8; 112 * 112 * 3];
    if k <= f32::EPSILON {
        return out;
    }
    for v in 0..112 {
        for u in 0..112 {
            // dal pixel di arrivo al punto di partenza (trasformazione inversa)
            let (pu, pv) = (u as f32 - tx, v as f32 - ty);
            let x = (a * pu + b * pv) / k;
            let y = (-b * pu + a * pv) / k;
            let px = sample(img, x, y);
            let o = (v * 112 + u) * 3;
            out[o..o + 3].copy_from_slice(&px);
        }
    }
    out
}

/// Lettura bilineare; fuori dall'immagine è nero.
fn sample(img: &Rgb, x: f32, y: f32) -> [u8; 3] {
    let (w, h) = (img.w as i64, img.h as i64);
    let (x0, y0) = (x.floor() as i64, y.floor() as i64);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |xx: i64, yy: i64, c: usize| -> f32 {
        if xx < 0 || yy < 0 || xx >= w || yy >= h {
            0.0
        } else {
            img.px[((yy * w + xx) * 3) as usize + c] as f32
        }
    };
    let mut out = [0u8; 3];
    for (c, o) in out.iter_mut().enumerate() {
        let top = at(x0, y0, c) * (1.0 - fx) + at(x0 + 1, y0, c) * fx;
        let bot = at(x0, y0 + 1, c) * (1.0 - fx) + at(x0 + 1, y0 + 1, c) * fx;
        *o = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
    }
    out
}

fn normalize(v: &mut [f32]) {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Scarta i volti troppo piccoli o di profilo: le loro impronte confondono i gruppi.
fn usable(d: &Det) -> bool {
    if d.w < MIN_FACE_PX || d.h < MIN_FACE_PX {
        return false;
    }
    let eyes = ((d.lm[1][0] - d.lm[0][0]).powi(2) + (d.lm[1][1] - d.lm[0][1]).powi(2)).sqrt();
    if eyes < 0.22 * d.w {
        return false;
    }
    // il naso deve stare (più o meno) tra i due occhi
    let (l, r) = (d.lm[0][0].min(d.lm[1][0]), d.lm[0][0].max(d.lm[1][0]));
    let margin = (r - l) * 0.1;
    d.lm[2][0] > l - margin && d.lm[2][0] < r + margin
}

/// Ritaglio quadrato attorno al volto, per le miniature della sezione Persone.
fn crop(img: &Rgb, d: &Det) -> Option<Vec<u8>> {
    let side = (d.w.max(d.h) * 1.6).min(img.w.min(img.h) as f32).max(1.0);
    let cx = d.x + d.w / 2.0;
    let cy = d.y + d.h / 2.0;
    let x0 = (cx - side / 2.0).clamp(0.0, img.w as f32 - side) as u32;
    let y0 = (cy - side / 2.0).clamp(0.0, img.h as f32 - side) as u32;
    let side = side as u32;
    let src = image::RgbImage::from_raw(img.w, img.h, img.px.clone())?;
    let sub = image::imageops::crop_imm(&src, x0, y0, side, side).to_image();
    let small = image::imageops::resize(&sub, CROP_PX, CROP_PX, image::imageops::FilterType::Triangle);
    let out = Rgb { w: CROP_PX, h: CROP_PX, px: small.into_raw() };
    thumbs::encode_jpeg(&out, 85).ok()
}

pub fn crop_path(lib: &Library, face_id: i64) -> PathBuf {
    lib.data
        .join("faces")
        .join(format!("{:03}", face_id / 1000))
        .join(format!("{face_id}.jpg"))
}

fn emb_to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn blob_to_emb(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

// ------------------------------------------------------------------ analisi in sottofondo

#[derive(Clone, Serialize)]
pub struct FaceProgress {
    pub done: usize,
    pub total: usize,
}

/// Dimentica i volti di file cambiati o rimossi: verranno rianalizzati.
pub fn forget_assets(conn: &Connection, lib: &Library, ids: &[i64]) -> rusqlite::Result<()> {
    let mut sel = conn.prepare("SELECT id FROM faces WHERE asset_id=?1")?;
    let mut del = conn.prepare("DELETE FROM faces WHERE asset_id=?1")?;
    let mut reset = conn.prepare("UPDATE assets SET faces_v=0 WHERE id=?1")?;
    for id in ids {
        let faces: Vec<i64> = sel.query_map([id], |r| r.get(0))?.flatten().collect();
        for f in faces {
            let _ = std::fs::remove_file(crop_path(lib, f));
        }
        del.execute([id])?;
        reset.execute([id])?;
    }
    Ok(())
}

/// Analizza le foto non ancora viste e raggruppa i volti.
/// `keep_going` diventa falso quando l'analisi va interrotta (libreria cambiata).
pub fn run(
    lib: &Library,
    models: &Path,
    keep_going: &dyn Fn() -> bool,
    progress: &dyn Fn(FaceProgress),
    updated: &dyn Fn(),
) -> Result<(), String> {
    let conn = crate::db::open(&lib.db).map_err(|e| e.to_string())?;
    // volti di file rimossi dall'indice, persone rimaste senza volti
    conn.execute_batch(
        "DELETE FROM faces WHERE asset_id NOT IN (SELECT id FROM assets);
         DELETE FROM persons WHERE id NOT IN (SELECT DISTINCT person_id FROM faces WHERE person_id IS NOT NULL);",
    )
    .map_err(|e| e.to_string())?;

    const PENDING: &str = "FROM assets WHERE faces_v < ?1 AND kind=0 AND cloud=0
        AND dup=0 AND hidden=0 AND trashed_at IS NULL AND screenshot=0 AND screen_recording=0";
    let total: usize = conn
        .query_row(&format!("SELECT COUNT(*) {PENDING}"), [FACES_V], |r| r.get::<_, i64>(0))
        .map_err(|e| e.to_string())? as usize;
    let unassigned: i64 = conn
        .query_row("SELECT COUNT(*) FROM faces WHERE person_id IS NULL", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if total == 0 {
        if unassigned > 0 {
            cluster(&conn).map_err(|e| e.to_string())?;
            updated();
        }
        return Ok(());
    }

    let mut engine = Engine::new(models)?;
    thumbs::init_thread();
    let mut done = 0usize;
    let mut since_cluster = 0usize;
    progress(FaceProgress { done, total });
    loop {
        if !keep_going() {
            return Ok(());
        }
        let batch: Vec<(i64, String)> = {
            let mut st = conn
                .prepare(&format!("SELECT id, path {PENDING} ORDER BY taken DESC LIMIT 32"))
                .map_err(|e| e.to_string())?;
            let rows = st
                .query_map([FACES_V], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(|e| e.to_string())?;
            rows.flatten().collect()
        };
        if batch.is_empty() {
            break;
        }
        for (id, path) in batch {
            let found = analyze(&mut engine, Path::new(&path));
            let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
            for (d, emb, img_w, img_h, jpg) in found {
                tx.execute(
                    "INSERT INTO faces(asset_id,x,y,w,h,score,emb) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                    params![
                        id,
                        d.x / img_w,
                        d.y / img_h,
                        d.w / img_w,
                        d.h / img_h,
                        d.score,
                        emb_to_blob(&emb)
                    ],
                )
                .map_err(|e| e.to_string())?;
                let face_id = tx.last_insert_rowid();
                if let Some(jpg) = jpg {
                    let p = crop_path(lib, face_id);
                    if let Some(dir) = p.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(p, jpg);
                }
            }
            // anche se l'immagine non si legge: non riproviamo a ogni avvio
            tx.execute("UPDATE assets SET faces_v=?2 WHERE id=?1", params![id, FACES_V])
                .map_err(|e| e.to_string())?;
            tx.commit().map_err(|e| e.to_string())?;
            done += 1;
            since_cluster += 1;
            if done % 8 == 0 {
                progress(FaceProgress { done, total });
            }
        }
        // ogni tanto raggruppa, così le persone compaiono mentre l'analisi va avanti
        if since_cluster >= 400 {
            since_cluster = 0;
            cluster(&conn).map_err(|e| e.to_string())?;
            updated();
        }
    }
    cluster(&conn).map_err(|e| e.to_string())?;
    progress(FaceProgress { done: total, total });
    updated();
    Ok(())
}

type Found = (Det, Vec<f32>, f32, f32, Option<Vec<u8>>);

fn analyze(engine: &mut Engine, path: &Path) -> Vec<Found> {
    let img = match thumbs::photo_image(path, RENDER, false).or_else(|_| thumbs::embedded_jpeg(path, RENDER)) {
        Ok(i) => i,
        Err(_) => return Vec::new(),
    };
    let dets = match engine.detect(&img) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("faces detect {}: {e}", path.display());
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    for d in dets.into_iter().filter(usable) {
        match engine.embed(&img, &d) {
            Ok(emb) => {
                let jpg = crop(&img, &d);
                out.push((d, emb, img.w as f32, img.h as f32, jpg));
            }
            Err(e) => eprintln!("faces embed {}: {e}", path.display()),
        }
    }
    out
}

// ---------------------------------------------------------------------- raggruppamento

struct Group {
    /// id della persona fissa, se il gruppo è una persona fissa
    person: Option<i64>,
    sum: Vec<f32>,
    centre: Vec<f32>,
    faces: Vec<i64>,
}

impl Group {
    fn new(person: Option<i64>) -> Self {
        Group { person, sum: vec![0.0; 128], centre: vec![0.0; 128], faces: Vec::new() }
    }

    fn add(&mut self, face: i64, emb: &[f32]) {
        for (s, e) in self.sum.iter_mut().zip(emb) {
            *s += e;
        }
        self.centre = self.sum.clone();
        normalize(&mut self.centre);
        self.faces.push(face);
    }
}

/// Raggruppa i volti in persone.
///
/// Solo le persone unite a mano restano ferme: i loro volti fanno da riferimento. Tutti
/// gli altri volti vengono raggruppati da capo a ogni giro (pochi millisecondi), così un
/// errore fatto quando i volti erano pochi non resta per sempre. Ogni gruppo riprende la
/// persona già salvata che ha più volti al suo interno, prima quelle con un nome: il nome
/// segue la maggior parte dei suoi volti e gli id restano stabili. Due gruppi che
/// appartengono a persone con nomi diversi non vengono mai uniti.
pub fn cluster(conn: &Connection) -> rusqlite::Result<()> {
    let mut fixed: HashMap<i64, bool> = HashMap::new();
    let mut named: std::collections::HashSet<i64> = std::collections::HashSet::new();
    {
        let mut st = conn.prepare("SELECT id, keep, name IS NOT NULL FROM persons")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, bool>(1)?, r.get::<_, bool>(2)?)))?;
        for (id, keep, has_name) in rows.flatten() {
            fixed.insert(id, keep);
            if has_name {
                named.insert(id);
            }
        }
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut by_person: HashMap<i64, usize> = HashMap::new();
    // (id volto, embedding, persona attuale)
    let mut loose: Vec<(i64, Vec<f32>, Option<i64>)> = Vec::new();
    {
        let mut st = // i volti corretti a mano non si toccano
        conn.prepare("SELECT id, person_id, emb FROM faces WHERE manual = 0 ORDER BY id")?;
        let rows = st.query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, Vec<u8>>(2)?))
        })?;
        for (id, person, blob) in rows.flatten() {
            let emb = blob_to_emb(&blob);
            if emb.len() != 128 {
                continue;
            }
            match person {
                Some(p) if fixed.get(&p).copied().unwrap_or(false) => {
                    let gi = *by_person.entry(p).or_insert_with(|| {
                        groups.push(Group::new(Some(p)));
                        groups.len() - 1
                    });
                    groups[gi].add(id, &emb);
                }
                _ => loose.push((id, emb, person)),
            }
        }
    }
    let fixed_groups = groups.len();
    let is_fixed = |i: usize| i < fixed_groups;

    // 1. ogni volto libero va nel gruppo più simile, o ne apre uno nuovo
    let mut member: Vec<usize> = Vec::with_capacity(loose.len());
    for (id, emb, _) in &loose {
        let best = groups
            .iter()
            .enumerate()
            .map(|(i, g)| (i, dot(&g.centre, emb)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let gi = match best {
            Some((i, s)) if s >= JOIN => i,
            _ => {
                groups.push(Group::new(None));
                groups.len() - 1
            }
        };
        groups[gi].add(*id, emb);
        member.push(gi);
    }
    let n = groups.len();

    // voti: quante facce di ogni persona già salvata sono finite in ogni gruppo
    let mut votes: Vec<HashMap<i64, usize>> = vec![HashMap::new(); n];
    for ((_, _, old), &gi) in loose.iter().zip(&member) {
        if let Some(p) = old {
            *votes[gi].entry(*p).or_default() += 1;
        }
    }
    // la persona con nome a cui appartiene un gruppo (la più votata), se c'è
    let owner_of = |v: &HashMap<i64, usize>| {
        v.iter().filter(|(p, _)| named.contains(*p)).max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).map(|(&p, _)| p)
    };
    let mut owner: Vec<Option<i64>> = (0..n)
        .map(|i| if is_fixed(i) { groups[i].person } else { owner_of(&votes[i]) })
        .collect();

    // 2. unisce i gruppi i cui centri sono molto vicini, mai due persone fisse né due
    // persone con nomi diversi. Le coppie vanno dalla più simile alla meno simile e ogni
    // unione ricontrolla i centri dei gruppi già uniti: così A~B e B~C non trascinano
    // insieme A e C diversi.
    let mut parent: Vec<usize> = (0..n).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
    for i in 0..n {
        for j in i + 1..n {
            let s = dot(&groups[i].centre, &groups[j].centre);
            if s >= MERGE {
                pairs.push((s, i, j));
            }
        }
    }
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut sums: Vec<Vec<f32>> = groups.iter().map(|g| g.sum.clone()).collect();
    let mut sizes: Vec<usize> = groups.iter().map(|g| g.faces.len()).collect();
    let mut fixed_root: Vec<bool> = (0..n).map(is_fixed).collect();
    for (_, i, j) in pairs {
        let (ri, rj) = (root(&mut parent, i), root(&mut parent, j));
        if ri == rj || (fixed_root[ri] && fixed_root[rj]) {
            continue;
        }
        if matches!((owner[ri], owner[rj]), (Some(a), Some(b)) if a != b) {
            continue;
        }
        let (mut ci, mut cj) = (sums[ri].clone(), sums[rj].clone());
        normalize(&mut ci);
        normalize(&mut cj);
        if dot(&ci, &cj) < MERGE {
            continue;
        }
        // la radice resta la persona fissa, altrimenti il gruppo con più volti
        let (keep, gone) = if fixed_root[rj] || (!fixed_root[ri] && sizes[rj] > sizes[ri]) {
            (rj, ri)
        } else {
            (ri, rj)
        };
        parent[gone] = keep;
        sizes[keep] += sizes[gone];
        fixed_root[keep] |= fixed_root[gone];
        owner[keep] = owner[keep].or(owner[gone]);
        let add = std::mem::take(&mut sums[gone]);
        for (a, b) in sums[keep].iter_mut().zip(add) {
            *a += b;
        }
        let add = std::mem::take(&mut votes[gone]);
        for (p, c) in add {
            *votes[keep].entry(p).or_default() += c;
        }
    }
    let roots: Vec<usize> = (0..n).map(|i| root(&mut parent, i)).collect();

    // 3. la persona di ogni gruppo: quella fissa, altrimenti la persona già salvata più
    // votata (prima quelle con un nome; ognuna usata una volta sola, prima i gruppi più
    // grandi), altrimenti una nuova
    let mut person_of: Vec<Option<i64>> = vec![None; n];
    let mut used: std::collections::HashSet<i64> = std::collections::HashSet::new();
    for r in 0..fixed_groups {
        if roots[r] == r {
            person_of[r] = groups[r].person;
            used.extend(groups[r].person);
        }
    }
    let mut order: Vec<usize> = (0..n).filter(|&r| roots[r] == r && person_of[r].is_none()).collect();
    order.sort_by(|&a, &b| sizes[b].cmp(&sizes[a]));
    for &r in &order {
        let mut cand: Vec<(i64, usize)> = votes[r].iter().map(|(&p, &c)| (p, c)).collect();
        cand.sort_by(|a, b| named.contains(&b.0).cmp(&named.contains(&a.0)).then(b.1.cmp(&a.1)).then(a.0.cmp(&b.0)));
        if let Some(&(p, _)) = cand.iter().find(|(p, _)| !used.contains(p) && !fixed.get(p).copied().unwrap_or(false)) {
            used.insert(p);
            person_of[r] = Some(p);
        }
    }

    // 4. salva solo ciò che cambia
    let tx = conn.unchecked_transaction()?;
    for &r in &order {
        if person_of[r].is_none() {
            tx.execute("INSERT INTO persons(name) VALUES(NULL)", [])?;
            person_of[r] = Some(tx.last_insert_rowid());
        }
    }
    {
        let mut set = tx.prepare("UPDATE faces SET person_id=?2 WHERE id=?1")?;
        for ((id, _, old), &gi) in loose.iter().zip(&member) {
            let target = person_of[roots[gi]];
            if *old != target {
                set.execute(params![id, target])?;
            }
        }
    }
    // le persone senza più volti spariscono, anche con un nome (il nome è passato a un
    // gruppo che non c'è più)
    tx.execute(
        "DELETE FROM persons WHERE keep = 0
           AND id NOT IN (SELECT DISTINCT person_id FROM faces WHERE person_id IS NOT NULL)",
        [],
    )?;
    tx.commit()
}

// -------------------------------------------------------------------------- comandi

/// Un volto trovato in una foto, con la sua persona.
#[derive(Serialize)]
pub struct AssetFace {
    pub id: i64,
    pub person: Option<i64>,
    pub name: Option<String>,
    /// riquadro normalizzato 0..1 sull'immagine già ruotata
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Chi c'è in una foto, da sinistra a destra (esclusi i volti segnati "non è lui").
pub fn faces_of(conn: &Connection, asset: i64) -> rusqlite::Result<Vec<AssetFace>> {
    let mut st = conn.prepare(
        "SELECT f.id, f.person_id, p.name, f.x, f.y, f.w, f.h
         FROM faces f LEFT JOIN persons p ON p.id = f.person_id
         WHERE f.asset_id = ?1 AND f.manual != 2
         ORDER BY f.x",
    )?;
    let rows = st.query_map([asset], |r| {
        Ok(AssetFace {
            id: r.get(0)?,
            person: r.get(1)?,
            name: r.get(2)?,
            x: r.get(3)?,
            y: r.get(4)?,
            w: r.get(5)?,
            h: r.get(6)?,
        })
    })?;
    rows.collect()
}

/// Corregge un volto: `person` = None vuol dire "non è questa persona" (il volto esce
/// da ogni persona), altrimenti il volto va a quella persona. In entrambi i casi il
/// raggruppamento automatico non lo sposta più.
pub fn set_face_person(conn: &Connection, face: i64, person: Option<i64>) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE faces SET person_id = ?2, manual = ?3 WHERE id = ?1",
        params![face, person, if person.is_some() { 1 } else { 2 }],
    )?;
    tx.execute(
        "DELETE FROM persons WHERE keep = 0 AND name IS NULL
           AND id NOT IN (SELECT DISTINCT person_id FROM faces WHERE person_id IS NOT NULL)",
        [],
    )?;
    tx.commit()
}

/// Crea una persona con un nome (scelta a mano, quindi fissa) e ne restituisce l'id.
pub fn create_person(conn: &Connection, name: &str) -> rusqlite::Result<i64> {
    conn.execute("INSERT INTO persons(name, keep) VALUES(?1, 1)", [name.trim()])?;
    Ok(conn.last_insert_rowid())
}

#[derive(Serialize)]
pub struct Person {
    pub id: i64,
    pub name: Option<String>,
    /// foto in cui compare
    pub count: i64,
    /// volto da mostrare come copertina
    pub cover: Option<i64>,
}

/// Persone da mostrare: quelle con un nome o con almeno 3 foto. Prima quelle con un nome,
/// da chi ha più foto; poi quelle senza nome in ordine di comparsa, dalla data della loro
/// prima foto (le foto "Senza data", taken_src = 0, non contano: hanno la data del file).
pub fn list(conn: &Connection) -> rusqlite::Result<Vec<Person>> {
    let mut st = conn.prepare(
        "SELECT p.id, p.name, COUNT(DISTINCT f.asset_id) AS n,
            (SELECT f2.id FROM faces f2 JOIN assets a2 ON a2.id = f2.asset_id
             WHERE f2.person_id = p.id AND a2.hidden = 0 AND a2.dup = 0 AND a2.trashed_at IS NULL
             ORDER BY f2.score * f2.w DESC LIMIT 1)
         FROM persons p
         JOIN faces f ON f.person_id = p.id
         JOIN assets a ON a.id = f.asset_id
         WHERE a.hidden = 0 AND a.dup = 0 AND a.trashed_at IS NULL
         GROUP BY p.id
         HAVING n >= 3 OR p.name IS NOT NULL
         ORDER BY p.name IS NULL,
            CASE WHEN p.name IS NOT NULL THEN -COUNT(DISTINCT f.asset_id)
                 ELSE MIN(CASE WHEN a.taken_src <> 0 THEN a.taken END) END NULLS LAST,
            n DESC, p.id",
    )?;
    let rows = st.query_map([], |r| {
        Ok(Person { id: r.get(0)?, name: r.get(1)?, count: r.get(2)?, cover: r.get(3)? })
    })?;
    rows.collect()
}

pub fn assets_of(conn: &Connection, person: i64) -> rusqlite::Result<Vec<i64>> {
    let mut st = conn.prepare("SELECT DISTINCT asset_id FROM faces WHERE person_id=?1")?;
    let rows = st.query_map([person], |r| r.get(0))?;
    rows.collect()
}

/// Dà un nome a una persona e restituisce l'id della persona risultante: se un'altra
/// persona ha già lo stesso nome, è la stessa persona e le due vengono unite.
pub fn rename(conn: &Connection, person: i64, name: &str) -> rusqlite::Result<i64> {
    let name = name.trim();
    conn.execute(
        "UPDATE persons SET name=?2 WHERE id=?1",
        params![person, if name.is_empty() { None } else { Some(name) }],
    )?;
    if name.is_empty() {
        return Ok(person);
    }
    let same: Vec<i64> = conn
        .prepare("SELECT id FROM persons WHERE id != ?1 AND lower(trim(name)) = lower(?2)")?
        .query_map(params![person, name], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if same.is_empty() {
        return Ok(person);
    }
    let mut ids = same;
    ids.push(person);
    merge(conn, &ids)
}

/// Unisce più persone in una sola e ne restituisce l'id. Tiene il primo nome trovato
/// (prima quello della persona con più foto).
pub fn merge(conn: &Connection, ids: &[i64]) -> rusqlite::Result<i64> {
    let tx = conn.unchecked_transaction()?;
    let mut ranked: Vec<(i64, i64, bool)> = Vec::new();
    for &id in ids {
        let row: Option<(i64, bool)> = tx
            .query_row(
                "SELECT (SELECT COUNT(*) FROM faces WHERE person_id=?1), name IS NOT NULL FROM persons WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((n, named)) = row {
            ranked.push((id, n, named));
        }
    }
    // prima chi ha un nome, poi chi ha più volti
    ranked.sort_by(|a, b| b.2.cmp(&a.2).then(b.1.cmp(&a.1)));
    let Some(&(target, _, _)) = ranked.first() else {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    };
    for &(id, _, _) in &ranked[1..] {
        tx.execute("UPDATE faces SET person_id=?2 WHERE person_id=?1", params![id, target])?;
        tx.execute("DELETE FROM persons WHERE id=?1", [id])?;
    }
    // unita a mano: il raggruppamento automatico non la scioglie più
    tx.execute("UPDATE persons SET keep=1 WHERE id=?1", [target])?;
    tx.commit()?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn similarity_recovers_transform() {
        // ruota di 30°, scala 2, trasla (5, -3)
        let (a, b) = (2.0 * 30f32.to_radians().cos(), 2.0 * 30f32.to_radians().sin());
        let src = TEMPLATE;
        let mut dst = [[0f32; 2]; 5];
        for i in 0..5 {
            let (x, y) = (src[i][0], src[i][1]);
            dst[i] = [a * x - b * y + 5.0, b * x + a * y - 3.0];
        }
        let m = similarity(&src, &dst);
        assert!((m[0] - a).abs() < 1e-3 && (m[1] - b).abs() < 1e-3);
        assert!((m[2] - 5.0).abs() < 1e-2 && (m[3] + 3.0).abs() < 1e-2);
    }

    #[test]
    fn nms_keeps_best() {
        let d = |x: f32, s: f32| Det { x, y: 0.0, w: 10.0, h: 10.0, score: s, lm: [[0.0; 2]; 5] };
        let out = nms(vec![d(0.0, 0.9), d(1.0, 0.95), d(50.0, 0.91)], 0.3);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].score, 0.95);
    }

    fn mem_db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE persons(id INTEGER PRIMARY KEY, name TEXT, keep INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE faces(id INTEGER PRIMARY KEY AUTOINCREMENT, asset_id INTEGER, x REAL, y REAL,
                w REAL, h REAL, score REAL, emb BLOB, person_id INTEGER, manual INTEGER NOT NULL DEFAULT 0);",
        )
        .unwrap();
        c
    }

    fn emb(axis: usize, noise: f32) -> Vec<f32> {
        let mut v = vec![0f32; 128];
        v[axis] = 1.0;
        v[(axis + 7) % 128] = noise;
        normalize(&mut v);
        v
    }

    #[test]
    fn clusters_and_keeps_names() {
        let c = mem_db();
        let add = |v: Vec<f32>| {
            c.execute("INSERT INTO faces(asset_id,x,y,w,h,score,emb) VALUES(1,0,0,0.1,0.1,0.9,?1)", [emb_to_blob(&v)])
                .unwrap();
        };
        for k in 0..4 {
            add(emb(0, k as f32 * 0.1));
            add(emb(1, k as f32 * 0.1));
        }
        cluster(&c).unwrap();
        let persons: i64 = c.query_row("SELECT COUNT(*) FROM persons", [], |r| r.get(0)).unwrap();
        assert_eq!(persons, 2);
        // rifare i gruppi senza nome tiene gli stessi id
        let before: i64 = c.query_row("SELECT person_id FROM faces WHERE id=2", [], |r| r.get(0)).unwrap();
        cluster(&c).unwrap();
        let again: i64 = c.query_row("SELECT person_id FROM faces WHERE id=2", [], |r| r.get(0)).unwrap();
        assert_eq!(before, again);
        let p: i64 = c.query_row("SELECT person_id FROM faces WHERE id=1", [], |r| r.get(0)).unwrap();
        assert_eq!(rename(&c, p, "Anna").unwrap(), p);
        // volti nuovi della stessa persona finiscono nel gruppo con il nome
        add(emb(0, 0.05));
        cluster(&c).unwrap();
        let last: i64 = c.query_row("SELECT person_id FROM faces ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).unwrap();
        assert_eq!(last, p);
        let other: i64 = c.query_row("SELECT person_id FROM faces WHERE id=2", [], |r| r.get(0)).unwrap();
        let kept = merge(&c, &[other, p]).unwrap();
        assert_eq!(kept, p);
        let name: String = c.query_row("SELECT name FROM persons", [], |r| r.get(0)).unwrap();
        assert_eq!(name, "Anna");
    }

    #[test]
    fn unnamed_in_order_of_appearance() {
        let c = mem_db();
        c.execute_batch(
            "CREATE TABLE assets(id INTEGER PRIMARY KEY, taken INTEGER, taken_src INTEGER, hidden INTEGER, dup INTEGER, trashed_at INTEGER);
             INSERT INTO persons(id, name) VALUES (1, NULL), (2, 'Anna'), (3, NULL), (4, 'Marco'), (5, NULL), (6, NULL);",
        )
        .unwrap();
        // (persona, date delle foto, fonte della data)
        let photos: [(i64, &[i64], i64); 6] = [
            (1, &[500, 510, 520, 530], 1),
            (2, &[900, 910, 920], 1),
            (3, &[600, 100, 700], 1),  // prima foto: 100
            (4, &[800, 810, 820, 830], 1),
            (5, &[10, 20, 30], 0),     // solo foto senza data: in fondo
            (6, &[50, 60], 1),         // meno di 3 foto: non compare
        ];
        for (person, dates, src) in photos {
            for t in dates {
                c.execute("INSERT INTO assets(taken,taken_src,hidden,dup) VALUES(?1,?2,0,0)", [t, &src]).unwrap();
                c.execute(
                    "INSERT INTO faces(asset_id,x,y,w,h,score,person_id) VALUES(?1,0,0,0.1,0.1,0.9,?2)",
                    [c.last_insert_rowid(), person],
                )
                .unwrap();
            }
        }
        let ids: Vec<i64> = list(&c).unwrap().iter().map(|p| p.id).collect();
        assert_eq!(ids, [4, 2, 3, 1, 5]);
    }

    #[test]
    fn manual_fixes_stay() {
        let c = mem_db();
        for k in 0..4 {
            c.execute("INSERT INTO faces(asset_id,x,y,w,h,score,emb) VALUES(1,0,0,0.1,0.1,0.9,?1)", [emb_to_blob(&emb(0, k as f32 * 0.1))])
                .unwrap();
            c.execute("INSERT INTO faces(asset_id,x,y,w,h,score,emb) VALUES(1,0,0,0.1,0.1,0.9,?1)", [emb_to_blob(&emb(1, k as f32 * 0.1))])
                .unwrap();
        }
        cluster(&c).unwrap();
        let pid = |f: i64| c.query_row("SELECT person_id FROM faces WHERE id=?1", [f], |r| r.get::<_, Option<i64>>(0)).unwrap();
        let (a, b) = (pid(1).unwrap(), pid(2).unwrap());
        // "non è questa persona": il volto resta fuori anche dopo un nuovo raggruppamento
        set_face_person(&c, 3, None).unwrap();
        cluster(&c).unwrap();
        assert_eq!(pid(3), None);
        assert_eq!(faces_of(&c, 1).unwrap().len(), 7);
        // assegnato a mano a un'altra persona: ci resta
        set_face_person(&c, 5, Some(b)).unwrap();
        cluster(&c).unwrap();
        assert_eq!(pid(5), Some(b));
        // stesso nome = stessa persona
        rename(&c, a, "Marco").unwrap();
        let kept = rename(&c, b, "marco").unwrap();
        assert_eq!(pid(1), Some(kept));
        assert_eq!(pid(2), Some(kept));
    }
}

#[cfg(test)]
mod real {
    use super::*;

    /// Rifà i gruppi su una copia del database: FACE_DB=copia.sqlite cargo test --lib recluster -- --ignored --nocapture
    #[test]
    #[ignore]
    fn recluster() {
        let conn = Connection::open(std::env::var("FACE_DB").unwrap()).unwrap();
        let t = std::time::Instant::now();
        cluster(&conn).unwrap();
        eprintln!("cluster in {:?}", t.elapsed());
    }

    /// FACE_TEST="a.jpg|b.heic" cargo test --lib real -- --ignored --nocapture
    #[test]
    #[ignore]
    fn on_real_photos() {
        let paths = std::env::var("FACE_TEST").unwrap_or_default();
        let mut engine = Engine::new(&Path::new(env!("CARGO_MANIFEST_DIR")).join("models")).unwrap();
        thumbs::init_thread();
        let mut embs: Vec<(String, Vec<f32>)> = Vec::new();
        for p in paths.split('|').filter(|s| !s.is_empty()) {
            let t = std::time::Instant::now();
            let img = thumbs::shell_image(Path::new(p), RENDER, false).unwrap();
            let t_render = t.elapsed();
            let dets = engine.detect(&img).unwrap();
            let t_det = t.elapsed();
            for d in &dets {
                let ok = usable(d);
                println!("{p} {}x{} face {:.0},{:.0} {:.0}x{:.0} score {:.2} usable {ok}", img.w, img.h, d.x, d.y, d.w, d.h, d.score);
                if ok {
                    embs.push((p.rsplit('\\').next().unwrap().to_string(), engine.embed(&img, d).unwrap()));
                    if let Ok(dir) = std::env::var("FACE_DUMP") {
                        let a = align(&img, &d.lm);
                        let j = thumbs::encode_jpeg(&Rgb { w: 112, h: 112, px: a }, 90).unwrap();
                        std::fs::write(format!("{dir}/f{}.jpg", embs.len()), j).unwrap();
                    }
                }
            }
            println!("  render {:?} detect {:?} total {:?}", t_render, t_det - t_render, t.elapsed());
        }
        for i in 0..embs.len() {
            for j in i + 1..embs.len() {
                println!("sim {} ~ {} = {:.3}", embs[i].0, embs[j].0, dot(&embs[i].1, &embs[j].1));
            }
        }
    }
}
