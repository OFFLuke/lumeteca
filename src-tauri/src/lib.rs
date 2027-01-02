mod analysis;
mod commands;
mod db;
mod edit;
mod faces;
mod files;
mod memcache;
mod meta;
mod pool;
mod scan;
mod thumbs;
mod update;
mod web;
mod wic;

use memcache::MemCache;

use pool::Pool;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{AppHandle, Emitter, Manager, State};

/// Formati che WebView2 mostra da solo: l'originale viene servito così com'è.
const NATIVE_IMG: &[&str] = &["jpg", "jpeg", "png", "gif", "webp", "avif", "bmp"];
const THUMB_SIZES: &[i32] = &[256, 512];
const PREVIEW_SIZE: i32 = 2560;
/// Miniature tenute in RAM: tornando su una parte della griglia già vista le
/// immagini arrivano subito, senza rileggere il disco.
const THUMB_MEM_BYTES: usize = 192 * 1024 * 1024;
/// Massimo che una singola risposta Range carica in memoria (i video si leggono a pezzi).
const RANGE_MAX: u64 = 8 * 1024 * 1024;

/// FNV-1a a 64 bit: a differenza di `DefaultHasher` dà lo stesso valore con ogni
/// versione di Rust, quindi la cartella dati di riserva non cambia dopo un aggiornamento.
fn stable_hash(s: &str) -> u64 {
    stable_hash_bytes(s.as_bytes())
}

fn stable_hash_bytes(s: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// La cartella `new`, che prende il posto di `old` lasciata da quando l'app si chiamava Lumeteca.
/// Se `old` non si può spostare (es. la vecchia app è ancora aperta) si continua a usare quella.
fn inherited(new: PathBuf, old: &Path) -> PathBuf {
    if !new.exists() && old.is_dir() && std::fs::rename(old, &new).is_err() {
        return old.to_path_buf();
    }
    new
}

pub struct Library {
    pub root: PathBuf,
    /// cartella dei dati dell'app (indice + cache miniature)
    pub data: PathBuf,
    pub db: PathBuf,
}

impl Library {
    fn open(root: PathBuf, fallback_base: &Path) -> Result<Self, String> {
        if !root.is_dir() {
            return Err(format!("La cartella {} non esiste", root.display()));
        }
        // I dati stanno sull'SSD insieme alle foto; se la cartella è in sola
        // lettura (es. iCloud Photos) ripieghiamo sulla cartella dati dell'app.
        let mut data = inherited(root.join(".almond"), &root.join(".lumeteca"));
        if std::fs::create_dir_all(data.join("thumbs")).is_err() {
            let libs = fallback_base.join("libraries");
            data = libs.join(format!("{:016x}", stable_hash(&root.to_string_lossy())));
            if !data.exists() {
                // cartella creata dalle versioni precedenti (hash di `DefaultHasher`)
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                root.hash(&mut h);
                let legacy = libs.join(format!("{:016x}", h.finish()));
                if legacy.is_dir() {
                    data = legacy;
                }
            }
            std::fs::create_dir_all(data.join("thumbs")).map_err(|e| e.to_string())?;
        }
        let db = data.join("index.sqlite");
        db::init(&db).map_err(|e| e.to_string())?;
        Ok(Library { root, data, db })
    }

    fn thumb_path(&self, id: i64, tag: &str) -> PathBuf {
        self.data
            .join("thumbs")
            .join(format!("{:03}", id / 1000))
            .join(format!("{id}-{tag}.jpg"))
    }

    /// Cartella con le versioni a piena risoluzione delle foto modificate.
    fn edited_dir(&self, id: i64) -> PathBuf {
        self.data.join("edited").join(id.to_string())
    }

    /// Butta le immagini generate dalle modifiche precedenti di una foto.
    fn remove_edited(&self, id: i64) {
        let _ = std::fs::remove_dir_all(self.edited_dir(id));
        let Some(dir) = self.thumb_path(id, "").parent().map(Path::to_path_buf) else { return };
        let prefix = format!("{id}-e");
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    /// Butta tutte le immagini in cache di una foto.
    fn remove_thumbs(&self, id: i64) {
        for tag in ["256", "512", "p"] {
            let _ = std::fs::remove_file(self.thumb_path(id, tag));
        }
        self.remove_edited(id);
    }
}

#[derive(Clone)]
struct FileRef {
    path: PathBuf,
    ext: String,
    kind: u8,
    cloud: bool,
    /// modifiche non distruttive, `None` = originale
    edits: Option<edit::Edits>,
    edit_v: i64,
}

/// Lato massimo della copia di lavoro usata mentre si modifica una foto.
const EDIT_PROXY: i32 = 1600;

/// Immagine di partenza per modifiche e Appunti (già dritta, ridotta).
fn edit_source(path: &Path) -> Result<thumbs::Rgb, String> {
    wic::decode(path, EDIT_PROXY)
        .or_else(|_| thumbs::shell_image(path, EDIT_PROXY, false))
        .or_else(|_| thumbs::embedded_jpeg(path, EDIT_PROXY))
}

pub struct AppState {
    lib: RwLock<Option<Arc<Library>>>,
    index: RwLock<HashMap<i64, FileRef>>,
    scanning: AtomicBool,
    /// analisi dei volti in corso
    faces_running: AtomicBool,
    /// scansione terminata mentre i volti erano in analisi: va ripresa alla fine
    faces_again: AtomicBool,
    analysis_again: AtomicBool,
    /// cartella dei modelli ONNX
    models_dir: PathBuf,
    thumb_pool: Pool,
    io_pool: Pool,
    /// miniature già codificate, per id + dimensione
    thumb_mem: MemCache,
    /// foto aperta nell'editor, già decodificata: ogni ritocco parte da qui
    edit_proxy: Mutex<Option<(PathBuf, Arc<thumbs::Rgb>)>>,
    analysis_running: AtomicBool,
    config_dir: PathBuf,
    data_dir: PathBuf,
    /// pagina web per iPhone
    web: web::Server,
    updater: update::Updater,
}

impl AppState {
    fn library(&self) -> Result<Arc<Library>, String> {
        self.lib
            .read()
            .unwrap()
            .clone()
            .ok_or_else(|| "Nessuna libreria aperta".to_string())
    }

    fn reload_index(&self) -> Result<(), String> {
        let lib = self.library()?;
        let conn = db::open(&lib.db).map_err(|e| e.to_string())?;
        let mut st = conn
            .prepare("SELECT id, path, ext, kind, cloud, edits, edit_v FROM assets")
            .map_err(|e| e.to_string())?;
        let rows = st
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    FileRef {
                        path: PathBuf::from(r.get::<_, String>(1)?),
                        ext: r.get(2)?,
                        kind: r.get::<_, i64>(3)? as u8,
                        cloud: r.get::<_, i64>(4)? != 0,
                        edits: r
                            .get::<_, Option<String>>(5)?
                            .and_then(|j| serde_json::from_str(&j).ok())
                            .filter(|e: &edit::Edits| !e.is_empty()),
                        edit_v: r.get(6)?,
                    },
                ))
            })
            .map_err(|e| e.to_string())?;
        let map: HashMap<i64, FileRef> = rows.flatten().collect();
        *self.index.write().unwrap() = map;
        Ok(())
    }
}

// ------------------------------------------------------------------ impostazioni

#[derive(Serialize, Deserialize, Default)]
struct Settings {
    library: Option<PathBuf>,
    #[serde(default)]
    phone: web::Phone,
}

/// `None` se il file manca o non si legge.
fn read_settings(dir: &Path) -> Option<Settings> {
    let b = std::fs::read(dir.join("settings.json")).ok()?;
    // tollera il BOM UTF-8 se il file è stato modificato a mano
    serde_json::from_slice(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b)).ok()
}

fn load_settings(dir: &Path) -> Settings {
    read_settings(dir).unwrap_or_default()
}

/// Scrive accanto e poi scambia: app e server leggono gli stessi file, mai a metà.
fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let r = std::fs::write(&tmp, bytes).and_then(|_| {
        // l'altro processo può avere il file aperto per un istante
        let mut left = 20;
        loop {
            match std::fs::rename(&tmp, path) {
                Err(_) if left > 0 => {
                    left -= 1;
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                r => return r,
            }
        }
    });
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// Cambia solo quello che serve, senza perdere le altre impostazioni.
fn update_settings(dir: &Path, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = load_settings(dir);
    change(&mut s);
    let b = serde_json::to_vec_pretty(&s).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir)
        .and_then(|_| write_whole(&dir.join("settings.json"), &b))
        .map_err(|e| format!("Non riesco a salvare le impostazioni: {e}"))
}

// ---------------------------------------------------------------------- comandi

#[derive(Serialize)]
struct LibraryInfo {
    root: String,
    count: i64,
    scanning: bool,
}

/// Versione compatta per la griglia (decine di migliaia di elementi).
#[derive(Serialize)]
struct AssetLite {
    id: i64,
    /// ora locale dello scatto, secondi
    t: i64,
    /// 0 foto, 1 video
    k: u8,
    w: u32,
    h: u32,
    /// bit: 1 preferito, 2 nascosta, 4 cloud, 8 screenshot, 16 selfie, 32 panoramica, 64 senza data,
    /// 128 ritratto, 256 lunga esposizione, 512 time-lapse, 1024 slow motion, 2048 cinema,
    /// 4096 sequenza, 8192 registrazione schermo, 16384 raw, 32768 acquisizione doppia,
    /// 65536 eliminata, 131072 modificata
    f: u32,
    /// durata video (s)
    d: f32,
    /// versione (per invalidare la cache del browser)
    v: i64,
}

#[derive(Serialize)]
struct AssetDetail {
    id: i64,
    path: String,
    name: String,
    ext: String,
    size: i64,
    kind: u8,
    taken: i64,
    width: u32,
    height: u32,
    duration: f64,
    make: Option<String>,
    model: Option<String>,
    lens: Option<String>,
    focal: Option<f64>,
    focal35: Option<i64>,
    fnumber: Option<f64>,
    exposure: Option<String>,
    iso: Option<i64>,
    lat: Option<f64>,
    lon: Option<f64>,
    cloud: bool,
    favorite: bool,
    taken_src: u8,
    portrait: bool,
    long_exposure: bool,
    timelapse: bool,
    slow_motion: bool,
    cinematic: bool,
    burst: bool,
    screen_recording: bool,
    raw: bool,
    dual_camera: bool,
    title: Option<String>,
    caption: Option<String>,
    keywords: Option<String>,
    ocr: Option<String>,
}

#[tauri::command]
fn library_info(state: State<'_, AppState>) -> Option<LibraryInfo> {
    let lib = state.library().ok()?;
    let count = db::open(&lib.db)
        .ok()?
        .query_row("SELECT COUNT(*) FROM assets WHERE dup=0 AND hidden=0 AND trashed_at IS NULL", [],|r| r.get(0))
        .unwrap_or(0);
    Some(LibraryInfo {
        root: lib.root.to_string_lossy().to_string(),
        count,
        scanning: state.scanning.load(Ordering::Relaxed),
    })
}

#[tauri::command]
fn open_library(app: AppHandle, state: State<'_, AppState>, path: String) -> Result<(), String> {
    let lib = Library::open(PathBuf::from(&path), &state.data_dir)?;
    *state.lib.write().unwrap() = Some(Arc::new(lib));
    state.reload_index()?;
    let _ = update_settings(&state.config_dir, |s| s.library = Some(PathBuf::from(path)));
    start_scan(&app);
    Ok(())
}

#[tauri::command]
fn rescan(app: AppHandle) {
    start_scan(&app);
}

#[tauri::command]
fn list_assets(state: State<'_, AppState>) -> Result<Vec<AssetLite>, String> {
    assets(&state.conn()?)
}

fn assets(conn: &rusqlite::Connection) -> Result<Vec<AssetLite>, String> {
    let mut st = conn
        .prepare(
            "SELECT id, taken, kind, COALESCE(edit_w,width), COALESCE(edit_h,height), favorite, cloud,
                    screenshot, COALESCE(lens,'') LIKE '%front%', duration, mtime, COALESCE(make,''), taken_src, pano,
                    portrait, long_exposure, timelapse, slow_motion, cinematic, burst, screen_recording, raw, dual_camera,
                    hidden, trashed_at IS NOT NULL, edits IS NOT NULL, edit_v
             FROM assets WHERE dup=0 ORDER BY taken, id",
        )
        .map_err(|e| e.to_string())?;
    let rows = st
        .query_map([], |r| {
            let w: u32 = r.get(3)?;
            let h: u32 = r.get(4)?;
            let mut f = 0u32;
            if r.get::<_, bool>(5)? {
                f |= 1;
            }
            if r.get::<_, bool>(6)? {
                f |= 4;
            }
            if r.get::<_, bool>(7)? {
                f |= 8;
            }
            if r.get::<_, bool>(8)? {
                f |= 16;
            }
            if r.get::<_, i64>(12)? == 0 {
                f |= 64; // nessuna data di scatto: va nella sezione "Senza data"
            }
            // Panoramica: solo foto scattate in modalità Pano (iOS lo scrive nell'EXIF,
            // CustomRendered = 6). Le proporzioni non bastano: i video verticali e i ritagli
            // stretti sembrerebbero panoramiche.
            if r.get::<_, i64>(2)? == 0 && r.get::<_, bool>(13)? {
                f |= 32;
            }
            // Nuovi flag
            if r.get::<_, bool>(14)? {
                f |= 128; // portrait
            }
            if r.get::<_, bool>(15)? {
                f |= 256; // long_exposure
            }
            if r.get::<_, bool>(16)? {
                f |= 512; // timelapse
            }
            if r.get::<_, bool>(17)? {
                f |= 1024; // slow_motion
            }
            if r.get::<_, bool>(18)? {
                f |= 2048; // cinematic
            }
            if r.get::<_, bool>(19)? {
                f |= 4096; // burst
            }
            if r.get::<_, bool>(20)? {
                f |= 8192; // screen_recording
            }
            if r.get::<_, bool>(21)? {
                f |= 16384; // raw
            }
            if r.get::<_, bool>(22)? {
                f |= 32768; // dual_camera
            }
            if r.get::<_, bool>(23)? {
                f |= 2; // nascosta
            }
            if r.get::<_, bool>(24)? {
                f |= 65536; // eliminata
            }
            if r.get::<_, bool>(25)? {
                f |= 131072; // modificata
            }
            Ok(AssetLite {
                id: r.get(0)?,
                t: r.get(1)?,
                k: r.get::<_, i64>(2)? as u8,
                w,
                h,
                f,
                d: r.get::<_, f64>(9)? as f32,
                v: r.get::<_, i64>(10)? % 1_000_000 + r.get::<_, i64>(26)? * 1_000_000,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.flatten().collect())
}

#[tauri::command]
fn asset_detail(state: State<'_, AppState>, id: i64) -> Result<AssetDetail, String> {
    let lib = state.library()?;
    let conn = db::open(&lib.db).map_err(|e| e.to_string())?;
    conn.query_row(
        "SELECT id,path,name,ext,size,kind,taken,width,height,duration,make,model,lens,focal,focal35,
                fnumber,exposure,iso,lat,lon,cloud,favorite,taken_src,
                portrait,long_exposure,timelapse,slow_motion,cinematic,burst,screen_recording,raw,dual_camera,
                title,caption,keywords,NULLIF(ocr,'')
         FROM assets WHERE id=?1",
        [id],
        |r| {
            Ok(AssetDetail {
                id: r.get(0)?,
                path: r.get(1)?,
                name: r.get(2)?,
                ext: r.get(3)?,
                size: r.get(4)?,
                kind: r.get::<_, i64>(5)? as u8,
                taken: r.get(6)?,
                width: r.get(7)?,
                height: r.get(8)?,
                duration: r.get(9)?,
                make: r.get(10)?,
                model: r.get(11)?,
                lens: r.get(12)?,
                focal: r.get(13)?,
                focal35: r.get(14)?,
                fnumber: r.get(15)?,
                exposure: r.get(16)?,
                iso: r.get(17)?,
                lat: r.get(18)?,
                lon: r.get(19)?,
                cloud: r.get(20)?,
                favorite: r.get(21)?,
                taken_src: r.get::<_, i64>(22)? as u8,
                portrait: r.get(23)?,
                long_exposure: r.get(24)?,
                timelapse: r.get(25)?,
                slow_motion: r.get(26)?,
                cinematic: r.get(27)?,
                burst: r.get(28)?,
                screen_recording: r.get(29)?,
                raw: r.get(30)?,
                dual_camera: r.get(31)?,
                title: r.get(32)?,
                caption: r.get(33)?,
                keywords: r.get(34)?,
                ocr: r.get(35)?,
            })
        },
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_favorite(state: State<'_, AppState>, id: i64, value: bool) -> Result<(), String> {
    let lib = state.library()?;
    let conn = db::open(&lib.db).map_err(|e| e.to_string())?;
    conn.execute("UPDATE assets SET favorite=?2 WHERE id=?1", rusqlite::params![id, value])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Imposta a mano la data di scatto (ora locale codificata come UTC, come `taken`).
/// Resta solo nell'indice: il file originale non viene modificato.
#[tauri::command]
fn set_date(state: State<'_, AppState>, id: i64, taken: i64) -> Result<(), String> {
    // dal 1826 (prima fotografia) a oggi + 1 giorno
    if !(-4_544_000_000..chrono::Utc::now().timestamp() + 86_400).contains(&taken) {
        return Err("Data non valida".into());
    }
    let lib = state.library()?;
    let conn = db::open(&lib.db).map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE assets SET taken=?2, taken_src=?3 WHERE id=?1",
        rusqlite::params![id, taken, meta::SRC_MANUAL],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn reveal(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let f = state
        .index
        .read()
        .unwrap()
        .get(&id)
        .cloned()
        .ok_or("Elemento non trovato")?;
    // Explorer non accetta `"/select,C:\percorso con spazi"` (è ciò che produrrebbe `.arg`
    // quotando tutto l'argomento) e in quel caso apre Documenti: va passato
    // esattamente come `/select,"C:\percorso con spazi\file.jpg"`.
    let path = f.path.to_string_lossy().replace('/', "\\");
    let mut cmd = std::process::Command::new("explorer");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.raw_arg(format!("/select,\"{path}\""));
    }
    #[cfg(not(windows))]
    cmd.arg(&path);
    cmd.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

const PROJECT: &str = "https://github.com/OFFLuke/almond-camera-roll";
const SPONSORS: &str = "https://github.com/sponsors/OFFLuke";

/// Indirizzo della pagina Ko-fi scritta in donations.json, se c'è.
fn kofi_url(donations: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(donations).ok()?;
    let page = v["koFi"].as_str()?;
    let valid = !page.is_empty() && page.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then(|| format!("https://ko-fi.com/{page}"))
}

#[cfg(test)]
mod donation_tests {
    #[test]
    fn kofi_accepts_only_a_page_name() {
        let url = |page: &str| super::kofi_url(&serde_json::json!({ "koFi": page }).to_string());
        assert_eq!(url("prova_1").as_deref(), Some("https://ko-fi.com/prova_1"));
        assert_eq!(url(""), None);
        assert_eq!(url("https://ko-fi.com/prova"), None);
        assert_eq!(url("../altro"), None);
        // il file vero: vuoto finché la pagina non c'è, altrimenti un nome valido
        let real = include_str!("../../src/lib/donations.json");
        let v: serde_json::Value = serde_json::from_str(real).unwrap();
        assert_eq!(super::kofi_url(real).is_some(), v["koFi"] != "");
    }
}

/// Apre nel browser una pagina del progetto. L'interfaccia sceglie solo tra queste voci.
#[tauri::command]
fn open_link(app: AppHandle, what: String) -> Result<(), String> {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let target = match what.as_str() {
        "project" => HSTRING::from(PROJECT),
        "releases" => HSTRING::from(format!("{PROJECT}/releases/latest")),
        "issues" => HSTRING::from(format!("{PROJECT}/issues")),
        "sponsors" => HSTRING::from(SPONSORS),
        "kofi" => HSTRING::from(kofi_url(include_str!("../../src/lib/donations.json")).ok_or("Collegamento sconosciuto")?),
        "licenses" => {
            let p = app.path().resource_dir().map_err(|e| e.to_string())?.join("THIRD-PARTY-LICENSES.txt");
            HSTRING::from(p.as_os_str())
        }
        _ => return Err("Collegamento sconosciuto".into()),
    };
    let r = unsafe { ShellExecuteW(None, w!("open"), &target, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    // per ShellExecute i valori fino a 32 sono errori
    if r.0 as usize > 32 { Ok(()) } else { Err("Non riesco ad aprire il collegamento".into()) }
}

fn start_scan(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.scanning.swap(true, Ordering::SeqCst) {
        return; // già in corso
    }
    let Ok(lib) = state.library() else {
        state.scanning.store(false, Ordering::SeqCst);
        return;
    };
    let app = app.clone();
    std::thread::spawn(move || {
        let emit_app = app.clone();
        let res = scan::scan(&lib, &move |p| {
            let _ = emit_app.emit("scan-progress", p);
        });
        let state = app.state::<AppState>();
        match res {
            Ok(r) => {
                for id in &r.stale_ids {
                    state.thumb_mem.remove_id(*id);
                    lib.remove_thumbs(*id);
                }
                if !r.stale_ids.is_empty() {
                    if let Ok(conn) = db::open(&lib.db) {
                        let _ = faces::forget_assets(&conn, &lib, &r.stale_ids);
                    }
                }
                let _ = state.reload_index();
                let _ = app.emit("library-updated", r.total);
                // prima dei volti: finché risulta in corso, l'analisi che li segue si ferma subito
                state.scanning.store(false, Ordering::SeqCst);
                start_faces(&app);
            }
            Err(e) => {
                let _ = app.emit("scan-error", e);
                state.scanning.store(false, Ordering::SeqCst);
            }
        }
        let _ = app.emit("scan-progress", scan::Progress { phase: "done", done: 0, total: 0 });
    });
}

/// Analisi dei volti in sottofondo (dopo ogni scansione). Una sola alla volta.
fn start_faces(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.faces_running.swap(true, Ordering::SeqCst) {
        state.faces_again.store(true, Ordering::SeqCst);
        return;
    }
    let Ok(lib) = state.library() else {
        state.faces_running.store(false, Ordering::SeqCst);
        return;
    };
    let app = app.clone();
    std::thread::Builder::new()
        .name("faces".into())
        .spawn(move || {
            let state = app.state::<AppState>();
            loop {
                state.faces_again.store(false, Ordering::SeqCst);
                let keep_going = || {
                    state.library().map(|l| Arc::ptr_eq(&l, &lib)).unwrap_or(false)
                };
                let progress = |p: faces::FaceProgress| {
                    let _ = app.emit("faces-progress", p);
                };
                let updated = || {
                    let _ = app.emit("faces-updated", ());
                };
                // un panic (immagine rovinata, modello) non deve bloccare per sempre l'analisi
                let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    faces::run(&lib, &state.models_dir, &keep_going, &progress, &updated)
                }));
                match res {
                    Ok(Err(e)) => eprintln!("volti: {e}"),
                    Err(_) => eprintln!("volti: analisi interrotta da un errore"),
                    Ok(Ok(())) => {}
                }
                if !state.faces_again.load(Ordering::SeqCst) || !keep_going() {
                    break;
                }
            }
            state.faces_running.store(false, Ordering::SeqCst);
            let _ = app.emit("faces-progress", faces::FaceProgress { done: 0, total: 0 });
            start_analysis(&app, lib);
        })
        .ok();
}

/// Impronte per i duplicati e testo nelle foto, dopo i volti. Una sola alla volta.
fn start_analysis(app: &AppHandle, lib: Arc<Library>) {
    let state = app.state::<AppState>();
    // chi sta finendo vede la richiesta e riparte
    state.analysis_again.store(true, Ordering::SeqCst);
    if state.analysis_running.swap(true, Ordering::SeqCst) {
        return;
    }
    state.analysis_again.store(false, Ordering::SeqCst);
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("analysis".into()).spawn(move || {
        let state = app.state::<AppState>();
        // la scansione e i volti hanno la precedenza: alla loro fine l'analisi riparte
        let keep_going = || {
            !state.scanning.load(Ordering::SeqCst)
                && !state.faces_running.load(Ordering::SeqCst)
                && state.library().map(|l| Arc::ptr_eq(&l, &lib)).unwrap_or(false)
        };
        let progress = |p: analysis::AnalysisProgress| {
            let _ = app.emit("analysis-progress", p);
        };
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| analysis::run(&lib, &keep_going, &progress)));
        if let Ok(Err(e)) = res {
            eprintln!("analisi: {e}");
        }
        state.analysis_running.store(false, Ordering::SeqCst);
        let _ = app.emit("analysis-progress", analysis::AnalysisProgress { done: 0, total: 0 });
        let _ = app.emit("analysis-updated", ());
        if state.analysis_again.load(Ordering::SeqCst) {
            if let Ok(lib) = state.library() {
                start_analysis(&app, lib);
            }
        }
    });
    if spawned.is_err() {
        state.analysis_running.store(false, Ordering::SeqCst);
    }
}

#[tauri::command]
fn list_persons(state: State<'_, AppState>) -> Result<Vec<faces::Person>, String> {
    let lib = state.library()?;
    let conn = db::open(&lib.db).map_err(|e| e.to_string())?;
    faces::list(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
fn person_assets(state: State<'_, AppState>, id: i64) -> Result<Vec<i64>, String> {
    let lib = state.library()?;
    let conn = db::open(&lib.db).map_err(|e| e.to_string())?;
    faces::assets_of(&conn, id).map_err(|e| e.to_string())
}

#[tauri::command]
fn rename_person(state: State<'_, AppState>, id: i64, name: String) -> Result<i64, String> {
    let lib = state.library()?;
    let conn = db::open(&lib.db).map_err(|e| e.to_string())?;
    faces::rename(&conn, id, &name).map_err(|e| e.to_string())
}

#[tauri::command]
fn merge_persons(state: State<'_, AppState>, ids: Vec<i64>) -> Result<i64, String> {
    let lib = state.library()?;
    let conn = db::open(&lib.db).map_err(|e| e.to_string())?;
    faces::merge(&conn, &ids).map_err(|e| e.to_string())
}

#[tauri::command]
fn asset_faces(state: State<'_, AppState>, id: i64) -> Result<Vec<faces::AssetFace>, String> {
    let lib = state.library()?;
    let conn = db::open(&lib.db).map_err(|e| e.to_string())?;
    faces::faces_of(&conn, id).map_err(|e| e.to_string())
}

/// `person` = null: "non è questa persona".
#[tauri::command]
fn set_face_person(state: State<'_, AppState>, face: i64, person: Option<i64>) -> Result<(), String> {
    let lib = state.library()?;
    let conn = db::open(&lib.db).map_err(|e| e.to_string())?;
    faces::set_face_person(&conn, face, person).map_err(|e| e.to_string())
}

#[tauri::command]
fn create_person(state: State<'_, AppState>, name: String) -> Result<i64, String> {
    if name.trim().is_empty() {
        return Err("Il nome è vuoto".into());
    }
    let lib = state.library()?;
    let conn = db::open(&lib.db).map_err(|e| e.to_string())?;
    faces::create_person(&conn, &name).map_err(|e| e.to_string())
}

// ------------------------------------------------- protocollo foto:// (immagini)

/// Le URL di miniature e anteprime contengono la versione del file (`?v=`): si possono
/// tenere in cache per sempre. Gli originali no, quindi vanno sempre rivalidati.
const CACHE_FOREVER: &str = "max-age=31536000, immutable";
const CACHE_NONE: &str = "no-cache";

fn respond(status: StatusCode, mime: &str, cache: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, cache)
        .body(body)
        .unwrap()
}

fn not_found() -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .body(Vec::new())
        .unwrap()
}

fn server_error() -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::INTERNAL_SERVER_ERROR)
        .body(Vec::new())
        .unwrap()
}

fn mime_for(ext: &str) -> &'static str {
    match ext {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "heic" | "heif" => "image/heic",
        "mov" => "video/mp4", // i MOV dell'iPhone sono contenitori compatibili
        "mp4" | "m4v" => "video/mp4",
        "3gp" => "video/3gpp",
        _ => "application/octet-stream",
    }
}

/// Miniatura o anteprima generata da Windows e salvata in cache su disco.
fn cached_render(
    lib: &Library,
    mem: Option<&MemCache>,
    f: &FileRef,
    id: i64,
    size: i32,
    tag: &str,
) -> Response<Vec<u8>> {
    if let Some(b) = mem.and_then(|m| m.get(id, tag)) {
        return respond(StatusCode::OK, "image/jpeg", CACHE_FOREVER, b);
    }
    // le foto modificate hanno file propri: una richiesta partita prima di un salvataggio
    // non può lasciare in cache la versione vecchia
    let cache = match f.edits {
        Some(_) => lib.thumb_path(id, &format!("e{}-{tag}", f.edit_v)),
        None => lib.thumb_path(id, tag),
    };
    if let Ok(b) = std::fs::read(&cache) {
        if let Some(m) = mem {
            m.put(id, tag, &b);
        }
        return respond(StatusCode::OK, "image/jpeg", CACHE_FOREVER, b);
    }
    // Per i video: prima prova con shell di Windows (ha decoder HEVC/HEIC se estensioni installate)
    // Se fallisce o è cloud-only, ripiega su ffmpeg (se disponibile) per estrarre un frame.
    let mut result = match &f.edits {
        // si parte da un'immagine più grande: un ritaglio stretto non deve uscire sgranato
        Some(e) if !f.cloud => edit::render(&f.path, e, size),
        _ => thumbs::photo_image(&f.path, size, f.cloud),
    };
    if result.is_err() && !f.cloud && f.edits.is_none() {
        result = if f.kind == 1 {
            // frame del video con Media Foundation, poi ffmpeg se installato
            thumbs::mf_frame(&f.path, size).or_else(|_| thumbs::ffmpeg_frame(&f.path, size))
        } else {
            // RAW e simili: anteprima JPEG incorporata nel file
            thumbs::embedded_jpeg(&f.path, size).or_else(|_| wic::decode(&f.path, size))
        };
    }
    match result {
        Ok(img) => match thumbs::encode_jpeg(&img, if tag == "p" { 90 } else { 82 }) {
            Ok(jpg) => {
                if let Some(dir) = cache.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = write_whole(&cache, &jpg);
                if let Some(m) = mem {
                    m.put(id, tag, &jpg);
                }
                respond(StatusCode::OK, "image/jpeg", CACHE_FOREVER, jpg)
            }
            Err(_) => not_found(),
        },
        Err(e) => {
            eprintln!("thumb fail id={} path={} err={}", id, f.path.display(), e);
            not_found()
        }
    }
}

/// Serve il file originale, con supporto Range (necessario per i video).
fn serve_original(f: &FileRef, req: &Request<Vec<u8>>, cache: &str) -> Response<Vec<u8>> {
    if f.cloud {
        return not_found();
    }
    let Ok(mut file) = std::fs::File::open(&f.path) else { return not_found() };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mime = mime_for(&f.ext);
    let range = req
        .headers()
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("bytes="))
        .map(|s| {
            let mut it = s.splitn(2, '-');
            let a = it.next().and_then(|x| x.trim().parse::<u64>().ok());
            let b = it.next().and_then(|x| x.trim().parse::<u64>().ok());
            (a, b)
        });
    match range {
        Some((start, end)) if len > 0 => {
            const CHUNK: u64 = 4 * 1024 * 1024;
            let (start, end) = match (start, end) {
                // una risposta più corta del richiesto è valida: Content-Range dice cosa contiene
                (Some(a), Some(b)) => (a, b.min(len - 1).min(a.saturating_add(RANGE_MAX - 1))),
                (Some(a), None) => (a, (a + CHUNK - 1).min(len - 1)),
                (None, Some(n)) => (len.saturating_sub(n), len - 1),
                (None, None) => (0, (CHUNK - 1).min(len - 1)),
            };
            if start > end || start >= len {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::CONTENT_RANGE, format!("bytes */{len}"))
                    .body(Vec::new())
                    .unwrap();
            }
            let mut buf = vec![0u8; (end - start + 1) as usize];
            if file.seek(SeekFrom::Start(start)).is_err() || file.read_exact(&mut buf).is_err() {
                return not_found();
            }
            Response::builder()
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_TYPE, mime)
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"))
                .header(header::CACHE_CONTROL, cache)
                .body(buf)
                .unwrap()
        }
        _ => {
            let mut buf = Vec::with_capacity(len as usize);
            if file.read_to_end(&mut buf).is_err() {
                return not_found();
            }
            let mut r = respond(StatusCode::OK, mime, cache, buf);
            r.headers_mut()
                .insert(header::ACCEPT_RANGES, header::HeaderValue::from_static("bytes"));
            r
        }
    }
}

fn render_edit(state: &AppState, f: &FileRef, query: &str) -> Response<Vec<u8>> {
    if f.kind != 0 || f.cloud {
        return not_found();
    }
    let edits = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("e="))
        .and_then(url_decode)
        .and_then(|j| serde_json::from_str::<edit::Edits>(&j).ok())
        .unwrap_or_default();
    let src = {
        let mut g = state.edit_proxy.lock().unwrap_or_else(|e| e.into_inner());
        match &*g {
            Some((p, img)) if *p == f.path => img.clone(),
            _ => {
                let Ok(img) = edit_source(&f.path) else { return not_found() };
                let img = Arc::new(img);
                *g = Some((f.path.clone(), img.clone()));
                img
            }
        }
    };
    let max = query.split('&').find_map(|kv| kv.strip_prefix("s=")).and_then(|v| v.parse().ok()).unwrap_or(EDIT_PROXY);
    let copy = thumbs::fit(thumbs::Rgb { w: src.w, h: src.h, px: src.px.clone() }, max);
    match thumbs::encode_jpeg(&edit::apply(copy, &edits), 88) {
        Ok(b) => respond(StatusCode::OK, "image/jpeg", CACHE_NONE, b),
        Err(_) => server_error(),
    }
}

/// Decodifica `%XX` (il testo arriva da `encodeURIComponent`).
fn url_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            out.push(u8::from_str_radix(s.get(i + 1..i + 3)?, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn handle_request(app: &AppHandle, req: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let state = app.state::<AppState>();
    let Ok(lib) = state.library() else { return not_found() };
    let mut parts = req.uri().path().trim_start_matches('/').split('/');
    let (Some(kind), Some(id)) = (parts.next(), parts.next().and_then(|s| s.parse::<i64>().ok())) else {
        return not_found();
    };
    if kind == "face" {
        // ritaglio del volto salvato durante l'analisi; gli id dei volti non vengono riusati
        return match std::fs::read(faces::crop_path(&lib, id)) {
            Ok(b) => respond(StatusCode::OK, "image/jpeg", CACHE_FOREVER, b),
            Err(_) => not_found(),
        };
    }
    let Some(f) = state.index.read().unwrap().get(&id).cloned() else { return not_found() };
    let query = req.uri().query().unwrap_or("");
    match kind {
        "thumb" => {
            let want = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("s=")?.parse::<i32>().ok())
                .unwrap_or(256);
            let size = *THUMB_SIZES.iter().find(|s| **s >= want).unwrap_or(&512);
            cached_render(&lib, Some(&state.thumb_mem), &f, id, size, &size.to_string())
        }
        "preview" => {
            if f.kind == 0 && f.edits.is_none() && NATIVE_IMG.contains(&f.ext.as_str()) && !f.cloud {
                serve_original(&f, req, CACHE_FOREVER)
            } else {
                cached_render(&lib, None, &f, id, PREVIEW_SIZE, "p")
            }
        }
        "original" => serve_original(&f, req, CACHE_NONE),
        // anteprima dell'editor: `e` = modifiche in JSON (codificate per URL)
        "edit" => render_edit(&state, &f, query),
        _ => not_found(),
    }
}

// ------------------------------------------------------------------------- avvio

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // il server per iPhone è lo stesso programma, senza finestra
    let server = std::env::args().any(|a| a == web::SERVER_ARG);
    let mut context = tauri::generate_context!();
    if server {
        context.config_mut().app.windows.clear();
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("foto", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let state = app.state::<AppState>();
            let is_thumb = request.uri().path().starts_with("/thumb/");
            let pool = if is_thumb { state.thumb_pool.clone() } else { state.io_pool.clone() };
            pool.spawn(move || {
                // un panic (file rovinato, decoder) non deve lasciare la richiesta appesa
                let resp = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    handle_request(&app, &request)
                }))
                .unwrap_or_else(|_| server_error());
                responder.respond(resp);
            });
        })
        .setup(move |app| {
            let old = app.config().identifier.replace("almond", "lumeteca");
            let inherit = |dir: PathBuf| inherited(dir.clone(), &dir.with_file_name(&old));
            let config_dir = inherit(app.path().app_config_dir()?);
            let data_dir = inherit(app.path().app_data_dir()?);
            // i modelli viaggiano come risorse dell'app; in sviluppo stanno in src-tauri/models
            let models_dir = app
                .path()
                .resource_dir()
                .map(|d| d.join("models"))
                .ok()
                .filter(|d| d.join(faces::DET_MODEL).is_file())
                .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("models"));
            let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
            app.manage(AppState {
                lib: RwLock::new(None),
                index: RwLock::new(HashMap::new()),
                scanning: AtomicBool::new(false),
                faces_running: AtomicBool::new(false),
                faces_again: AtomicBool::new(false),
                analysis_again: AtomicBool::new(false),
                models_dir,
                thumb_pool: Pool::new((cpus / 2).clamp(2, 6), "thumb", true),
                io_pool: Pool::new(4, "io", false),
                thumb_mem: MemCache::new(if server { THUMB_MEM_BYTES / 3 } else { THUMB_MEM_BYTES }),
                edit_proxy: Mutex::new(None),
                analysis_running: AtomicBool::new(false),
                config_dir: config_dir.clone(),
                data_dir,
                web: web::Server::default(),
                updater: update::Updater::default(),
            });
            if server {
                web::run_server(app.handle());
                return Ok(());
            }
            update::clean(&app.state::<AppState>().data_dir);
            let settings = load_settings(&config_dir);
            if let Some(root) = settings.library {
                let state = app.state::<AppState>();
                if let Ok(lib) = Library::open(root, &state.data_dir) {
                    *state.lib.write().unwrap() = Some(Arc::new(lib));
                    let _ = state.reload_index();
                    start_scan(app.handle());
                }
            }
            web::init(app.handle(), settings.phone);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            library_info,
            open_library,
            rescan,
            list_assets,
            asset_detail,
            set_favorite,
            reveal,
            open_link,
            set_date,
            list_persons,
            person_assets,
            rename_person,
            merge_persons,
            asset_faces,
            set_face_person,
            create_person,
            commands::list_albums,
            commands::create_album,
            commands::update_album,
            commands::delete_album,
            commands::album_add,
            commands::album_remove,
            commands::set_favorites,
            commands::set_hidden,
            commands::trash,
            commands::restore,
            commands::purge,
            commands::set_text,
            commands::add_keywords,
            commands::search_docs,
            commands::person_links,
            commands::duplicate_groups,
            commands::merge_duplicates,
            commands::get_edits,
            commands::save_edits,
            commands::auto_edits,
            commands::copy_files,
            commands::drag_files,
            commands::export_files,
            commands::import_sources,
            commands::import_files,
            commands::media_extensions,
            web::phone_status,
            web::phone_set,
            web::phone_revoke,
            update::update_check,
            update::update_download,
            update::update_install
        ])
        .run(context)
        .expect("errore durante l'avvio di Foto");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inherits_the_old_folder_once() {
        let root = std::env::temp_dir().join(format!("almond-inherit-{}", std::process::id()));
        let (new, old) = (root.join("new"), root.join("old"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("index.sqlite"), "1").unwrap();
        // spostata con il contenuto
        assert_eq!(inherited(new.clone(), &old), new);
        assert!(new.join("index.sqlite").is_file() && !old.exists());
        // una cartella nuova già presente non si tocca
        std::fs::create_dir_all(&old).unwrap();
        assert_eq!(inherited(new.clone(), &old), new);
        assert!(old.is_dir() && new.join("index.sqlite").is_file());
        std::fs::remove_dir_all(&root).unwrap();
        // senza nulla da ereditare resta la cartella nuova
        assert_eq!(inherited(new.clone(), &old), new);
    }
}
