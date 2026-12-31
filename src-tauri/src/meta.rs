//! Estrazione metadati: EXIF per le foto, box QuickTime/MP4 per i video.
//!
//! Tutte le date sono salvate come "ora locale dello scatto" codificata in
//! secondi come se fosse UTC: è quello che serve per raggruppare per giorno e
//! mostrare l'orario così come lo vedeva chi ha scattato (come fa Foto).

use chrono::{Local, NaiveDateTime, TimeZone};
use exif::{In, Tag, Value};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Default, Debug, Clone)]
pub struct Meta {
    pub taken: Option<i64>,
    pub width: u32,
    pub height: u32,
    pub orientation: u16,
    pub duration: f64,
    pub make: Option<String>,
    pub model: Option<String>,
    pub lens: Option<String>,
    pub focal: Option<f64>,
    pub focal35: Option<u32>,
    pub fnumber: Option<f64>,
    pub exposure: Option<String>,
    pub iso: Option<u32>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub screenshot: bool,
    /// foto scattata in modalità Panoramica (EXIF CustomRendered = 6, scritto da iOS)
    pub pano: bool,
    /// ritratto (iOS scrive PortraitMode = 1 in EXIF)
    pub portrait: bool,
    /// lunga esposizione (iOS scrive LivePhotoLongExposure = 1)
    pub long_exposure: bool,
    /// time-lapse (video con fps basso o flag specifico)
    pub timelapse: bool,
    /// slow motion (video con fps alto, es. 120/240fps)
    pub slow_motion: bool,
    /// cinema / cinematic mode (iOS 13+ video con profondità)
    pub cinematic: bool,
    /// sequenza / burst (stesso timestamp o nome sequenziale)
    pub burst: bool,
    /// registrazione schermo (nome file o metadati specifici)
    pub screen_recording: bool,
    /// RAW (estensione o flag EXIF)
    pub raw: bool,
    /// acquisizione doppia (dual camera, es. iPhone 11+)
    pub dual_camera: bool,
    /// da dove viene `taken` (vedi le costanti `SRC_*`)
    pub taken_src: u8,
    /// EXIF DateTime, usato solo come ripiego
    pub exif_modified: Option<i64>,
}

/// Fonti della data di scatto, in ordine di affidabilità.
pub const SRC_FILE: u8 = 0; // data di modifica del file (ultima risorsa)
pub const SRC_EXIF: u8 = 1; // EXIF DateTimeOriginal / DateTimeDigitized
pub const SRC_VIDEO: u8 = 2; // metadati QuickTime del video
pub const SRC_XMP: u8 = 3; // XMP (DateCreated / CreateDate / DateTimeOriginal)
pub const SRC_NAME: u8 = 4; // data scritta nel nome del file
pub const SRC_EXIF_MODIFIED: u8 = 5; // EXIF DateTime: data di modifica scritta dall'app
pub const SRC_MANUAL: u8 = 6; // impostata a mano dall'utente nell'app (solo nell'indice)

/// Converte un istante UTC (unix) nell'ora locale di questo PC, codificata come wall-clock.
pub fn unix_to_wall(unix: i64) -> Option<i64> {
    Local
        .timestamp_opt(unix, 0)
        .single()
        .map(|d| d.naive_local().and_utc().timestamp())
}

fn wall_from_str(s: &str, fmt: &str) -> Option<i64> {
    let s = s.trim().trim_matches('\0');
    let head = s.get(..19)?;
    NaiveDateTime::parse_from_str(head, fmt)
        .ok()
        .map(|d| d.and_utc().timestamp())
        .filter(|&t| plausible(t))
}

/// Scarta date vuote o assurde ("0000:00:00", 1970, anni nel futuro).
fn plausible(wall: i64) -> bool {
    const Y1900: i64 = -2_208_988_800;
    let limit = chrono::Utc::now().timestamp() + 2 * 86_400;
    wall > Y1900 && wall < limit && wall != 0
}

fn exif_date(s: &str) -> Option<i64> {
    wall_from_str(s, "%Y:%m:%d %H:%M:%S")
}

fn wall(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> Option<i64> {
    chrono::NaiveDate::from_ymd_opt(y, mo, d)?
        .and_hms_opt(h, mi, s)
        .map(|dt| dt.and_utc().timestamp())
        .filter(|&t| plausible(t))
}

// ------------------------------------------------------------------- XMP

/// Data dal pacchetto XMP (Apple, Photoshop, Lightroom e molte app la scrivono qui
/// quando manca l'EXIF). Legge solo il primo MB del file.
fn xmp_date(path: &Path) -> Option<i64> {
    let mut buf = Vec::with_capacity(1 << 20);
    File::open(path).ok()?.take(1 << 20).read_to_end(&mut buf).ok()?;
    let start = find(&buf, b"<x:xmpmeta")?;
    let end = find(&buf[start..], b"</x:xmpmeta>").map_or(buf.len(), |e| start + e);
    let xmp = String::from_utf8_lossy(&buf[start..end]);
    for key in ["exif:DateTimeOriginal", "photoshop:DateCreated", "xmp:CreateDate", "exif:DateTimeDigitized"] {
        if let Some(t) = xmp_value(&xmp, key).and_then(|v| iso_date(&v)) {
            return Some(t);
        }
    }
    None
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Valore di una proprietà XMP scritta come attributo (`k="v"`) o come elemento (`<k>v</k>`).
fn xmp_value(xmp: &str, key: &str) -> Option<String> {
    let mut from = 0;
    while let Some(i) = xmp[from..].find(key) {
        let rest = &xmp[from + i + key.len()..];
        let rest_t = rest.trim_start();
        if let Some(r) = rest_t.strip_prefix('=') {
            let r = r.trim_start();
            let q = r.chars().next()?;
            if q == '"' || q == '\'' {
                return r[1..].split(q).next().map(str::to_string);
            }
        } else if let Some(r) = rest.strip_prefix('>') {
            return r.split('<').next().map(str::to_string);
        }
        from += i + key.len();
    }
    None
}

/// "2017-02-13T09:23:05+01:00" → ora locale dello scatto (il fuso viene ignorato,
/// come per l'EXIF). Accetta anche solo data o data e ore:minuti.
fn iso_date(s: &str) -> Option<i64> {
    let s = s.trim();
    let n = |a: usize, b: usize| s.get(a..b).and_then(|x| x.parse::<u32>().ok());
    let (y, mo, d) = (n(0, 4)? as i32, n(5, 7)?, n(8, 10)?);
    let (h, mi, sec) = match (n(11, 13), n(14, 16)) {
        (Some(h), Some(mi)) => (h, mi, n(17, 19).unwrap_or(0)),
        _ => (12, 0, 0),
    };
    wall(y, mo, d, h, mi, sec)
}

// ------------------------------------------------------------- nome del file

/// Data scritta nel nome del file, per le immagini senza metadati:
/// `IMG_20230105_143012.jpg`, `PXL_20230105_143012345.jpg`, `Screenshot_20230105-143012.png`,
/// `WhatsApp Image 2023-01-05 at 14.30.12.jpeg`, `IMG-20230105-WA0001.jpg`,
/// `1486974348199.jpeg` (millisecondi Unix, tipico di Telegram/Instagram e app web).
pub fn name_date(name: &str) -> Option<i64> {
    let stem = Path::new(name).file_stem()?.to_string_lossy();
    let b = stem.as_bytes();

    // nome composto solo da un timestamp Unix in millisecondi (13 cifre) o secondi (10 cifre)
    if b.iter().all(u8::is_ascii_digit) && (b.len() == 13 || b.len() == 10) {
        let v: i64 = stem.parse().ok()?;
        let secs = if b.len() == 13 { v / 1000 } else { v };
        // dal 2005 in poi: evita di scambiare numeri progressivi per date
        if secs > 1_104_537_600 {
            return unix_to_wall(secs).filter(|&t| plausible(t));
        }
    }

    let digit = |i: usize| b.get(i).filter(|c| c.is_ascii_digit()).map(|c| (c - b'0') as u32);
    let num = |i: usize, len: usize| -> Option<u32> {
        (0..len).try_fold(0u32, |acc, k| Some(acc * 10 + digit(i + k)?))
    };
    let is_sep = |i: usize| matches!(b.get(i), Some(b'-' | b'_' | b'.' | b' '));

    for i in 0..b.len() {
        // l'anno deve iniziare un gruppo di cifre (non la coda di un numero più lungo)
        if i > 0 && b[i - 1].is_ascii_digit() {
            continue;
        }
        let Some(y) = num(i, 4).filter(|y| (1990..=2100).contains(y)) else { continue };
        let mut p = i + 4;
        let sep = is_sep(p);
        if sep {
            p += 1;
        }
        let Some(mo) = num(p, 2).filter(|m| (1..=12).contains(m)) else { continue };
        p += 2;
        if sep {
            if !is_sep(p) {
                continue;
            }
            p += 1;
        }
        let Some(d) = num(p, 2).filter(|d| (1..=31).contains(d)) else { continue };
        p += 2;
        if digit(p).is_some() && !sep {
            // "20230105" seguito da altre cifre senza separatore: non è una data
            continue;
        }

        // ora opzionale: separatori, eventualmente " at " / " alle " / "T"
        let mut q = p;
        while q < b.len() && !b[q].is_ascii_digit() && q - p <= 7 {
            q += 1;
        }
        let time = (|| {
            let h = num(q, 2).filter(|h| *h < 24)?;
            let mut r = q + 2;
            let tsep = is_sep(r) || b.get(r) == Some(&b':');
            if tsep {
                r += 1;
            }
            let mi = num(r, 2).filter(|m| *m < 60)?;
            r += 2;
            if tsep && (is_sep(r) || b.get(r) == Some(&b':')) {
                r += 1;
            }
            let s = num(r, 2).filter(|s| *s < 60).unwrap_or(0);
            Some((h, mi, s))
        })();
        // tra data e ora ammettiamo solo separatori e "T" / "at" / "alle"
        // (così in `IMG-20230105-WA0001` il numero progressivo non diventa un orario)
        let gap = String::from_utf8_lossy(&b[p..q]).to_ascii_lowercase();
        let word = gap.trim_matches(|c: char| matches!(c, '-' | '_' | '.' | ' '));
        let gap_ok = q > p && matches!(word, "" | "t" | "at" | "alle");
        let (h, mi, s) = if gap_ok { time.unwrap_or((12, 0, 0)) } else { (12, 0, 0) };
        if let Some(t) = wall(y as i32, mo, d, h, mi, s) {
            return Some(t);
        }
    }
    None
}

// ---------------------------------------------------------------- foto / EXIF

pub fn image_meta(path: &Path) -> Meta {
    let mut m = Meta {
        orientation: 1,
        ..Default::default()
    };
    if let Ok(sz) = imagesize::size(path) {
        m.width = sz.width as u32;
        m.height = sz.height as u32;
    }
    if let Ok(f) = File::open(path) {
        let mut r = BufReader::new(f);
        if let Ok(ex) = exif::Reader::new().read_from_container(&mut r) {
            fill_exif(&ex, &mut m);
        }
    }
    if m.taken.is_none() {
        if let Some(t) = xmp_date(path) {
            m.taken = Some(t);
            m.taken_src = SRC_XMP;
        }
    }
    // negli HEIC la rotazione sta di solito nel contenitore e `imagesize` ne tiene già conto:
    // scambiare anche per l'EXIF rimetterebbe le verticali in orizzontale
    let turned = if is_heif(path) { crate::wic::heif_orientation(path) } else { m.orientation };
    if matches!(turned, 5..=8) {
        std::mem::swap(&mut m.width, &mut m.height);
    }
    m
}

pub fn is_heif(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("heic") || e.eq_ignore_ascii_case("heif"))
}

fn ascii(ex: &exif::Exif, tag: Tag) -> Option<String> {
    let f = ex.get_field(tag, In::PRIMARY)?;
    if let Value::Ascii(ref v) = f.value {
        let s = v
            .iter()
            .map(|b| String::from_utf8_lossy(b).trim_matches('\0').trim().to_string())
            .collect::<Vec<_>>()
            .join(" ");
        let s = s.trim().to_string();
        (!s.is_empty()).then_some(s)
    } else {
        None
    }
}

fn rational(ex: &exif::Exif, tag: Tag) -> Option<f64> {
    let f = ex.get_field(tag, In::PRIMARY)?;
    match f.value {
        Value::Rational(ref v) if !v.is_empty() && v[0].denom != 0 => Some(v[0].to_f64()),
        Value::SRational(ref v) if !v.is_empty() && v[0].denom != 0 => Some(v[0].to_f64()),
        _ => None,
    }
}

fn uint(ex: &exif::Exif, tag: Tag) -> Option<u32> {
    ex.get_field(tag, In::PRIMARY)?.value.get_uint(0)
}

fn gps_coord(ex: &exif::Exif, tag: Tag, ref_tag: Tag) -> Option<f64> {
    let f = ex.get_field(tag, In::PRIMARY)?;
    let v = match f.value {
        Value::Rational(ref v) if v.len() >= 3 => v,
        _ => return None,
    };
    if v.iter().any(|r| r.denom == 0) {
        return None;
    }
    let mut deg = v[0].to_f64() + v[1].to_f64() / 60.0 + v[2].to_f64() / 3600.0;
    if let Some(r) = ascii(ex, ref_tag) {
        if r.starts_with('S') || r.starts_with('W') {
            deg = -deg;
        }
    }
    (deg.is_finite() && deg != 0.0).then_some(deg)
}

fn fill_exif(ex: &exif::Exif, m: &mut Meta) {
    // DateTime (0x0132) è la data dell'ultima modifica scritta da un'app di editing:
    // la teniamo da parte e la usiamo solo se non c'è niente di meglio.
    for tag in [Tag::DateTimeOriginal, Tag::DateTimeDigitized] {
        if let Some(t) = ascii(ex, tag).and_then(|s| exif_date(&s)) {
            m.taken = Some(t);
            m.taken_src = SRC_EXIF;
            break;
        }
    }
    m.exif_modified = ascii(ex, Tag::DateTime).and_then(|s| exif_date(&s));
    if let Some(o) = uint(ex, Tag::Orientation) {
        if (1..=8).contains(&o) {
            m.orientation = o as u16;
        }
    }
    if m.width == 0 {
        m.width = uint(ex, Tag::PixelXDimension).unwrap_or(0);
        m.height = uint(ex, Tag::PixelYDimension).unwrap_or(0);
    }
    m.make = ascii(ex, Tag::Make);
    m.model = ascii(ex, Tag::Model);
    m.lens = ascii(ex, Tag::LensModel);
    m.focal = rational(ex, Tag::FocalLength);
    m.focal35 = uint(ex, Tag::FocalLengthIn35mmFilm);
    m.fnumber = rational(ex, Tag::FNumber);
    m.iso = uint(ex, Tag::PhotographicSensitivity);
    m.exposure = rational(ex, Tag::ExposureTime).map(|v| {
        if v > 0.0 && v < 1.0 {
            format!("1/{}", (1.0 / v).round() as u64)
        } else {
            format!("{}", (v * 10.0).round() / 10.0)
        }
    });
    m.lat = gps_coord(ex, Tag::GPSLatitude, Tag::GPSLatitudeRef);
    m.lon = gps_coord(ex, Tag::GPSLongitude, Tag::GPSLongitudeRef);
    m.pano = uint(ex, Tag::CustomRendered) == Some(6);

    // Ritratto: iOS scrive CustomRendered = 8 (Ritratto) o 7 (Ritratto HDR).
    m.portrait = matches!(uint(ex, Tag::CustomRendered), Some(7 | 8));

    // Sequenza: il MakerNote Apple ha un BurstUUID (tag 0x000b) nelle foto scattate a raffica.
    // Lunga esposizione e acquisizione doppia non lasciano traccia nel file originale
    // (la lunga esposizione è una modifica salvata da Foto). RAW: dall'estensione (scan.rs).
    if let Some(f) = ex.get_field(Tag::MakerNote, In::PRIMARY) {
        if let Value::Undefined(ref b, _) = f.value {
            m.burst = apple_makernote_has(b, 0x000b);
        }
    }

    if let Some(f) = ex.get_field(Tag::UserComment, In::PRIMARY) {
        if let Value::Undefined(ref b, _) = f.value {
            if String::from_utf8_lossy(b).contains("Screenshot") {
                m.screenshot = true;
            }
        }
    }
}

/// Il MakerNote Apple è "Apple iOS\0", versione (2 byte), ordine dei byte ("MM"/"II"),
/// poi una IFD TIFF con offset relativi all'inizio del MakerNote.
fn apple_makernote_has(mn: &[u8], tag: u16) -> bool {
    if !mn.starts_with(b"Apple iOS\0") || mn.len() < 16 {
        return false;
    }
    let le = &mn[12..14] == b"II";
    let u16_at = |o: usize| {
        mn.get(o..o + 2).map(|s| {
            let a = [s[0], s[1]];
            if le { u16::from_le_bytes(a) } else { u16::from_be_bytes(a) }
        })
    };
    let Some(count) = u16_at(14) else { return false };
    (0..count as usize).any(|i| u16_at(16 + i * 12) == Some(tag))
}

// ------------------------------------------------------------ video / QuickTime

pub fn video_meta(path: &Path) -> Meta {
    let mut m = Meta {
        orientation: 1,
        ..Default::default()
    };
    if let Some(moov) = read_moov(path) {
        parse_moov(&moov, &mut m);
    }
    m
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).map(|s| u32::from_be_bytes(s.try_into().unwrap()))
}
fn be64(b: &[u8], at: usize) -> Option<u64> {
    b.get(at..at + 8).map(|s| u64::from_be_bytes(s.try_into().unwrap()))
}

/// Legge solo il box `moov` (pochi KB/MB) senza caricare il video.
fn read_moov(path: &Path) -> Option<Vec<u8>> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let mut pos = 0u64;
    while pos + 8 <= len {
        f.seek(SeekFrom::Start(pos)).ok()?;
        let mut h = [0u8; 16];
        f.read_exact(&mut h[..8]).ok()?;
        let mut size = u32::from_be_bytes(h[0..4].try_into().unwrap()) as u64;
        let mut hdr = 8u64;
        if size == 1 {
            f.read_exact(&mut h[8..16]).ok()?;
            size = u64::from_be_bytes(h[8..16].try_into().unwrap());
            hdr = 16;
        } else if size == 0 {
            size = len - pos;
        }
        if size < hdr {
            return None;
        }
        if &h[4..8] == b"moov" {
            if size > 256 * 1024 * 1024 {
                return None;
            }
            let mut buf = vec![0u8; (size - hdr) as usize];
            f.read_exact(&mut buf).ok()?;
            return Some(buf);
        }
        pos += size;
    }
    None
}

/// Elenca i box figli contenuti in `data`.
fn children(data: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos + 8 <= data.len() {
        let size32 = be32(data, pos).unwrap() as usize;
        let typ: [u8; 4] = data[pos + 4..pos + 8].try_into().unwrap();
        let (size, hdr) = match size32 {
            1 => match be64(data, pos + 8) {
                Some(s) => (s as usize, 16),
                None => break,
            },
            0 => (data.len() - pos, 8),
            s => (s, 8),
        };
        if size < hdr || pos + size > data.len() {
            break;
        }
        out.push((typ, &data[pos + hdr..pos + size]));
        pos += size;
    }
    out
}

fn parse_iso6709(s: &str) -> Option<(f64, f64)> {
    let s = s.trim().trim_end_matches('/');
    let idx: Vec<usize> = s
        .char_indices()
        .filter(|(_, c)| *c == '+' || *c == '-')
        .map(|(i, _)| i)
        .collect();
    if idx.len() < 2 {
        return None;
    }
    let lat: f64 = s[idx[0]..idx[1]].parse().ok()?;
    let end = idx.get(2).copied().unwrap_or(s.len());
    let lon: f64 = s[idx[1]..end].parse().ok()?;
    (lat != 0.0 || lon != 0.0).then_some((lat, lon))
}

fn parse_moov(moov: &[u8], m: &mut Meta) {
    let mut mvhd_unix: Option<i64> = None;
    let mut apple_date: Option<i64> = None;
    let mut fps: Option<f64> = None;
    for (typ, body) in children(moov) {
        match &typ {
            b"mvhd" => {
                let v = body.first().copied().unwrap_or(0);
                let (created, scale, dur) = if v == 1 {
                    (be64(body, 4), be32(body, 20), be64(body, 24))
                } else {
                    (
                        be32(body, 4).map(u64::from),
                        be32(body, 12),
                        be32(body, 16).map(u64::from),
                    )
                };
                if let Some(c) = created.filter(|c| *c > 2_082_844_800) {
                    mvhd_unix = Some(c as i64 - 2_082_844_800);
                }
                if let (Some(s), Some(d)) = (scale, dur) {
                    if s > 0 {
                        m.duration = d as f64 / s as f64;
                    }
                }
            }
            b"trak" => {
                for (t, tb) in children(body) {
                    if &t == b"tkhd" && m.width == 0 {
                        // ISO 14496-12: dopo version/flags vengono 20 byte (v0) o 32 (v1) di
                        // tempi/ID/durata, poi 16 byte di reserved/layer/group/volume:
                        // la matrice inizia a 40 (v0) o 52 (v1), larghezza e altezza seguono.
                        let matrix = if tb.first() == Some(&1) { 52 } else { 40 };
                        let a = be32(tb, matrix).map(|x| x as i32);
                        let w = be32(tb, matrix + 36).map(|x| x >> 16).unwrap_or(0);
                        let h = be32(tb, matrix + 40).map(|x| x >> 16).unwrap_or(0);
                        if w > 0 && h > 0 {
                            m.width = w;
                            m.height = h;
                            // matrice con a == 0 → rotazione di 90°/270° (video verticali iPhone)
                            if a == Some(0) {
                                std::mem::swap(&mut m.width, &mut m.height);
                            }
                        }
                    }
                    // Le tracce hanno un loro `meta`: qui iOS scrive obiettivo
                    // (camera.lens_model) e modalità di ripresa (photos.captureMode).
                    if &t == b"meta" {
                        parse_qt_meta(tb, m, &mut apple_date);
                    }
                    if &t == b"mdia" {
                        // calcola il fps solo dalla traccia video: le tracce audio hanno
                        // un campione al secondo (44100/48000) e farebbero classificare
                        // ogni video con audio come slow-motion.
                        if is_video_track(tb) {
                            if let Some(f) = video_fps(tb) {
                                fps = Some(f);
                            }
                        }
                    }
                }
            }
            b"meta" => parse_qt_meta(body, m, &mut apple_date),
            b"udta" => {
                for (t, ub) in children(body) {
                    if &t == b"\xA9xyz" && ub.len() > 4 && m.lat.is_none() {
                        if let Some((la, lo)) = parse_iso6709(&String::from_utf8_lossy(&ub[4..])) {
                            m.lat = Some(la);
                            m.lon = Some(lo);
                        }
                    }
                    if &t == b"meta" {
                        parse_qt_meta(body_after_fullbox(ub), m, &mut apple_date);
                    }
                }
            }
            _ => {}
        }
    }
    // Slow motion: fps alto (120/240 fps). I normali video a 60 fps non lo sono.
    // Time-lapse: fps basso (es. 1-10 fps)
    if let Some(f) = fps {
        if f >= 100.0 {
            m.slow_motion = true;
        } else if f <= 10.0 {
            m.timelapse = true;
        }
    }
    m.taken = apple_date.or_else(|| mvhd_unix.and_then(unix_to_wall));
    if m.taken.is_some() {
        m.taken_src = SRC_VIDEO;
    }
}

/// Calcola il fps del video dalla traccia `mdia`: mdhd (timescale + durata) e stts.
fn video_fps(mdia: &[u8]) -> Option<f64> {
    let mut timescale: Option<u32> = None;
    let mut duration: Option<u64> = None;
    let mut samples: Option<u64> = None;
    for (typ, body) in children(mdia) {
        match &typ {
            b"mdhd" => {
                let v = body.first().copied().unwrap_or(0);
                let (ts, dur) = if v == 1 {
                    (be32(body, 20), be64(body, 24))
                } else {
                    (be32(body, 12), be32(body, 16).map(u64::from))
                };
                timescale = ts;
                duration = dur;
            }
            b"minf" => {
                for (t, mb) in children(body) {
                    if &t == b"stbl" {
                        for (st, sb) in children(mb) {
                            if &st == b"stts" {
                                // stts ha più entry (una per gruppo di campioni con la stessa
                                // durata): sommiamo i count, non leggiamo solo il primo.
                                // Ogni entry è (sample_count, sample_delta), dopo 8 byte di
                                // version/flags + entry_count.
                                let hdr = 8;
                                let n = be32(sb, 4).unwrap_or(0) as usize;
                                let mut count = 0u64;
                                let mut pos = hdr;
                                for _ in 0..n {
                                    if pos + 8 > sb.len() { break; }
                                    count += be32(sb, pos).unwrap_or(0) as u64;
                                    pos += 8;
                                }
                                samples = Some(count);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let ts = timescale? as f64;
    let dur = duration? as f64;
    let s = samples? as f64;
    if ts > 0.0 && dur > 0.0 && s > 0.0 {
        Some(s * ts / dur)
    } else {
        None
    }
}

/// Una traccia è video se il suo `hdlr` (dentro `minf`) ha handler_type == "vide".
/// Le tracce audio ("soun") hanno un campione al secondo alto e non devono contare.
fn is_video_track(mdia: &[u8]) -> bool {
    for (t, body) in children(mdia) {
        if &t == b"hdlr" && body.len() >= 12 {
            return &body[8..12] == b"vide";
        }
        if &t == b"minf" {
            for (ht, hb) in children(body) {
                if &ht == b"hdlr" && hb.len() >= 12 {
                    return &hb[8..12] == b"vide";
                }
            }
        }
    }
    false
}

fn body_after_fullbox(b: &[u8]) -> &[u8] {
    if b.get(4..8) == Some(b"hdlr") || b.len() < 4 {
        b
    } else {
        &b[4..]
    }
}

fn parse_qt_meta(body: &[u8], m: &mut Meta, apple_date: &mut Option<i64>) {
    let body = body_after_fullbox(body);
    let kids = children(body);
    let mut keys: Vec<String> = Vec::new();
    for (t, kb) in &kids {
        if t == b"keys" {
            let count = be32(kb, 4).unwrap_or(0) as usize;
            let mut pos = 8;
            for _ in 0..count {
                let Some(sz) = be32(kb, pos).map(|s| s as usize) else { break };
                if sz < 8 || pos + sz > kb.len() {
                    break;
                }
                keys.push(String::from_utf8_lossy(&kb[pos + 8..pos + sz]).to_string());
                pos += sz;
            }
        }
    }
    for (t, ib) in &kids {
        if t != b"ilst" {
            continue;
        }
        for (it, item) in children(ib) {
            let idx = u32::from_be_bytes(it) as usize;
            let Some(key) = idx.checked_sub(1).and_then(|i| keys.get(i)) else { continue };
            for (dt, data) in children(item) {
                if &dt != b"data" || data.len() < 8 {
                    continue;
                }
                let val = String::from_utf8_lossy(&data[8..]).to_string();
                match key.as_str() {
                    "com.apple.quicktime.creationdate" => {
                        if let Some(t) = wall_from_str(&val, "%Y-%m-%dT%H:%M:%S") {
                            *apple_date = Some(t);
                        }
                    }
                    "com.apple.quicktime.location.ISO6709" => {
                        if let Some((la, lo)) = parse_iso6709(&val) {
                            m.lat = Some(la);
                            m.lon = Some(lo);
                        }
                    }
                    "com.apple.quicktime.make" => m.make = Some(val.trim().to_string()),
                    "com.apple.quicktime.model" => m.model = Some(val.trim().to_string()),
                    // "iPhone 13 front camera 2.71mm f/2.4": serve per i selfie
                    "com.apple.quicktime.camera.lens_model" => {
                        m.lens = Some(val.trim_end_matches('\0').trim().to_string())
                    }
                    // Modalità Cinema: chiave presente (valore binario) solo in quei video
                    "com.apple.quicktime.cinematic-video" => m.cinematic = true,
                    // Modalità scelta nella fotocamera, es. "Time-lapse"
                    "com.apple.photos.captureMode" => {
                        let v = val.to_lowercase();
                        if v.contains("time-lapse") || v.contains("timelapse") {
                            m.timelapse = true;
                        } else if v.contains("slo") {
                            m.slow_motion = true;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makernote_burst_tag() {
        let mut mn = b"Apple iOS\0\x00\x01MM".to_vec();
        mn.extend_from_slice(&2u16.to_be_bytes());
        for tag in [0x0001u16, 0x000b] {
            mn.extend_from_slice(&tag.to_be_bytes());
            mn.extend_from_slice(&[0; 10]);
        }
        assert!(apple_makernote_has(&mn, 0x000b));
        assert!(!apple_makernote_has(&mn, 0x0011));
        assert!(!apple_makernote_has(b"Nikon\0", 0x000b));
    }

    fn fmt(t: Option<i64>) -> String {
        t.and_then(|t| chrono::DateTime::from_timestamp(t, 0))
            .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_else(|| "-".into())
    }

    #[test]
    fn date_from_name() {
        assert_eq!(fmt(name_date("IMG_20230105_143012.jpg")), "2023-01-05 14:30:12");
        assert_eq!(fmt(name_date("PXL_20230105_143012345.jpg")), "2023-01-05 14:30:12");
        assert_eq!(fmt(name_date("Screenshot_20230105-143012.png")), "2023-01-05 14:30:12");
        assert_eq!(fmt(name_date("WhatsApp Image 2023-01-05 at 14.30.12.jpeg")), "2023-01-05 14:30:12");
        assert_eq!(fmt(name_date("Schermata 2023-01-05 alle 14.30.12.png")), "2023-01-05 14:30:12");
        assert_eq!(fmt(name_date("IMG-20230105-WA0001.jpg")), "2023-01-05 12:00:00");
        assert_eq!(fmt(name_date("2023-01-05.jpg")), "2023-01-05 12:00:00");
        // nomi senza data
        assert_eq!(fmt(name_date("IMG_0417.JPG")), "-");
        assert_eq!(fmt(name_date("0A5409E0-D4E2-4B2D-94D4-B406CAF3AFD0.jpg")), "-");
        assert_eq!(fmt(name_date("82e507f5-238d-465b-a9af-791c4a493459.jpg")), "-");
        assert_eq!(fmt(name_date("IMG_20231399_000000.jpg")), "-");
        // timestamp Unix in millisecondi: verifichiamo solo il giorno (dipende dal fuso del PC)
        assert!(fmt(name_date("1486974348199.jpeg")).starts_with("2017-02-1"));
    }

    /// Box `name` con il suo contenuto.
    fn mp4_box(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut b = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        b.extend_from_slice(name);
        b.extend_from_slice(body);
        b
    }

    /// `tkhd` versione 0 con matrice di identità (a=1) o ruotata di 90° (a=0).
    fn tkhd_v0(w: u32, h: u32, rotated: bool) -> Vec<u8> {
        let mut t = vec![0u8; 84];
        let a: u32 = if rotated { 0 } else { 0x0001_0000 };
        t[40..44].copy_from_slice(&a.to_be_bytes());
        t[76..80].copy_from_slice(&(w << 16).to_be_bytes());
        t[80..84].copy_from_slice(&(h << 16).to_be_bytes());
        t
    }

    #[test]
    fn video_fps_counts_samples_not_deltas() {
        // 30 fps su timescale 600: 29 campioni da 20 + 1 da 20 = 1 secondo
        let mut mdhd = vec![0u8; 24];
        mdhd[12..16].copy_from_slice(&600u32.to_be_bytes());
        mdhd[16..20].copy_from_slice(&600u32.to_be_bytes());
        let mut stts = vec![0u8; 8];
        stts[4..8].copy_from_slice(&2u32.to_be_bytes());
        for (count, delta) in [(29u32, 20u32), (1, 20)] {
            stts.extend_from_slice(&count.to_be_bytes());
            stts.extend_from_slice(&delta.to_be_bytes());
        }
        let stbl = mp4_box(b"stbl", &mp4_box(b"stts", &stts));
        let mut mdia = mp4_box(b"mdhd", &mdhd);
        mdia.extend(mp4_box(b"minf", &stbl));
        let fps = video_fps(&mdia).unwrap();
        assert!((fps - 30.0).abs() < 0.01, "{fps}");
    }

    #[test]
    fn video_size_from_tkhd() {
        let mut m = Meta::default();
        parse_moov(&mp4_box(b"trak", &mp4_box(b"tkhd", &tkhd_v0(1280, 720, false))), &mut m);
        assert_eq!((m.width, m.height), (1280, 720));
        let mut m = Meta::default();
        parse_moov(&mp4_box(b"trak", &mp4_box(b"tkhd", &tkhd_v0(1920, 1080, true))), &mut m);
        assert_eq!((m.width, m.height), (1080, 1920));
    }

    #[test]
    fn date_from_xmp() {
        let x = r#"<x:xmpmeta><rdf:Description photoshop:DateCreated="2017-02-13T09:23:05+01:00"/></x:xmpmeta>"#;
        assert_eq!(fmt(xmp_value(x, "photoshop:DateCreated").and_then(|v| iso_date(&v))), "2017-02-13 09:23:05");
        let x = "<x:xmpmeta><xmp:CreateDate>2020-07-08T21:28</xmp:CreateDate></x:xmpmeta>";
        assert_eq!(fmt(xmp_value(x, "xmp:CreateDate").and_then(|v| iso_date(&v))), "2020-07-08 21:28:00");
        assert_eq!(fmt(exif_date("0000:00:00 00:00:00")), "-");
    }
}
