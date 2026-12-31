//! Indice SQLite della libreria (vive in `<libreria>/.lumeteca/index.sqlite`).

use rusqlite::Connection;
use std::path::Path;

/// Connessione leggera, per i comandi: lo schema è già stato preparato da `init`.
pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.execute_batch("PRAGMA synchronous=NORMAL;")?;
    Ok(c)
}

/// Crea o aggiorna lo schema. Va chiamata una volta, all'apertura della libreria.
pub fn init(path: &Path) -> rusqlite::Result<()> {
    let c = open(path)?;
    c.execute_batch(
        "PRAGMA journal_mode=WAL;
         CREATE TABLE IF NOT EXISTS assets(
            id          INTEGER PRIMARY KEY,
            path        TEXT    NOT NULL UNIQUE,
            name        TEXT    NOT NULL,
            ext         TEXT    NOT NULL,
            size        INTEGER NOT NULL,
            mtime       INTEGER NOT NULL,
            kind        INTEGER NOT NULL,            -- 0 foto, 1 video
            taken       INTEGER NOT NULL,            -- ora locale dello scatto (secondi)
            width       INTEGER NOT NULL DEFAULT 0,
            height      INTEGER NOT NULL DEFAULT 0,
            orientation INTEGER NOT NULL DEFAULT 1,
            duration    REAL    NOT NULL DEFAULT 0,
            make TEXT, model TEXT, lens TEXT,
            focal REAL, focal35 INTEGER, fnumber REAL, exposure TEXT, iso INTEGER,
            lat REAL, lon REAL,
            cloud       INTEGER NOT NULL DEFAULT 0,  -- segnaposto iCloud non scaricato
            screenshot  INTEGER NOT NULL DEFAULT 0,
            favorite    INTEGER NOT NULL DEFAULT 0,
            hidden      INTEGER NOT NULL DEFAULT 0
         );
         CREATE INDEX IF NOT EXISTS idx_assets_taken ON assets(taken);
         CREATE TABLE IF NOT EXISTS persons(
            id   INTEGER PRIMARY KEY,
            name TEXT,                               -- NULL finché non gli dai un nome
            keep INTEGER NOT NULL DEFAULT 0          -- 1 = unita a mano, il raggruppamento non la tocca
         );
         -- AUTOINCREMENT: gli id dei volti non vengono riusati, i ritagli in cache restano validi
         CREATE TABLE IF NOT EXISTS faces(
            id        INTEGER PRIMARY KEY AUTOINCREMENT,
            asset_id  INTEGER NOT NULL,
            x REAL NOT NULL, y REAL NOT NULL, w REAL NOT NULL, h REAL NOT NULL,  -- 0..1 sull'immagine ruotata
            score     REAL NOT NULL,
            emb       BLOB NOT NULL,                 -- impronta SFace: 128 f32 little-endian
            person_id INTEGER,
            manual    INTEGER NOT NULL DEFAULT 0     -- 1 = persona scelta da te, 2 = non è questa persona
         );
         CREATE INDEX IF NOT EXISTS idx_faces_asset ON faces(asset_id);
         CREATE INDEX IF NOT EXISTS idx_faces_person ON faces(person_id);
         CREATE TABLE IF NOT EXISTS albums(
            id      INTEGER PRIMARY KEY AUTOINCREMENT,
            name    TEXT    NOT NULL,
            kind    INTEGER NOT NULL DEFAULT 0,      -- 0 album, 1 cartella, 2 album smart
            parent  INTEGER,                         -- cartella che lo contiene
            rules   TEXT,                            -- JSON delle regole (album smart)
            created INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS album_items(
            album_id INTEGER NOT NULL,
            asset_id INTEGER NOT NULL,
            added    INTEGER NOT NULL,
            PRIMARY KEY(album_id, asset_id)
         ) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS idx_album_items_asset ON album_items(asset_id);",
    )?;
    migrate(&c)
}

/// Versione dello schema (PRAGMA user_version).
const VERSION: i64 = 12;

fn migrate(c: &Connection) -> rusqlite::Result<()> {
    let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if v >= VERSION {
        return Ok(());
    }
    let has_src = c
        .prepare("SELECT 1 FROM pragma_table_info('assets') WHERE name='taken_src'")?
        .exists([])?;
    if !has_src {
        // 0 file, 1 EXIF, 2 video, 3 XMP, 4 nome file, 5 EXIF DateTime (modifica)
        c.execute("ALTER TABLE assets ADD COLUMN taken_src INTEGER NOT NULL DEFAULT 0", [])?;
    }
    let has_pano = c
        .prepare("SELECT 1 FROM pragma_table_info('assets') WHERE name='pano'")?
        .exists([])?;
    if !has_pano {
        c.execute("ALTER TABLE assets ADD COLUMN pano INTEGER NOT NULL DEFAULT 0", [])?;
    }

    // v4: nuovi tipi multimediali
    let new_columns = [
        "portrait",
        "long_exposure",
        "timelapse",
        "slow_motion",
        "cinematic",
        "burst",
        "screen_recording",
        "raw",
        "dual_camera",
    ];
    for col in new_columns {
        let has_col = c
            .prepare(&format!("SELECT 1 FROM pragma_table_info('assets') WHERE name='{col}'"))?
            .exists([])?;
        if !has_col {
            c.execute(&format!("ALTER TABLE assets ADD COLUMN {col} INTEGER NOT NULL DEFAULT 0"), [])?;
        }
    }

    if v < 3 {
        // v2 cambia il modo di ricavare la data, v3 aggiunge le panoramiche: rilegge i
        // metadati di tutti i file al prossimo avvio (mtime = -1), senza buttare le miniature.
        c.execute("UPDATE assets SET mtime = -1", [])?;
    }
    if v < 4 {
        // v4: rilegge i metadati per i nuovi campi
        // anche i video hanno flags sbagliati (slow_motion, timelapse) da fps audio,
        // quindi resettiamo tutti i video.
        c.execute("UPDATE assets SET mtime = -1 WHERE kind = 1", [])?;
    }
    if v < 5 {
        // v5: corretti larghezza/altezza dei video (offset del box tkhd), fps calcolati solo
        // sulla traccia video (i flag time-lapse salvati prima venivano dalle tracce `meta`),
        // ritratti (CustomRendered 7/8), soglia slow motion, niente euristiche sul MakerNote.
        // Rilegge i metadati di tutti i file senza buttare le miniature.
        c.execute("UPDATE assets SET mtime = -1", [])?;
    }
    if v < 6 {
        // v6: gli fps sommavano le durate dei campioni invece del loro numero (box stts),
        // quindi molti video normali risultavano time-lapse. Rilegge solo i video.
        c.execute("UPDATE assets SET mtime = -1 WHERE kind = 1", [])?;
    }
    let has_dup = c
        .prepare("SELECT 1 FROM pragma_table_info('assets') WHERE name='dup'")?
        .exists([])?;
    if !has_dup {
        // 1 = copia identica di un altro file ("IMG_1234(1).HEIC"), non mostrata nella griglia
        c.execute("ALTER TABLE assets ADD COLUMN dup INTEGER NOT NULL DEFAULT 0", [])?;
    }
    if v < 7 {
        // v7: screenshot riconosciuti dalla risoluzione dello schermo (non più ogni PNG),
        // sequenze dal MakerNote Apple, obiettivo/cinema/modalità dai metadati delle tracce
        // video. Rilegge i metadati di tutti i file senza buttare le miniature.
        c.execute("UPDATE assets SET mtime = -1", [])?;
    }
    let has_faces_v = c
        .prepare("SELECT 1 FROM pragma_table_info('assets') WHERE name='faces_v'")?
        .exists([])?;
    if !has_faces_v {
        // v8: versione dell'analisi dei volti fatta sul file (0 = da analizzare)
        c.execute("ALTER TABLE assets ADD COLUMN faces_v INTEGER NOT NULL DEFAULT 0", [])?;
    }
    let has_keep = c
        .prepare("SELECT 1 FROM pragma_table_info('persons') WHERE name='keep'")?
        .exists([])?;
    if !has_keep {
        // v10: le persone senza nome si raggruppano da capo a ogni giro, tranne quelle
        // unite a mano
        c.execute("ALTER TABLE persons ADD COLUMN keep INTEGER NOT NULL DEFAULT 0", [])?;
    }
    let has_manual = c
        .prepare("SELECT 1 FROM pragma_table_info('faces') WHERE name='manual'")?
        .exists([])?;
    if !has_manual {
        // v11: correzioni a mano sui singoli volti
        c.execute("ALTER TABLE faces ADD COLUMN manual INTEGER NOT NULL DEFAULT 0", [])?;
    }
    // v12: cestino, testi, modifiche, copie, impronta visiva e testo letto nelle foto
    for (col, def) in [
        ("trashed_at", "INTEGER"),                   // istante UNIX dell'eliminazione, NULL = non eliminata
        ("title", "TEXT"),
        ("caption", "TEXT"),
        ("keywords", "TEXT"),                        // separate da virgola
        ("edits", "TEXT"),                           // JSON di `edit::Edits`, NULL = originale
        ("edit_v", "INTEGER NOT NULL DEFAULT 0"),    // cresce a ogni modifica (cache)
        ("edit_w", "INTEGER"),
        ("edit_h", "INTEGER"),
        ("dup_of", "INTEGER"),                       // id dell'originale quando dup = 1
        ("analysis_v", "INTEGER NOT NULL DEFAULT 0"),
        ("phash", "BLOB"),                           // impronta visiva, 16 byte
        ("ocr", "TEXT"),                             // testo riconosciuto nella foto
    ] {
        let has = c
            .prepare(&format!("SELECT 1 FROM pragma_table_info('assets') WHERE name='{col}'"))?
            .exists([])?;
        if !has {
            c.execute(&format!("ALTER TABLE assets ADD COLUMN {col} {def}"), [])?;
        }
    }
    if v < 12 {
        // larghezza e altezza scambiate negli HEIC verticali: rilegge i loro metadati
        c.execute("UPDATE assets SET mtime = -1 WHERE LOWER(ext) IN ('heic','heif') AND orientation > 1", [])?;
    }
    c.execute_batch(&format!("PRAGMA user_version = {VERSION}"))
}
