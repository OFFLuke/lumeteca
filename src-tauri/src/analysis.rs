//! Analisi in sottofondo delle foto: impronta visiva (duplicati) e testo (OCR di Windows).

use crate::thumbs::{self, Rgb};
use crate::Library;
use image::imageops::{self, FilterType};
use image::RgbImage;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant};

/// Aumentare per rianalizzare tutto.
pub const ANALYSIS_V: i64 = 1;

/// Pochi: il computer deve restare libero per chi lo sta usando.
const THREADS: usize = 2;
/// Lato massimo dell'immagine data all'OCR: il testo piccolo si legge ancora.
const OCR_SIZE: i32 = 2048;
/// Caratteri di testo conservati per foto.
const OCR_MAX: usize = 4000;

#[derive(Clone, Serialize)]
pub struct AnalysisProgress {
    pub done: usize,
    pub total: usize,
}

struct Job {
    id: i64,
    path: PathBuf,
    video: bool,
    size: i64,
    mtime: i64,
}

#[derive(Default)]
struct Outcome {
    phash: Option<u128>,
    ocr: Option<String>,
}

/// Analizza le foto con `analysis_v < ANALYSIS_V`. Si ferma quando `keep_going` è falso.
pub fn run(
    lib: &Library,
    keep_going: &dyn Fn() -> bool,
    progress: &dyn Fn(AnalysisProgress),
) -> Result<(), String> {
    let conn = crate::db::open(&lib.db).map_err(|e| e.to_string())?;
    // prima le schermate (il testo serve soprattutto lì), poi dalle più recenti
    let jobs: Vec<Job> = {
        let mut st = conn
            .prepare(
                "SELECT id, path, kind, size, mtime FROM assets
                 WHERE analysis_v < ?1 AND dup=0 AND cloud=0 AND trashed_at IS NULL
                 ORDER BY screenshot DESC, taken DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = st
            .query_map([ANALYSIS_V], |r| {
                Ok(Job {
                    id: r.get(0)?,
                    path: PathBuf::from(r.get::<_, String>(1)?),
                    video: r.get::<_, i64>(2)? == 1,
                    size: r.get(3)?,
                    mtime: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<_, _>>().map_err(|e| e.to_string())?
    };
    let total = jobs.len();
    if total == 0 || !keep_going() {
        return Ok(());
    }
    progress(AnalysisProgress { done: 0, total });

    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    std::thread::scope(|s| {
        // anche se si esce per un errore i thread devono fermarsi
        let _stop = StopOnDrop(&stop);
        let (tx, rx) = channel::<(usize, Option<Outcome>)>();
        for _ in 0..THREADS {
            let (tx, jobs, next, stop) = (tx.clone(), &jobs, &next, &stop);
            s.spawn(move || {
                low_priority();
                thumbs::init_thread();
                let ocr = ocr::Engine::new();
                while !stop.load(Ordering::Relaxed) {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(i) else { break };
                    // un'immagine rovinata che fa fallire un decoder vale come illeggibile
                    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| analyze(lib, job, &ocr)))
                        .unwrap_or_else(|_| Some(Outcome::default()));
                    if tx.send((i, out)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);

        let mut ready: Vec<(usize, Outcome)> = Vec::new();
        let (mut done, mut saved, mut shown) = (0, Instant::now(), Instant::now());
        loop {
            let finished = match rx.recv_timeout(Duration::from_millis(100)) {
                Ok((i, out)) => {
                    done += 1;
                    ready.extend(out.map(|o| (i, o)));
                    false
                }
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => true,
            };
            let halt = !keep_going();
            if finished || halt || ready.len() >= 32 || saved.elapsed() > Duration::from_secs(2) {
                save(&conn, &jobs, &ready).map_err(|e| e.to_string())?;
                ready.clear();
                saved = Instant::now();
            }
            if halt {
                return Ok(());
            }
            if finished {
                progress(AnalysisProgress { done: total, total });
                return Ok(());
            }
            if shown.elapsed() >= Duration::from_millis(300) {
                progress(AnalysisProgress { done, total });
                shown = Instant::now();
            }
        }
    })
}

struct StopOnDrop<'a>(&'a AtomicBool);

impl Drop for StopOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn save(conn: &Connection, jobs: &[Job], ready: &[(usize, Outcome)]) -> rusqlite::Result<()> {
    if ready.is_empty() {
        return Ok(());
    }
    let tx = conn.unchecked_transaction()?;
    {
        // se nel frattempo il file è cambiato il risultato è vecchio: verrà rianalizzato
        let mut st = tx.prepare_cached(
            "UPDATE assets SET analysis_v=?2, phash=?3, ocr=?4 WHERE id=?1 AND size=?5 AND mtime=?6",
        )?;
        for (i, o) in ready {
            let j = &jobs[*i];
            st.execute(params![j.id, ANALYSIS_V, o.phash.map(|h| h.to_be_bytes()), o.ocr, j.size, j.mtime])?;
        }
    }
    tx.commit()
}

/// `None` = il file ora non c'è (disco scollegato, file spostato): si riprova un'altra volta.
/// Un file che c'è ma non si legge dà invece un risultato vuoto, e non viene ritentato.
fn analyze(lib: &Library, job: &Job, ocr: &ocr::Engine) -> Option<Outcome> {
    if !job.path.exists() {
        return None;
    }
    let small = small_image(&lib.data, job.id, &job.path, job.video);
    let mut text = None;
    let mut read = small.is_some();
    if !job.video {
        // non con la shell: a questa misura scriverebbe gigabyte nella cache di Windows
        let big = crate::wic::decode(&job.path, OCR_SIZE);
        read |= big.is_ok();
        text = big.ok().and_then(|img| ocr.read(&img)).map(|t| clean_text(&t));
    }
    if !read && !job.path.exists() {
        return None; // scollegato durante la lettura
    }
    Some(Outcome { phash: small.as_ref().and_then(fingerprint), ocr: text })
}

#[cfg(windows)]
fn low_priority() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
    }
}

#[cfg(not(windows))]
fn low_priority() {}

// ---------------------------------------------------------------------- testo

#[cfg(windows)]
mod ocr {
    use crate::thumbs::Rgb;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;

    /// `None` se Windows non ha nessuna lingua per il riconoscimento del testo.
    pub struct Engine(Option<OcrEngine>);

    impl Engine {
        pub fn new() -> Self {
            Engine(OcrEngine::TryCreateFromUserProfileLanguages().ok())
        }

        /// Testo grezzo, una riga per ogni riga riconosciuta.
        pub fn read(&self, img: &Rgb) -> Option<String> {
            let engine = self.0.as_ref()?;
            if img.w.max(img.h) > OcrEngine::MaxImageDimension().ok()? {
                return None;
            }
            let gray: Vec<u8> = img
                .px
                .chunks_exact(3)
                .map(|p| ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8)
                .collect();
            let recognize = || -> windows::core::Result<String> {
                let w = DataWriter::new()?;
                w.WriteBytes(&gray)?;
                let bmp = SoftwareBitmap::CreateCopyFromBuffer(
                    &w.DetachBuffer()?,
                    BitmapPixelFormat::Gray8,
                    img.w as i32,
                    img.h as i32,
                )?;
                let res = engine.RecognizeAsync(&bmp)?.join()?;
                let _ = bmp.Close();
                let mut out = String::new();
                for line in res.Lines()? {
                    out.push_str(&line.Text()?.to_string_lossy());
                    out.push('\n');
                }
                Ok(out)
            };
            recognize().ok()
        }
    }
}

#[cfg(not(windows))]
mod ocr {
    pub struct Engine;
    impl Engine {
        pub fn new() -> Self {
            Engine
        }
        pub fn read(&self, _img: &crate::thumbs::Rgb) -> Option<String> {
            None
        }
    }
}

/// Una parola vera o un numero, non i segni che l'OCR vede in foglie, tessuti e ringhiere.
fn is_word(w: &str) -> bool {
    let w = w.trim_matches(|c: char| !c.is_alphanumeric());
    let n = w.chars().count();
    let letters = w.chars().filter(|c| c.is_alphabetic()).count();
    let digits = w.chars().filter(|c| c.is_numeric()).count();
    if n < 3 || (letters + digits) * 4 < n * 3 {
        return false;
    }
    let lower = w.to_lowercase();
    let distinct = lower.chars().collect::<std::collections::HashSet<_>>().len();
    if digits > letters {
        return distinct >= 2;
    }
    // "iiilii", "TT1tT", "OOO": righe e cerchi scambiati per lettere
    let strokes = lower.chars().filter(|c| "ilt1".contains(*c)).count();
    distinct >= 3 && strokes * 100 < n * 85 && lower.chars().any(|c| "aeiouyàèéìíòóùúäöü".contains(c) || !c.is_ascii())
}

/// Tiene solo le righe con almeno una parola. Poche lettere sparse → stringa vuota.
fn clean_text(raw: &str) -> String {
    let mut out = String::new();
    let mut words: Vec<&str> = Vec::new();
    for line in raw.lines().map(str::trim) {
        let before = words.len();
        words.extend(line.split_whitespace().filter(|w| is_word(w)));
        if words.len() == before {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
    }
    // una parola sola conta se è abbastanza lunga da non essere un caso (un'insegna)
    if words.len() < 2 && words.iter().all(|w| w.chars().count() < 5) {
        return String::new();
    }
    if let Some((cut, _)) = out.char_indices().nth(OCR_MAX) {
        out.truncate(cut);
    }
    out
}

// ---------------------------------------------------------------------- impronta

/// Miniatura della foto originale: dalla cache, altrimenti generata al volo.
fn small_image(data: &Path, id: i64, path: &Path, video: bool) -> Option<RgbImage> {
    let dir = data.join("thumbs").join(format!("{:03}", id / 1000));
    for tag in ["256", "512"] {
        let img = std::fs::read(dir.join(format!("{id}-{tag}.jpg")))
            .ok()
            .and_then(|b| image::load_from_memory_with_format(&b, image::ImageFormat::Jpeg).ok());
        if let Some(img) = img {
            return Some(img.into_rgb8());
        }
    }
    let Rgb { w, h, px } = if video {
        thumbs::shell_image(path, 256, false).or_else(|_| thumbs::mf_frame(path, 256))
    } else {
        thumbs::photo_image(path, 256, false).or_else(|_| thumbs::embedded_jpeg(path, 256))
    }
    .ok()?;
    RgbImage::from_raw(w, h, px)
}

/// Impronta di 128 bit: se ogni zona è più chiara di quella accanto (64 bit) e di quella
/// sotto (64 bit). `None` se l'immagine è quasi uniforme: non avrebbe niente da confrontare.
fn fingerprint(img: &RgbImage) -> Option<u128> {
    let gray = imageops::grayscale(img);
    let n = gray.len().max(1) as f64;
    let mean = gray.iter().map(|&v| v as f64).sum::<f64>() / n;
    let var = gray.iter().map(|&v| (v as f64 - mean).powi(2)).sum::<f64>() / n;
    if var.sqrt() < 8.0 {
        return None;
    }
    let mut hash = 0u128;
    let mut push = |a: u8, b: u8| hash = hash << 1 | (a > b.saturating_add(1)) as u128;
    let across = imageops::resize(&gray, 9, 8, FilterType::Triangle);
    let down = imageops::resize(&gray, 8, 9, FilterType::Triangle);
    for y in 0..8 {
        for x in 0..8 {
            push(across.get_pixel(x, y)[0], across.get_pixel(x + 1, y)[0]);
            push(down.get_pixel(x, y)[0], down.get_pixel(x, y + 1)[0]);
        }
    }
    Some(hash)
}

// ---------------------------------------------------------------------- duplicati

/// Bit diversi (su 128) oltre i quali due immagini non vengono nemmeno confrontate.
const MAX_BITS: u32 = 8;
/// Lato della versione ridotta usata per il confronto punto per punto.
const SIDE: u32 = 64;

struct Item {
    id: i64,
    path: PathBuf,
    video: bool,
    duration: f64,
    taken: i64,
    screenshot: bool,
    pixels: i64,
    hash: u128,
}

/// Immagine ridotta per il confronto, con le proporzioni di partenza.
struct Look {
    aspect: f32,
    px: Vec<u8>,
}

/// Quanto differiscono due immagini (0..255): in media e nel riquadro 8×8 più diverso.
fn difference(a: &Look, b: &Look) -> (f32, f32) {
    let blocks = (SIDE / 8) as usize;
    let mut sums = vec![0u32; blocks * blocks];
    for (i, (p, q)) in a.px.chunks_exact(3).zip(b.px.chunks_exact(3)).enumerate() {
        let (x, y) = (i % SIDE as usize, i / SIDE as usize);
        sums[y / 8 * blocks + x / 8] += (0..3).map(|c| p[c].abs_diff(q[c]) as u32).sum::<u32>();
    }
    let per_block = 64.0 * 3.0;
    let total: u32 = sums.iter().sum();
    let worst = sums.iter().max().copied().unwrap_or(0);
    (total as f32 / per_block / sums.len() as f32, worst as f32 / per_block)
}

/// Differenza media se le due immagini sono la stessa, `None` se non lo sono.
///
/// Le soglie vengono da una libreria vera: due scatti di una sequenza possono differire
/// meno di una foto e della sua copia ricompressa da un'app di messaggi. A distinguerli
/// sono i dati: stessa dimensione e quasi stessa ora = scatti diversi, a meno che i punti
/// non coincidano.
fn same_picture(a: &Item, b: &Item, la: &Look, lb: &Look) -> Option<f32> {
    if (la.aspect / lb.aspect).ln().abs() > 0.02 {
        return None;
    }
    let same_size = a.pixels == b.pixels;
    // anche due schermate della stessa pagina cambiano solo in pochi punti
    let series = !a.video && (a.taken.abs_diff(b.taken) <= 3600 || (a.screenshot && b.screenshot));
    let (max_mean, max_worst) = match (same_size, series) {
        (true, true) => (0.25, 0.5),
        (true, false) => (3.0, 7.0),
        (false, _) => (4.5, 9.0),
    };
    let (mean, worst) = difference(la, lb);
    (mean < max_mean && worst < max_worst).then_some(mean)
}

/// Gruppi di duplicati (almeno 2 id per gruppo, per primo quello da tenere).
pub fn duplicate_groups(conn: &Connection) -> Result<Vec<Vec<i64>>, String> {
    let data = conn.path().and_then(|p| Path::new(p).parent()).map(Path::to_path_buf).unwrap_or_default();
    groups(conn, &data)
}

fn groups(conn: &Connection, data: &Path) -> Result<Vec<Vec<i64>>, String> {
    let items = load_items(conn).map_err(|e| e.to_string())?;
    let pairs = close_pairs(&items);
    let looks = load_looks(data, &items, &pairs);

    // per ogni elemento, quelli da preferirgli che mostrano la stessa immagine
    let mut better: HashMap<usize, Vec<(usize, f32)>> = HashMap::new();
    for (i, j) in pairs {
        if let (Some(a), Some(b)) = (looks.get(&i), looks.get(&j)) {
            if let Some(diff) = same_picture(&items[i], &items[j], a, b) {
                better.entry(j).or_default().push((i, diff));
            }
        }
    }
    // Ogni copia va con l'originale più somigliante e deve somigliare proprio a lui, non a
    // un'altra copia: una catena di scatti poco diversi non diventa un gruppo unico.
    let mut copies: Vec<Vec<i64>> = vec![Vec::new(); items.len()];
    let mut is_copy = vec![false; items.len()];
    for j in 0..items.len() {
        let best = better
            .get(&j)
            .into_iter()
            .flatten()
            .filter(|(i, _)| !is_copy[*i])
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some(&(i, _)) = best {
            is_copy[j] = true;
            copies[i].push(items[j].id);
        }
    }
    Ok(copies
        .into_iter()
        .zip(&items)
        .filter(|(c, _)| !c.is_empty())
        .map(|(c, keep)| std::iter::once(keep.id).chain(c).collect())
        .collect())
}

/// Elementi con impronta, in ordine di preferenza: il primo di un gruppo è quello da tenere.
fn load_items(conn: &Connection) -> rusqlite::Result<Vec<Item>> {
    conn.prepare(
        "SELECT id, path, kind, duration, taken, screenshot, width*height, phash FROM assets
         WHERE phash IS NOT NULL AND dup=0 AND hidden=0 AND trashed_at IS NULL
         ORDER BY width*height DESC, taken_src IN (1,2,3,6) DESC, size DESC, id",
    )?
    .query_map([], |r| {
        Ok(Item {
            id: r.get(0)?,
            path: PathBuf::from(r.get::<_, String>(1)?),
            video: r.get::<_, i64>(2)? == 1,
            duration: r.get(3)?,
            taken: r.get(4)?,
            screenshot: r.get(5)?,
            pixels: r.get(6)?,
            hash: u128::from_be_bytes(r.get(7)?),
        })
    })?
    .collect()
}

/// Coppie (i < j) dello stesso tipo con impronte vicine.
fn close_pairs(items: &[Item]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (i, a) in items.iter().enumerate() {
        for (j, b) in items.iter().enumerate().skip(i + 1) {
            if (a.hash ^ b.hash).count_ones() <= MAX_BITS
                && a.video == b.video
                && (!a.video || (a.duration - b.duration).abs() < 0.3)
            {
                out.push((i, j));
            }
        }
    }
    out
}

/// Legge le miniature degli elementi che compaiono in almeno una coppia.
fn load_looks(data: &Path, items: &[Item], pairs: &[(usize, usize)]) -> HashMap<usize, Look> {
    let mut wanted: Vec<usize> = pairs.iter().flat_map(|&(i, j)| [i, j]).collect();
    wanted.sort_unstable();
    wanted.dedup();
    let chunk = wanted.len().div_ceil(4).max(1);
    std::thread::scope(|s| {
        let threads: Vec<_> = wanted
            .chunks(chunk)
            .map(|part| {
                s.spawn(move || {
                    thumbs::init_thread();
                    part.iter()
                        .filter_map(|&i| {
                            let img = small_image(data, items[i].id, &items[i].path, items[i].video)?;
                            let aspect = img.width() as f32 / img.height().max(1) as f32;
                            let px = imageops::resize(&img, SIDE, SIDE, FilterType::Triangle).into_raw();
                            Some((i, Look { aspect, px }))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        threads.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Libreria temporanea vuota (cartella, indice, miniature).
    fn library(name: &str) -> (Library, Connection) {
        let root = std::env::temp_dir().join(format!("foto-analisi-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let lib = Library::open(root.clone(), &root).unwrap();
        let conn = crate::db::open(&lib.db).unwrap();
        (lib, conn)
    }

    /// Scena sintetica: sfumatura con dischi in posizioni ricavate da `seed`.
    /// `shift` sposta solo il primo disco, come un soggetto che si muove tra due scatti.
    fn scene(w: u32, h: u32, seed: u32, shift: f32) -> RgbImage {
        let r = |k: u32| ((seed * 7919 + k * 104_729) % 1009) as f32 / 1009.0;
        RgbImage::from_fn(w, h, |x, y| {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let mut c = [80.0 + 120.0 * u * r(1), 60.0 + 100.0 * v, 90.0 + 80.0 * (1.0 - v) * r(2)];
            for k in 0..6 {
                let cx = r(10 + k) + if k == 0 { shift } else { 0.0 };
                if (u - cx).powi(2) + (v - r(20 + k)).powi(2) < 0.02 {
                    c = [255.0 * r(30 + k), 255.0 * r(40 + k), 255.0 * r(50 + k)];
                }
            }
            image::Rgb(c.map(|v| v as u8))
        })
    }

    fn jpeg(img: &RgbImage, quality: u8) -> Vec<u8> {
        thumbs::encode_jpeg(&Rgb { w: img.width(), h: img.height(), px: img.as_raw().clone() }, quality).unwrap()
    }

    /// Aggiunge una foto con la miniatura già in cache e l'impronta calcolata.
    fn add(lib: &Library, c: &Connection, id: i64, img: &RgbImage, (w, h): (i64, i64), taken: i64, src: u8) {
        let t = lib.thumb_path(id, "256");
        std::fs::create_dir_all(t.parent().unwrap()).unwrap();
        std::fs::write(&t, jpeg(img, 82)).unwrap();
        let hash = small_image(&lib.data, id, Path::new(""), false).as_ref().and_then(fingerprint);
        c.execute(
            "INSERT INTO assets(id,path,name,ext,size,mtime,kind,taken,taken_src,width,height,phash)
             VALUES(?1,?2,?2,'jpg',?3,0,0,?4,?5,?6,?7,?8)",
            params![id, format!("{id}.jpg"), 1000 + id, taken, src, w, h, hash.map(|h| h.to_be_bytes())],
        )
        .unwrap();
    }

    #[test]
    fn groups_copies_not_bursts() {
        let (lib, c) = library("gruppi");
        let photo = scene(256, 192, 1, 0.0);
        let day = 86_400;
        add(&lib, &c, 1, &scene(200, 150, 1, 0.0), (1600, 1200), 9 * day, 4); // copia ridotta
        add(&lib, &c, 2, &photo, (4032, 3024), 0, 1); // originale
        add(&lib, &c, 3, &photo, (4032, 3024), 5 * day, 0); // copia senza data affidabile
        add(&lib, &c, 4, &scene(256, 192, 1, 0.01), (4032, 3024), 1, 1); // scatto successivo
        add(&lib, &c, 5, &scene(256, 192, 2, 0.0), (4032, 3024), 0, 1); // altra foto
        add(&lib, &c, 6, &scene(256, 192, 3, 0.0), (4032, 3024), 0, 1);
        add(&lib, &c, 7, &scene(256, 192, 3, 0.0), (4032, 3024), 0, 1); // uguale, file più grande
        add(&lib, &c, 8, &RgbImage::new(256, 192), (4032, 3024), 0, 1); // nere
        add(&lib, &c, 9, &RgbImage::new(256, 192), (4032, 3024), 0, 1);
        let mut g = duplicate_groups(&c).unwrap();
        g.sort();
        assert_eq!(g, [vec![2, 3, 1], vec![7, 6]]);

        c.execute_batch("UPDATE assets SET hidden=1 WHERE id=6; UPDATE assets SET trashed_at=1 WHERE id IN (1,3);").unwrap();
        assert!(duplicate_groups(&c).unwrap().is_empty());
        c.execute_batch("UPDATE assets SET hidden=0, kind=1 WHERE id=6;").unwrap(); // foto e video
        assert!(duplicate_groups(&c).unwrap().is_empty());
        c.execute_batch("UPDATE assets SET kind=1, duration=10 WHERE id=7;").unwrap(); // durate diverse
        assert!(duplicate_groups(&c).unwrap().is_empty());
        c.execute_batch("UPDATE assets SET duration=10.1 WHERE id=6;").unwrap();
        assert_eq!(duplicate_groups(&c).unwrap(), [[7, 6]]);
        drop(c);
        let _ = std::fs::remove_dir_all(&lib.root);
    }

    #[test]
    fn fingerprint_survives_resizing() {
        let a = fingerprint(&scene(256, 192, 1, 0.0)).unwrap();
        let b = fingerprint(&scene(512, 384, 1, 0.0)).unwrap();
        let other = fingerprint(&scene(256, 192, 2, 0.0)).unwrap();
        assert!((a ^ b).count_ones() <= 2);
        assert!((a ^ other).count_ones() > MAX_BITS);
        assert!(fingerprint(&RgbImage::from_pixel(64, 64, image::Rgb([200, 200, 200]))).is_none());
    }

    #[test]
    fn text_cleanup() {
        assert_eq!(clean_text("l i\n'. ~\nII1\nlll iii\niiitiii TTTT1tTit\n00000"), "");
        assert_eq!(clean_text("Bar\n. ;"), ""); // una parola corta da sola
        assert_eq!(clean_text("Gli utili titoli"), "Gli utili titoli");
        assert_eq!(clean_text("FARMACIA"), "FARMACIA");
        assert_eq!(clean_text("Ciao, a domani\n| .\nTotale 12,50"), "Ciao, a domani\nTotale 12,50");
        assert_eq!(clean_text(&"parola ".repeat(2000)).chars().count(), OCR_MAX);
    }

    #[test]
    fn run_resumes_and_skips_unreadable() {
        let (lib, c) = library("run");
        for id in 1..=40 {
            let p = lib.root.join(format!("{id}.jpg"));
            if id != 2 {
                // la 1 non è un'immagine, la 2 non c'è
                let data = if id == 1 { b"non e' una foto".to_vec() } else { jpeg(&scene(120, 90, id, 0.0), 90) };
                std::fs::write(&p, data).unwrap();
            }
            c.execute(
                "INSERT INTO assets(id,path,name,ext,size,mtime,kind,taken) VALUES(?1,?2,?2,'jpg',1,0,0,?1)",
                params![id, p.to_string_lossy()],
            )
            .unwrap();
        }
        let left = || -> i64 { c.query_row("SELECT COUNT(*) FROM assets WHERE analysis_v=0", [], |r| r.get(0)).unwrap() };
        run(&lib, &|| false, &|_| {}).unwrap();
        assert_eq!(left(), 40);
        // interrotta a metà: quello che è pronto resta salvato, il resto si riprende
        // (su un PC lento i primi controlli scadono prima che ci sia una foto pronta: si concede di più)
        for limit in 5..38 {
            let calls = AtomicUsize::new(0);
            run(&lib, &|| calls.fetch_add(1, Ordering::Relaxed) < limit, &|_| {}).unwrap();
            if left() < 40 {
                break;
            }
        }
        assert!((2..40).contains(&left()), "{}", left());
        let last = std::sync::Mutex::new((0, 0));
        run(&lib, &|| true, &|p| *last.lock().unwrap() = (p.done, p.total)).unwrap();
        let (done, total) = *last.lock().unwrap();
        assert!(done == total && total > 0);
        // resta da fare solo il file che non c'è; quello illeggibile non si ritenta
        assert_eq!(left(), 1);
        let blank: Vec<i64> =
            c.prepare("SELECT id FROM assets WHERE phash IS NULL").unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect();
        assert_eq!(blank, [1, 2]);
        drop(c);
        let _ = std::fs::remove_dir_all(&lib.root);
    }

    /// Prova sui dati veri senza scrivere nella libreria: ANALYSIS_DB è una copia
    /// dell'indice, ANALYSIS_DATA la cartella `.lumeteca` da cui leggere le miniature.
    /// ANALYSIS_STEP=20 analizza un elemento ogni 20.
    /// cargo test --lib on_real_library -- --ignored --nocapture
    #[test]
    #[ignore]
    fn on_real_library() {
        let db = PathBuf::from(std::env::var("ANALYSIS_DB").unwrap());
        let data = PathBuf::from(std::env::var("ANALYSIS_DATA").unwrap());
        crate::db::init(&db).unwrap();
        let conn = crate::db::open(&db).unwrap();
        let lib = Library { root: PathBuf::new(), data, db: db.clone() };
        if let Ok(step) = std::env::var("ANALYSIS_STEP") {
            conn.execute(&format!("UPDATE assets SET analysis_v=(id % {step} <> 0), ocr=NULL"), []).unwrap();
            let t = Instant::now();
            let n = std::cell::Cell::new(0);
            run(&lib, &|| true, &|p| n.set(p.total)).unwrap();
            println!("{} elementi in {:?}", n.get(), t.elapsed());
        }
        let t = Instant::now();
        let g = groups(&conn, &lib.data).unwrap();
        println!("{} gruppi, {} elementi in {:?}", g.len(), g.iter().map(Vec::len).sum::<usize>(), t.elapsed());
        let text: Vec<String> = g.iter().map(|g| format!("{g:?}")).collect();
        std::fs::write(db.with_extension("gruppi.txt"), text.join("\n")).unwrap();
    }
}
