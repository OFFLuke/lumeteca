//! Comandi per organizzare la libreria: album, cestino, testi, modifiche, esportazione.
//! Tutto ciò che riguarda le foto vive nell'indice: i file originali non vengono toccati,
//! tranne `purge`, che li sposta nel Cestino di Windows.

use crate::edit::Edits;
use crate::{analysis, db, edit, faces, files, scan, start_scan, thumbs, AppState, FileRef, Library};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager, State};

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

impl AppState {
    pub(crate) fn conn(&self) -> Result<Connection, String> {
        db::open(&self.library()?.db).map_err(err)
    }

    pub(crate) fn file(&self, id: i64) -> Result<FileRef, String> {
        self.index.read().unwrap().get(&id).cloned().ok_or_else(|| "Elemento non trovato".into())
    }
}

/// Esegue la stessa istruzione per ogni id, tutto o niente.
fn each(conn: &mut Connection, sql: &str, ids: &[i64], extra: &dyn rusqlite::ToSql) -> Result<(), String> {
    let tx = conn.transaction().map_err(err)?;
    {
        let mut st = tx.prepare(sql).map_err(err)?;
        for id in ids {
            st.execute(params![id, extra]).map_err(err)?;
        }
    }
    tx.commit().map_err(err)
}

// ------------------------------------------------------------------------- album

#[derive(Serialize)]
pub struct Album {
    id: i64,
    name: String,
    /// 0 album, 1 cartella, 2 album smart
    kind: i64,
    parent: Option<i64>,
    rules: Option<String>,
    /// contenuto, in ordine di aggiunta (vuoto per cartelle e album smart)
    pub ids: Vec<i64>,
}

pub fn albums(conn: &Connection) -> rusqlite::Result<Vec<Album>> {
    let mut items: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut st = conn.prepare("SELECT album_id, asset_id FROM album_items ORDER BY added, asset_id")?;
    for r in st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))? {
        let (album, asset): (i64, i64) = r?;
        items.entry(album).or_default().push(asset);
    }
    let mut st = conn.prepare("SELECT id, name, kind, parent, rules FROM albums ORDER BY name COLLATE NOCASE, id")?;
    let rows = st.query_map([], |r| {
        let id = r.get(0)?;
        Ok(Album {
            id,
            name: r.get(1)?,
            kind: r.get(2)?,
            parent: r.get(3)?,
            rules: r.get(4)?,
            ids: items.remove(&id).unwrap_or_default(),
        })
    })?;
    rows.collect()
}

fn clean_name(name: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() {
        return Err("Il nome è vuoto".into());
    }
    Ok(n.to_string())
}

/// Una cartella non può finire dentro sé stessa o dentro una sua sottocartella.
fn check_parent(conn: &Connection, id: Option<i64>, parent: Option<i64>) -> Result<(), String> {
    let mut cur = parent;
    let mut steps = 0;
    while let Some(p) = cur {
        if Some(p) == id || steps > 100 {
            return Err("Una cartella non può contenere sé stessa".into());
        }
        let (kind, up): (i64, Option<i64>) = conn
            .query_row("SELECT kind, parent FROM albums WHERE id=?1", [p], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|_| "Cartella non trovata".to_string())?;
        if kind != 1 {
            return Err("Solo una cartella può contenere album".into());
        }
        cur = up;
        steps += 1;
    }
    Ok(())
}

#[tauri::command]
pub fn list_albums(state: State<'_, AppState>) -> Result<Vec<Album>, String> {
    albums(&state.conn()?).map_err(err)
}

#[tauri::command]
pub fn create_album(
    state: State<'_, AppState>,
    name: String,
    kind: i64,
    parent: Option<i64>,
    rules: Option<String>,
    ids: Vec<i64>,
) -> Result<i64, String> {
    let mut conn = state.conn()?;
    let name = clean_name(&name)?;
    if !(0..=2).contains(&kind) {
        return Err("Tipo di album non valido".into());
    }
    check_parent(&conn, None, parent)?;
    conn.execute(
        "INSERT INTO albums(name,kind,parent,rules,created) VALUES(?1,?2,?3,?4,?5)",
        params![name, kind, parent, rules, now()],
    )
    .map_err(err)?;
    let id = conn.last_insert_rowid();
    if kind == 0 {
        add_items(&mut conn, id, &ids)?;
    }
    Ok(id)
}

fn add_items(conn: &mut Connection, album: i64, ids: &[i64]) -> Result<(), String> {
    each(
        conn,
        &format!("INSERT OR IGNORE INTO album_items(asset_id, album_id, added) VALUES(?1, ?2, {})", now()),
        ids,
        &album,
    )
}

#[tauri::command]
pub fn update_album(
    state: State<'_, AppState>,
    id: i64,
    name: String,
    parent: Option<i64>,
    rules: Option<String>,
) -> Result<(), String> {
    let conn = state.conn()?;
    let name = clean_name(&name)?;
    check_parent(&conn, Some(id), parent)?;
    conn.execute("UPDATE albums SET name=?2, parent=?3, rules=?4 WHERE id=?1", params![id, name, parent, rules])
        .map_err(err)?;
    Ok(())
}

/// Elimina l'album (le foto restano). Il contenuto di una cartella sale di un livello.
#[tauri::command]
pub fn delete_album(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    remove_album(&mut state.conn()?, id)
}

fn remove_album(conn: &mut Connection, id: i64) -> Result<(), String> {
    let tx = conn.transaction().map_err(err)?;
    tx.execute("UPDATE albums SET parent=(SELECT parent FROM albums WHERE id=?1) WHERE parent=?1", [id]).map_err(err)?;
    tx.execute("DELETE FROM album_items WHERE album_id=?1", [id]).map_err(err)?;
    tx.execute("DELETE FROM albums WHERE id=?1", [id]).map_err(err)?;
    tx.commit().map_err(err)
}

#[tauri::command]
pub fn album_add(state: State<'_, AppState>, id: i64, ids: Vec<i64>) -> Result<(), String> {
    add_items(&mut state.conn()?, id, &ids)
}

#[tauri::command]
pub fn album_remove(state: State<'_, AppState>, id: i64, ids: Vec<i64>) -> Result<(), String> {
    each(&mut state.conn()?, "DELETE FROM album_items WHERE asset_id=?1 AND album_id=?2", &ids, &id)
}

// ------------------------------------------------- preferiti, nascosti, cestino

#[tauri::command]
pub fn set_favorites(state: State<'_, AppState>, ids: Vec<i64>, value: bool) -> Result<(), String> {
    each(&mut state.conn()?, "UPDATE assets SET favorite=?2 WHERE id=?1", &ids, &value)
}

#[tauri::command]
pub fn set_hidden(state: State<'_, AppState>, ids: Vec<i64>, value: bool) -> Result<(), String> {
    each(&mut state.conn()?, "UPDATE assets SET hidden=?2 WHERE id=?1", &ids, &value)
}

/// "Elimina": finisce in "Eliminati di recente", il file resta dov'è.
#[tauri::command]
pub fn trash(state: State<'_, AppState>, ids: Vec<i64>) -> Result<(), String> {
    each(&mut state.conn()?, "UPDATE assets SET trashed_at=?2 WHERE id=?1", &ids, &now())
}

#[tauri::command]
pub fn restore(state: State<'_, AppState>, ids: Vec<i64>) -> Result<(), String> {
    each(&mut state.conn()?, "UPDATE assets SET trashed_at=?2 WHERE id=?1", &ids, &None::<i64>)
}

/// Elementi da togliere davvero: solo quelli già eliminati, con le loro copie identiche
/// (che altrimenti ricomparirebbero in libreria).
fn purge_targets(conn: &Connection, ids: &[i64]) -> Result<Vec<(i64, String)>, String> {
    let mut st = conn
        .prepare(
            "SELECT id, path FROM assets WHERE (id=?1 OR dup_of=?1)
             AND EXISTS(SELECT 1 FROM assets WHERE id=?1 AND trashed_at IS NOT NULL)",
        )
        .map_err(err)?;
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for id in ids {
        for r in st.query_map([id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(err)? {
            let r = r.map_err(err)?;
            if seen.insert(r.0) {
                out.push(r);
            }
        }
    }
    Ok(out)
}

fn forget(conn: &mut Connection, ids: &[i64]) -> Result<(), String> {
    let tx = conn.transaction().map_err(err)?;
    for id in ids {
        tx.execute("DELETE FROM album_items WHERE asset_id=?1", [id]).map_err(err)?;
        tx.execute("DELETE FROM assets WHERE id=?1", [id]).map_err(err)?;
    }
    tx.commit().map_err(err)
}

/// Sposta nel Cestino di Windows i file già eliminati. Restituisce quanti ne ha spostati.
#[tauri::command]
pub async fn purge(app: AppHandle, ids: Vec<i64>) -> Result<usize, String> {
    let state = app.state::<AppState>();
    let lib = state.library()?;
    let mut conn = state.conn()?;
    let targets = purge_targets(&conn, &ids)?;
    let paths: Vec<PathBuf> = targets.iter().map(|t| PathBuf::from(&t.1)).collect();
    let ok = files::recycle(&paths)?;
    let gone: Vec<i64> = targets.iter().zip(ok).filter(|(_, ok)| *ok).map(|(t, _)| t.0).collect();
    let _ = faces::forget_assets(&conn, &lib, &gone);
    drop_cache(&state, &lib, &gone);
    forget(&mut conn, &gone)?;
    state.reload_index()?;
    if gone.len() < targets.len() {
        return Err(format!("{} file non sono stati spostati nel Cestino (pieno, non disponibile, oppure file in uso)", targets.len() - gone.len()));
    }
    Ok(gone.len())
}

fn drop_cache(state: &AppState, lib: &Library, ids: &[i64]) {
    for id in ids {
        state.thumb_mem.remove_id(*id);
        lib.remove_thumbs(*id);
    }
}

// ------------------------------------------------------------------------- testi

#[tauri::command]
pub fn set_text(
    state: State<'_, AppState>,
    id: i64,
    title: String,
    caption: String,
    keywords: Vec<String>,
) -> Result<(), String> {
    let opt = |s: &str| Some(s.trim().to_string()).filter(|s| !s.is_empty());
    state
        .conn()?
        .execute(
            "UPDATE assets SET title=?2, caption=?3, keywords=?4 WHERE id=?1",
            params![id, opt(&title), opt(&caption), join_keywords(keywords.iter().map(|s| s.as_str()))],
        )
        .map_err(err)?;
    Ok(())
}

/// Parole chiave senza doppioni (maiuscole ignorate), separate da virgola.
fn join_keywords<'a>(words: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut seen = HashSet::new();
    let out: Vec<&str> = words
        .flat_map(|w| w.split(','))
        .map(str::trim)
        .filter(|w| !w.is_empty() && seen.insert(w.to_lowercase()))
        .collect();
    (!out.is_empty()).then(|| out.join(","))
}

#[tauri::command]
pub fn add_keywords(state: State<'_, AppState>, ids: Vec<i64>, words: Vec<String>) -> Result<(), String> {
    let mut conn = state.conn()?;
    let tx = conn.transaction().map_err(err)?;
    for id in ids {
        let old: Option<String> = tx
            .query_row("SELECT keywords FROM assets WHERE id=?1", [id], |r| r.get(0))
            .optional()
            .map_err(err)?
            .flatten();
        let all = join_keywords(old.as_deref().into_iter().chain(words.iter().map(|s| s.as_str())));
        tx.execute("UPDATE assets SET keywords=?2 WHERE id=?1", params![id, all]).map_err(err)?;
    }
    tx.commit().map_err(err)
}

/// Testi per la ricerca e la mappa, un elemento per foto.
#[derive(Serialize)]
pub struct SearchDoc {
    pub id: i64,
    /// nome del file
    n: String,
    title: Option<String>,
    caption: Option<String>,
    keywords: Option<String>,
    /// fotocamera
    cam: Option<String>,
    lat: Option<f64>,
    lon: Option<f64>,
    /// testo riconosciuto nella foto
    ocr: Option<String>,
    /// istante di eliminazione
    trashed: Option<i64>,
}

#[tauri::command]
pub fn search_docs(state: State<'_, AppState>) -> Result<Vec<SearchDoc>, String> {
    docs(&state.conn()?)
}

pub fn docs(conn: &Connection) -> Result<Vec<SearchDoc>, String> {
    let mut st = conn
        .prepare(
            "SELECT id, name, title, caption, keywords,
                NULLIF(TRIM(COALESCE(make,'')||' '||COALESCE(model,'')),''), lat, lon, NULLIF(ocr,''), trashed_at
             FROM assets WHERE dup=0",
        )
        .map_err(err)?;
    let rows = st
        .query_map([], |r| {
            Ok(SearchDoc {
                id: r.get(0)?,
                n: r.get(1)?,
                title: r.get(2)?,
                caption: r.get(3)?,
                keywords: r.get(4)?,
                cam: r.get(5)?,
                lat: r.get(6)?,
                lon: r.get(7)?,
                ocr: r.get(8)?,
                trashed: r.get(9)?,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}

/// Coppie [foto, persona] per cercare le foto per nome.
#[tauri::command]
pub fn person_links(state: State<'_, AppState>) -> Result<Vec<(i64, i64)>, String> {
    links(&state.conn()?)
}

pub fn links(conn: &Connection) -> Result<Vec<(i64, i64)>, String> {
    let mut st = conn
        .prepare("SELECT DISTINCT asset_id, person_id FROM faces WHERE person_id IS NOT NULL")
        .map_err(err)?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}

// --------------------------------------------------------------------- duplicati

#[tauri::command]
pub async fn duplicate_groups(app: AppHandle) -> Result<Vec<Vec<i64>>, String> {
    analysis::duplicate_groups(&app.state::<AppState>().conn()?)
}

/// Tiene `keep`, che eredita preferito, album e testi; le altre vanno tra gli eliminati.
#[tauri::command]
pub fn merge_duplicates(state: State<'_, AppState>, keep: i64, others: Vec<i64>) -> Result<(), String> {
    merge_into(&mut state.conn()?, keep, &others)
}

fn merge_into(conn: &mut Connection, keep: i64, others: &[i64]) -> Result<(), String> {
    let tx = conn.transaction().map_err(err)?;
    for o in others.iter().filter(|o| **o != keep) {
        tx.execute("INSERT OR IGNORE INTO album_items(album_id, asset_id, added) SELECT album_id, ?1, added FROM album_items WHERE asset_id=?2", [keep, *o])
            .map_err(err)?;
        let kw = |id: i64| tx.query_row("SELECT keywords FROM assets WHERE id=?1", [id], |r| r.get::<_, Option<String>>(0)).map_err(err);
        let (a, b) = (kw(keep)?, kw(*o)?);
        let all = join_keywords(a.as_deref().into_iter().chain(b.as_deref()));
        tx.execute(
            "UPDATE assets SET keywords=?3,
                favorite=MAX(favorite, (SELECT favorite FROM assets WHERE id=?2)),
                title=COALESCE(title, (SELECT title FROM assets WHERE id=?2)),
                caption=COALESCE(caption, (SELECT caption FROM assets WHERE id=?2))
             WHERE id=?1",
            params![keep, o, all],
        )
        .map_err(err)?;
        tx.execute("UPDATE assets SET trashed_at=?2 WHERE id=?1", params![o, now()]).map_err(err)?;
    }
    tx.commit().map_err(err)
}

// --------------------------------------------------------------------- modifiche

fn editable(f: &FileRef) -> Result<(), String> {
    if f.kind != 0 {
        return Err("I video non si possono modificare".into());
    }
    if f.cloud {
        return Err("La foto è solo su iCloud: va prima scaricata".into());
    }
    Ok(())
}

#[tauri::command]
pub fn get_edits(state: State<'_, AppState>, id: i64) -> Result<Edits, String> {
    Ok(state.file(id)?.edits.unwrap_or_default())
}

/// Salva le modifiche; vuote = torna all'originale.
#[tauri::command]
pub async fn save_edits(app: AppHandle, id: i64, edits: Edits) -> Result<(), String> {
    let state = app.state::<AppState>();
    let lib = state.library()?;
    let f = state.file(id)?;
    editable(&f)?;
    let conn = state.conn()?;
    if edits.is_empty() {
        conn.execute("UPDATE assets SET edits=NULL, edit_w=NULL, edit_h=NULL, edit_v=edit_v+1 WHERE id=?1", [id])
            .map_err(err)?;
    } else {
        let (w, h): (u32, u32) = conn
            .query_row("SELECT width, height FROM assets WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(err)?;
        let (w, h) = edit::output_size(w, h, &edits);
        conn.execute(
            "UPDATE assets SET edits=?2, edit_w=?3, edit_h=?4, edit_v=edit_v+1 WHERE id=?1",
            params![id, serde_json::to_string(&edits).map_err(err)?, w, h],
        )
        .map_err(err)?;
    }
    state.reload_index()?;
    lib.remove_edited(id);
    state.thumb_mem.remove_id(id);
    Ok(())
}

#[tauri::command]
pub async fn auto_edits(app: AppHandle, id: i64) -> Result<Edits, String> {
    let f = app.state::<AppState>().file(id)?;
    editable(&f)?;
    Ok(edit::auto(&crate::edit_source(&f.path)?))
}

// ---------------------------------------------------- esportare, copiare, trascinare

/// File da consegnare fuori dall'app: l'originale, o un JPEG se la foto è stata modificata.
pub fn deliverable(state: &AppState, lib: &Library, id: i64) -> Result<PathBuf, String> {
    let f = state.file(id)?;
    if f.cloud {
        return Err("Il file è solo su iCloud: va prima scaricato".into());
    }
    let Some(e) = &f.edits else { return Ok(f.path) };
    let stem = f.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    // cartella con l'id: due foto diverse possono avere lo stesso nome
    let out = lib.edited_dir(id).join(format!("e{}", f.edit_v)).join(format!("{stem}.jpg"));
    if !out.is_file() {
        let img = edit::render(&f.path, e, 0)?;
        let jpg = thumbs::encode_jpeg(&img, 95)?;
        std::fs::create_dir_all(out.parent().unwrap()).map_err(err)?;
        std::fs::write(&out, jpg).map_err(err)?;
    }
    Ok(out)
}

fn deliverables(state: &AppState, ids: &[i64]) -> Result<Vec<PathBuf>, String> {
    let lib = state.library()?;
    ids.iter().map(|id| deliverable(state, &lib, *id)).collect()
}

#[tauri::command]
pub async fn copy_files(app: AppHandle, ids: Vec<i64>) -> Result<(), String> {
    let state = app.state::<AppState>();
    let paths = deliverables(&state, &ids)?;
    let image = match ids[..] {
        [id] if state.file(id)?.kind == 0 => crate::edit_source(&paths[0]).ok(),
        _ => None,
    };
    files::copy_to_clipboard(&paths, image.as_ref())
}

#[tauri::command]
pub async fn drag_files(window: tauri::WebviewWindow, ids: Vec<i64>) -> Result<(), String> {
    let paths = deliverables(&window.state::<AppState>(), &ids)?;
    let hwnd = window.hwnd().map_err(err)?.0 as isize;
    let (tx, rx) = std::sync::mpsc::channel();
    window
        .run_on_main_thread(move || {
            let _ = tx.send(files::drag_out(hwnd, &paths));
        })
        .map_err(err)?;
    rx.recv().map_err(err)?
}

#[derive(Deserialize)]
pub struct ExportOptions {
    /// "original" = file com'è (con le modifiche, se ci sono), "jpeg" = converte le foto
    format: String,
    /// 1..100
    quality: u8,
    /// lato massimo in pixel, 0 = piena
    max: i32,
}

#[derive(Serialize, Clone)]
struct JobProgress {
    job: &'static str,
    done: usize,
    total: usize,
    /// file trovati finora, durante la lettura del telefono
    found: usize,
}

#[derive(Serialize)]
pub struct ExportResult {
    done: usize,
    errors: Vec<String>,
}

#[tauri::command]
pub async fn export_files(app: AppHandle, ids: Vec<i64>, dir: String, options: ExportOptions) -> Result<ExportResult, String> {
    let state = app.state::<AppState>();
    let lib = state.library()?;
    let dir = PathBuf::from(dir);
    if !dir.is_dir() {
        return Err("La cartella di destinazione non esiste".into());
    }
    if dir.starts_with(&lib.root) {
        return Err("Scegli una cartella fuori dalla libreria, altrimenti le copie ci finirebbero dentro".into());
    }
    let total = ids.len();
    let mut res = ExportResult { done: 0, errors: Vec::new() };
    for (i, id) in ids.iter().enumerate() {
        let _ = app.emit("job-progress", JobProgress { job: "export", done: i, total, found: 0 });
        match export_one(&state, &lib, *id, &dir, &options) {
            Ok(()) => res.done += 1,
            Err(e) => res.errors.push(e),
        }
    }
    let _ = app.emit("job-progress", JobProgress { job: "export", done: total, total: 0, found: 0 });
    Ok(res)
}

fn export_one(state: &AppState, lib: &Library, id: i64, dir: &Path, o: &ExportOptions) -> Result<(), String> {
    let f = state.file(id)?;
    let name = f.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let go = || -> Result<(), String> {
        if o.format == "jpeg" && f.kind == 0 && !f.cloud {
            let img = edit::render(&f.path, &f.edits.clone().unwrap_or_default(), o.max)?;
            let jpg = thumbs::encode_jpeg(&img, o.quality.clamp(1, 100))?;
            let stem = Path::new(&name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            return std::fs::write(files::unique_path(dir, &format!("{stem}.jpg")), jpg).map_err(err);
        }
        let src = deliverable(state, lib, id)?;
        let out = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        files::copy_unique(&src, dir, &out).map(|_| ())
    };
    go().map_err(|e| format!("{name}: {e}"))
}

// ------------------------------------------------------------------ importazione

#[tauri::command]
pub async fn import_sources() -> Vec<files::ImportSource> {
    files::import_sources()
}

/// `source` = dispositivo/unità da `import_sources`, oppure `paths` = file e cartelle scelti.
/// I file vengono copiati in `<libreria>/Importate/AAAA-MM-GG`, quelli già presenti saltati.
#[tauri::command]
pub async fn import_files(
    app: AppHandle,
    source: Option<files::ImportSource>,
    paths: Vec<String>,
) -> Result<files::ImportResult, String> {
    let state = app.state::<AppState>();
    let lib = state.library()?;
    let known: HashSet<(String, u64)> = {
        let conn = state.conn()?;
        let mut st = conn.prepare("SELECT name, size FROM assets").map_err(err)?;
        let rows = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?.to_lowercase(), r.get::<_, i64>(1)? as u64)))
            .map_err(err)?;
        rows.flatten().collect()
    };
    let known = |n: &str, s: u64| known.contains(&(n.to_string(), s));
    let progress = |done: usize, total: usize| {
        let _ = app.emit("job-progress", JobProgress { job: "import", done, total, found: 0 });
    };
    let reading = |done: usize, total: usize, found: usize| {
        let _ = app.emit("job-progress", JobProgress { job: "import-read", done, total, found });
    };
    let dest = lib.root.join("Importate").join(chrono::Local::now().format("%Y-%m-%d").to_string());
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).filter(|p| !p.starts_with(&lib.root)).collect();
    let res = match source {
        Some(s) if s.kind == "device" => files::import_device(&s.id, &dest, &known, &reading, &progress),
        Some(s) => files::import_paths(&[Path::new(&s.id).join("DCIM")], &dest, &known, &progress),
        None => files::import_paths(&paths, &dest, &known, &progress),
    };
    let _ = app.emit("job-progress", JobProgress { job: "import", done: 0, total: 0, found: 0 });
    let res = res?;
    if res.imported > 0 {
        start_scan(&app);
    }
    Ok(res)
}

/// File che si possono importare (per il filtro della finestra di scelta).
#[tauri::command]
pub fn media_extensions() -> Vec<&'static str> {
    let mut v: Vec<&str> = scan::PHOTO_EXT.iter().chain(scan::VIDEO_EXT).chain(scan::RAW_EXT).copied().collect();
    v.sort_unstable();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> (PathBuf, Connection) {
        let p = std::env::temp_dir().join(format!("foto-cmd-{}-{:?}.sqlite", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_file(&p);
        db::init(&p).unwrap();
        let c = db::open(&p).unwrap();
        for i in 1..=4 {
            c.execute(
                "INSERT INTO assets(id,path,name,ext,size,mtime,kind,taken) VALUES(?1,?2,?2,'jpg',1,0,0,0)",
                params![i, format!("{i}.jpg")],
            )
            .unwrap();
        }
        (p, c)
    }

    #[test]
    fn albums_and_folders() {
        let (_p, mut c) = library();
        c.execute_batch(
            "INSERT INTO albums(id,name,kind,parent,created) VALUES(1,'Viaggi',1,NULL,0),(2,'2024',1,1,0),(3,'Mare',0,2,0);",
        )
        .unwrap();
        add_items(&mut c, 3, &[2, 1, 2]).unwrap();
        let a = albums(&c).unwrap();
        assert_eq!(a.iter().find(|a| a.id == 3).unwrap().ids, [1, 2]);
        assert!(check_parent(&c, Some(1), Some(2)).is_err()); // dentro una sua sottocartella
        assert!(check_parent(&c, None, Some(3)).is_err()); // un album non è una cartella
        assert!(check_parent(&c, Some(3), Some(1)).is_ok());
        remove_album(&mut c, 2).unwrap();
        assert_eq!(albums(&c).unwrap().iter().find(|a| a.id == 3).unwrap().parent, Some(1));
    }

    #[test]
    fn purge_only_trashed_with_copies() {
        let (_p, mut c) = library();
        c.execute_batch("UPDATE assets SET dup=1, dup_of=1 WHERE id=2").unwrap();
        assert!(purge_targets(&c, &[1, 3]).unwrap().is_empty()); // niente è stato eliminato
        each(&mut c, "UPDATE assets SET trashed_at=?2 WHERE id=?1", &[1], &now()).unwrap();
        let ids: Vec<i64> = purge_targets(&c, &[1, 3]).unwrap().iter().map(|t| t.0).collect();
        assert_eq!(ids, [1, 2]);
        forget(&mut c, &ids).unwrap();
        let left: i64 = c.query_row("SELECT COUNT(*) FROM assets", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 2);
    }

    #[test]
    fn duplicates_merge_data() {
        let (_p, mut c) = library();
        c.execute_batch(
            "UPDATE assets SET favorite=1, title='Mare', keywords='estate,Sole' WHERE id=2;
             UPDATE assets SET keywords='sole' WHERE id=1;
             INSERT INTO album_items VALUES(9,2,0);",
        )
        .unwrap();
        merge_into(&mut c, 1, &[1, 2]).unwrap();
        let r: (bool, String, String, Option<i64>) = c
            .query_row("SELECT favorite,title,keywords,trashed_at FROM assets WHERE id=1", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .unwrap();
        assert_eq!(r, (true, "Mare".into(), "sole,estate".into(), None));
        let t: Option<i64> = c.query_row("SELECT trashed_at FROM assets WHERE id=2", [], |r| r.get(0)).unwrap();
        assert!(t.is_some());
        let n: i64 = c.query_row("SELECT COUNT(*) FROM album_items WHERE asset_id=1", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }
}
