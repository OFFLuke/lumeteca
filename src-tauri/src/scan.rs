//! Scansione incrementale della cartella libreria.

use crate::meta::{self, Meta};
use crate::Library;
use rusqlite::params;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, UNIX_EPOCH};
use walkdir::WalkDir;

pub const PHOTO_EXT: &[&str] = &[
    "jpg", "jpeg", "heic", "heif", "png", "gif", "webp", "avif", "tif", "tiff", "dng", "bmp",
];
pub const VIDEO_EXT: &[&str] = &["mov", "mp4", "m4v", "3gp"];
/// Formati RAW delle fotocamere: indicizzati come foto, decodificati dalla shell di Windows
/// (serve l'estensione "Raw Image Extension" dallo Store per le miniature).
pub const RAW_EXT: &[&str] = &[
    "dng", "cr2", "cr3", "crw", "nef", "nrw", "arw", "srf", "sr2", "orf", "rw2", "raf", "pef",
    "srw", "x3f", "3fr", "fff", "dcr", "kdc", "mos", "mrw", "mef", "erf", "rwl", "iiq",
];

#[derive(Clone, Serialize)]
pub struct Progress {
    pub phase: &'static str,
    pub done: usize,
    pub total: usize,
}

struct Found {
    path: PathBuf,
    name: String,
    ext: String,
    kind: u8,
    size: u64,
    mtime: i64,
    cloud: bool,
}

#[cfg(windows)]
fn is_cloud_placeholder(md: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x40000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x400000;
    md.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}
#[cfg(not(windows))]
fn is_cloud_placeholder(_md: &std::fs::Metadata) -> bool {
    false
}

fn skip_dir(name: &str) -> bool {
    name.starts_with('.')
        || name.eq_ignore_ascii_case("$RECYCLE.BIN")
        || name.eq_ignore_ascii_case("System Volume Information")
}

/// Elenca i file multimediali. Il secondo valore è `true` se qualche cartella o file non
/// era leggibile: in quel caso la scansione non deve cancellare niente dall'indice.
fn walk(root: &Path) -> (Vec<Found>, bool) {
    let mut out = Vec::new();
    let mut incomplete = false;
    let it = WalkDir::new(root).follow_links(false).into_iter().filter_entry(|e| {
        e.depth() == 0 || !(e.file_type().is_dir() && skip_dir(&e.file_name().to_string_lossy()))
    });
    for e in it {
        let Ok(e) = e else {
            incomplete = true;
            continue;
        };
        if !e.file_type().is_file() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with("._") {
            continue; // file di risorse macOS
        }
        let ext = Path::new(&name)
            .extension()
            .map(|x| x.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let kind = if PHOTO_EXT.contains(&ext.as_str()) || RAW_EXT.contains(&ext.as_str()) {
            0
        } else if VIDEO_EXT.contains(&ext.as_str()) {
            1
        } else {
            continue;
        };
        let Ok(md) = e.metadata() else {
            incomplete = true;
            continue;
        };
        let mtime = md
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        out.push(Found {
            path: e.into_path(),
            name,
            ext,
            kind,
            size: md.len(),
            mtime,
            cloud: is_cloud_placeholder(&md),
        });
    }
    (out, incomplete)
}

fn extract(f: &Found) -> Meta {
    // Un segnaposto iCloud verrebbe scaricato se lo leggessimo: usiamo solo la data del file.
    let mut m = if f.cloud {
        Meta {
            orientation: 1,
            ..Default::default()
        }
    } else if f.kind == 1 {
        meta::video_meta(&f.path)
    } else {
        meta::image_meta(&f.path)
    };
    // Ordine di fiducia: EXIF/QuickTime/XMP (già letti sopra) → data nel nome del file
    // → EXIF DateTime (data di modifica) → data di modifica del file.
    if m.taken.is_none() {
        if let Some(t) = meta::name_date(&f.name) {
            m.taken = Some(t);
            m.taken_src = meta::SRC_NAME;
        } else if let Some(t) = m.exif_modified {
            m.taken = Some(t);
            m.taken_src = meta::SRC_EXIF_MODIFIED;
        } else {
            m.taken = meta::unix_to_wall(f.mtime);
            m.taken_src = meta::SRC_FILE;
        }
    }
    // Un PNG senza fotocamera è uno screenshot solo se ha la risoluzione di uno schermo
    // iPhone/iPad: molti PNG sono immagini scaricate o generate.
    if f.kind == 0 && f.ext == "png" && m.make.is_none() && is_screen_size(m.width, m.height) {
        m.screenshot = true;
    }

    // RAW: estensioni note
    if f.kind == 0 && RAW_EXT.contains(&f.ext.as_str()) {
        m.raw = true;
    }

    // Screen recording: nome file tipico iOS/macOS
    let name_lower = f.name.to_lowercase();
    if f.kind == 1 {
        if name_lower.contains("screen recording")
            || name_lower.contains("registrazione schermo")
            || name_lower.contains("screenrecording")
            || name_lower.starts_with("rpreplay")
            || name_lower.starts_with("screen_")
            || name_lower.starts_with("rec_") {
            m.screen_recording = true;
        }
    }

    // Screenshot da nome file (copre più casi)
    if f.kind == 0 && (name_lower.starts_with("screenshot")
        || name_lower.starts_with("schermata")
        || name_lower.starts_with("screen shot")
        || name_lower.contains("screenshot")) {
        m.screenshot = true;
    }

    m
}

/// Risoluzioni (lato corto × lato lungo) degli schermi iPhone e iPad. 768×1024 manca di
/// proposito: è anche una misura comune delle immagini scaricate o generate.
const SCREEN_SIZES: &[(u32, u32)] = &[
    // iPhone
    (320, 480), (640, 960), (640, 1136), (750, 1334), (1080, 1920), (1242, 2208),
    (1125, 2436), (828, 1792), (1242, 2688), (1080, 2340), (1170, 2532), (1284, 2778),
    (1179, 2556), (1290, 2796), (1206, 2622), (1320, 2868),
    // iPad
    (1536, 2048), (1620, 2160), (1668, 2224), (1668, 2388), (1640, 2360), (1488, 2266),
    (2048, 2732), (2064, 2752),
];

fn is_screen_size(w: u32, h: u32) -> bool {
    let (a, b) = if w <= h { (w, h) } else { (h, w) };
    SCREEN_SIZES.contains(&(a, b))
}

/// Esegue una scansione completa ma incrementale: rilegge i metadati solo dei
/// file nuovi o modificati. `emit` riceve gli aggiornamenti di avanzamento.
pub fn scan(lib: &Library, emit: &dyn Fn(Progress)) -> Result<ScanResult, String> {
    emit(Progress { phase: "files", done: 0, total: 0 });
    let (found, incomplete) = walk(&lib.root);

    let mut conn = crate::db::open(&lib.db).map_err(|e| e.to_string())?;
    let mut existing: HashMap<String, (i64, u64, i64, bool)> = HashMap::new();
    {
        let mut st = conn
            .prepare("SELECT id, path, size, mtime, cloud FROM assets")
            .map_err(|e| e.to_string())?;
        let rows = st
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(1)?,
                    (r.get::<_, i64>(0)?, r.get::<_, i64>(2)? as u64, r.get::<_, i64>(3)?, r.get::<_, i64>(4)? != 0),
                ))
            })
            .map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            existing.insert(r.0, r.1);
        }
    }

    let mut todo: Vec<&Found> = Vec::new();
    let mut seen: HashMap<String, ()> = HashMap::with_capacity(found.len());
    for f in &found {
        let key = f.path.to_string_lossy().to_string();
        match existing.get(&key) {
            Some(&(_, size, mtime, cloud)) if size == f.size && mtime == f.mtime && cloud == f.cloud => {}
            _ => todo.push(f),
        }
        seen.insert(key, ());
    }
    // Se una cartella non era leggibile (disco scollegato, permessi, rete) i suoi file
    // sembrerebbero cancellati: meglio tenerli nell'indice fino alla prossima scansione.
    let removed: Vec<i64> = if incomplete {
        Vec::new()
    } else {
        existing
            .iter()
            .filter(|(p, _)| !seen.contains_key(*p))
            .map(|(_, v)| v.0)
            .collect()
    };
    // Un file spostato o in una cartella rinominata sembra sparito da una parte e nuovo
    // dall'altra. Se nome e dimensione coincidono si tiene la stessa riga dell'indice: così
    // restano preferiti, album, titoli, volti e modifiche, che esistono solo lì.
    let mut removed = removed;
    let mut moved: Vec<(i64, String)> = Vec::new();
    if !removed.is_empty() {
        let mut gone: HashMap<(String, u64), Vec<i64>> = HashMap::new();
        for (path, v) in existing.iter().filter(|(_, v)| removed.contains(&v.0)) {
            let name = Path::new(path).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            gone.entry((name, v.1)).or_default().push(v.0);
        }
        for f in &todo {
            let path = f.path.to_string_lossy().to_string();
            if existing.contains_key(&path) {
                continue;
            }
            if let Some(id) = gone.get_mut(&(f.name.to_lowercase(), f.size)).and_then(|v| v.pop()) {
                moved.push((id, path));
            }
        }
        let kept: std::collections::HashSet<i64> = moved.iter().map(|m| m.0).collect();
        removed.retain(|id| !kept.contains(id));
    }
    let mut changed_ids: Vec<i64> = todo
        .iter()
        // mtime = -1: metadati da rileggere dopo un aggiornamento dell'indice, file invariato
        .filter_map(|f| existing.get(&*f.path.to_string_lossy()).filter(|v| v.2 != -1).map(|v| v.0))
        .collect();

    // Metadati in parallelo
    let total = todo.len();
    let done = AtomicUsize::new(0);
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Meta)>> = Mutex::new(Vec::with_capacity(total));
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(8);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= total {
                    break;
                }
                let m = extract(todo[i]);
                results.lock().unwrap().push((i, m));
                done.fetch_add(1, Ordering::Relaxed);
            });
        }
        loop {
            let d = done.load(Ordering::Relaxed);
            emit(Progress { phase: "meta", done: d, total });
            if d >= total {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    });

    let results = results.into_inner().unwrap();
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    {
        let mut mv = tx.prepare("UPDATE assets SET path=?2 WHERE id=?1").map_err(|e| e.to_string())?;
        for (id, path) in &moved {
            mv.execute(params![id, path]).map_err(|e| e.to_string())?;
        }
    }
    {
        let mut up = tx
            .prepare(
                "INSERT INTO assets(path,name,ext,size,mtime,kind,taken,width,height,orientation,duration,
                    make,model,lens,focal,focal35,fnumber,exposure,iso,lat,lon,cloud,screenshot,taken_src,pano,
                    portrait,long_exposure,timelapse,slow_motion,cinematic,burst,screen_recording,raw,dual_camera)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,
                    ?26,?27,?28,?29,?30,?31,?32,?33,?34)
                 ON CONFLICT(path) DO UPDATE SET
                    -- file cambiato: impronta e testo vanno rifatti (mtime -1 = rileggi solo i metadati)
                    analysis_v=CASE WHEN assets.mtime<>-1 AND (assets.size<>excluded.size
                        OR assets.mtime<>excluded.mtime OR assets.cloud<>excluded.cloud)
                        THEN 0 ELSE assets.analysis_v END,
                    name=excluded.name, ext=excluded.ext, size=excluded.size, mtime=excluded.mtime,
                    kind=excluded.kind,
                    -- una data impostata a mano (taken_src = 6) sopravvive alle nuove scansioni
                    taken=CASE WHEN assets.taken_src=6 THEN assets.taken ELSE excluded.taken END,
                    width=excluded.width, height=excluded.height,
                    orientation=excluded.orientation, duration=excluded.duration, make=excluded.make,
                    model=excluded.model, lens=excluded.lens, focal=excluded.focal, focal35=excluded.focal35,
                    fnumber=excluded.fnumber, exposure=excluded.exposure, iso=excluded.iso,
                    lat=excluded.lat, lon=excluded.lon, cloud=excluded.cloud, screenshot=excluded.screenshot, pano=excluded.pano,
                    taken_src=CASE WHEN assets.taken_src=6 THEN 6 ELSE excluded.taken_src END,
                    portrait=excluded.portrait, long_exposure=excluded.long_exposure, timelapse=excluded.timelapse,
                    slow_motion=excluded.slow_motion, cinematic=excluded.cinematic, burst=excluded.burst,
                    screen_recording=excluded.screen_recording, raw=excluded.raw, dual_camera=excluded.dual_camera",
            )
            .map_err(|e| e.to_string())?;
        for (i, m) in &results {
            let f = todo[*i];
            up.execute(params![
                f.path.to_string_lossy(),
                f.name,
                f.ext,
                f.size as i64,
                f.mtime,
                f.kind,
                m.taken.unwrap_or(0),
                m.width,
                m.height,
                m.orientation,
                m.duration,
                m.make,
                m.model,
                m.lens,
                m.focal,
                m.focal35,
                m.fnumber,
                m.exposure,
                m.iso,
                m.lat,
                m.lon,
                f.cloud,
                m.screenshot,
                m.taken_src,
                m.pano,
                m.portrait as i64,
                m.long_exposure as i64,
                m.timelapse as i64,
                m.slow_motion as i64,
                m.cinematic as i64,
                m.burst as i64,
                m.screen_recording as i64,
                m.raw as i64,
                m.dual_camera as i64,
            ])
            .map_err(|e| e.to_string())?;
        }
        // HEIC riletti dopo l'aggiornamento e con la rotazione solo nell'EXIF: la miniatura in
        // cache è storta, va rifatta (edit_v cambia l'indirizzo, così non resta quella vecchia)
        let mut bump = tx.prepare("UPDATE assets SET edit_v=edit_v+1 WHERE id=?1").map_err(|e| e.to_string())?;
        for (i, m) in &results {
            let f = todo[*i];
            if f.cloud || m.orientation == 1 || !crate::meta::is_heif(&f.path) {
                continue;
            }
            if let Some(v) = existing.get(&*f.path.to_string_lossy()).filter(|v| v.2 == -1) {
                if crate::wic::heif_orientation(&f.path) != 1 {
                    bump.execute([v.0]).map_err(|e| e.to_string())?;
                    changed_ids.push(v.0);
                }
            }
        }
        let mut del = tx.prepare("DELETE FROM assets WHERE id=?1").map_err(|e| e.to_string())?;
        for id in &removed {
            del.execute([id]).map_err(|e| e.to_string())?;
        }
    }
    // album e volti non devono indicare elementi che non ci sono più
    tx.execute("DELETE FROM album_items WHERE asset_id NOT IN (SELECT id FROM assets)", [])
        .map_err(|e| e.to_string())?;
    mark_duplicates(&tx)?;
    tx.commit().map_err(|e| e.to_string())?;

    let mut stale = removed;
    stale.extend(changed_ids);
    Ok(ScanResult {
        stale_ids: stale,
        total: found.len(),
    })
}

pub struct ScanResult {
    /// id le cui miniature in cache vanno buttate (file rimossi o modificati)
    pub stale_ids: Vec<i64>,
    pub total: usize,
}

/// "IMG_1234(1)" → "IMG_1234": il suffisso che Windows/iCloud aggiungono alle copie.
fn strip_copy_suffix(stem: &str) -> &str {
    if let Some(open) = stem.rfind('(') {
        let inner = &stem[open + 1..];
        if inner.len() > 1 && inner.ends_with(')') && inner[..inner.len() - 1].bytes().all(|b| b.is_ascii_digit()) {
            return stem[..open].trim_end();
        }
    }
    stem
}

/// Primi e ultimi 64 KB del file: con stesso nome di base e stessa dimensione bastano a
/// distinguere una copia identica da una foto diversa con lo stesso numero.
pub(crate) fn sample(path: &Path) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    const N: u64 = 64 * 1024;
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let mut out = Vec::new();
    (&mut f).take(N).read_to_end(&mut out).ok()?;
    if len > 2 * N {
        f.seek(SeekFrom::Start(len - N)).ok()?;
        f.take(N).read_to_end(&mut out).ok()?;
    }
    Some(out)
}

/// Segna come `dup` le copie "(n)" identiche al file originale nella stessa cartella, così
/// la griglia non mostra due volte la stessa foto. I file restano su disco.
pub(crate) fn mark_duplicates(tx: &rusqlite::Transaction) -> Result<(), String> {
    // (cartella, nome di base, estensione, dimensione) → [(id, path, è una copia, cloud)]
    let mut groups: HashMap<(String, String, String, i64), Vec<(i64, String, bool, bool)>> = HashMap::new();
    {
        let mut st = tx
            .prepare("SELECT id, path, size, cloud FROM assets")
            .map_err(|e| e.to_string())?;
        let rows = st
            .query_map([], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)? != 0))
            })
            .map_err(|e| e.to_string())?;
        for (id, path, size, cloud) in rows.flatten() {
            let p = Path::new(&path);
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            let base = strip_copy_suffix(&stem).to_string();
            let copy = base.len() != stem.len();
            let dir = p.parent().map(|d| d.to_string_lossy().to_lowercase()).unwrap_or_default();
            let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            groups.entry((dir, base, ext, size)).or_default().push((id, path, copy, cloud));
        }
    }
    let mut dups: Vec<(i64, i64)> = Vec::new();
    for mut g in groups.into_values().filter(|g| g.len() > 1) {
        // l'originale è il file senza "(n)", altrimenti il primo indicizzato
        g.sort_by_key(|(id, _, copy, _)| (*copy, *id));
        let (orig_id, orig_path, _, orig_cloud) = &g[0];
        // leggere un segnaposto iCloud lo scaricherebbe
        if *orig_cloud {
            continue;
        }
        let Some(orig) = sample(Path::new(orig_path)) else { continue };
        for (id, path, _, cloud) in &g[1..] {
            if !cloud && sample(Path::new(path)).as_ref() == Some(&orig) {
                dups.push((*id, *orig_id));
            }
        }
    }
    tx.execute("UPDATE assets SET dup=0, dup_of=NULL WHERE dup<>0", [])
        .map_err(|e| e.to_string())?;
    let mut set = tx
        .prepare("UPDATE assets SET dup=1, dup_of=?2 WHERE id=?1")
        .map_err(|e| e.to_string())?;
    for (id, orig) in dups {
        set.execute([id, orig]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un file spostato in un'altra cartella tiene id, preferito e album; uno sparito no.
    #[test]
    fn moved_files_keep_their_data() {
        let root = std::env::temp_dir().join(format!("foto-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::write(root.join("a/uno.jpg"), b"prima foto").unwrap();
        std::fs::write(root.join("a/due.jpg"), b"seconda foto, piu' lunga").unwrap();
        let lib = Library::open(root.clone(), &root).unwrap();
        scan(&lib, &|_| {}).unwrap();
        let conn = crate::db::open(&lib.db).unwrap();
        let id = |n: &str| conn.query_row("SELECT id FROM assets WHERE name=?1", [n], |r| r.get::<_, i64>(0));
        let (uno, due) = (id("uno.jpg").unwrap(), id("due.jpg").unwrap());
        conn.execute("UPDATE assets SET favorite=1, title='Mare' WHERE id=?1", [uno]).unwrap();
        for a in [uno, due] {
            conn.execute("INSERT INTO album_items VALUES(1,?1,0)", [a]).unwrap();
        }
        std::fs::create_dir_all(root.join("b")).unwrap();
        std::fs::rename(root.join("a/uno.jpg"), root.join("b/uno.jpg")).unwrap();
        std::fs::remove_file(root.join("a/due.jpg")).unwrap();
        scan(&lib, &|_| {}).unwrap();
        assert_eq!(id("uno.jpg").unwrap(), uno);
        assert!(id("due.jpg").is_err());
        let (fav, title): (bool, String) = conn
            .query_row("SELECT favorite, title FROM assets WHERE id=?1", [uno], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert!(fav && title == "Mare");
        let items: Vec<i64> = conn
            .prepare("SELECT asset_id FROM album_items").unwrap()
            .query_map([], |r| r.get(0)).unwrap().flatten().collect();
        assert_eq!(items, [uno]);
        drop(conn);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn copy_suffix() {
        assert_eq!(strip_copy_suffix("img_1234(1)"), "img_1234");
        assert_eq!(strip_copy_suffix("img_1234 (12)"), "img_1234");
        assert_eq!(strip_copy_suffix("img_1234"), "img_1234");
        assert_eq!(strip_copy_suffix("foto (mare)"), "foto (mare)");
        assert_eq!(strip_copy_suffix("1080p()"), "1080p()");
    }

    #[test]
    fn screen_sizes() {
        assert!(is_screen_size(1170, 2532));
        assert!(is_screen_size(2532, 1170));
        assert!(!is_screen_size(768, 1024));
        assert!(!is_screen_size(1024, 1024));
    }
}
