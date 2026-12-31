//! Miniature e anteprime tramite le API di Windows (IShellItemImageFactory).
//!
//! Usare la shell di Windows ci dà gratis la decodifica di HEIC, HEVC/MOV, MP4,
//! DNG ecc. tramite le estensioni installate, con l'orientamento già applicato.

use std::ffi::c_void;
use std::path::Path;

#[cfg(windows)]
pub fn init_thread() {
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

#[cfg(not(windows))]
pub fn init_thread() {}

pub struct Rgb {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

/// Genera un'immagine che sta dentro un quadrato `size`×`size`.
/// `cache_only`: non leggere il file (per i segnaposto iCloud), usa solo la cache di Windows.
#[cfg(windows)]
pub fn shell_image(path: &Path, size: i32, cache_only: bool) -> Result<Rgb, String> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::DeleteObject;
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
        SIIGBF_INCACHEONLY, SIIGBF_RESIZETOFIT, SIIGBF_THUMBNAILONLY,
    };
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)
                .map_err(|e| format!("shell item: {e}"))?;
        // THUMBNAILONLY: se Windows non riesce a fare la miniatura deve fallire, non
        // restituire l'icona generica del tipo di file (che finirebbe in cache)
        let mut flags = SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK | SIIGBF_THUMBNAILONLY;
        if cache_only {
            flags |= SIIGBF_INCACHEONLY;
        }
        let hbmp = factory
            .GetImage(SIZE { cx: size, cy: size }, flags)
            .map_err(|e| format!("GetImage: {e}"))?;
        let out = bitmap_to_rgb(hbmp);
        let _ = DeleteObject(hbmp.into());
        out
    }
}

#[cfg(not(windows))]
pub fn shell_image(_path: &Path, _size: i32, _cache_only: bool) -> Result<Rgb, String> {
    Err("non supportato su questo sistema".into())
}

#[cfg(windows)]
unsafe fn bitmap_to_rgb(hbmp: windows::Win32::Graphics::Gdi::HBITMAP) -> Result<Rgb, String> {
    use windows::Win32::Graphics::Gdi::*;
    let mut bm = BITMAP::default();
    if GetObjectW(
        hbmp.into(),
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut bm as *mut _ as *mut c_void),
    ) == 0
    {
        return Err("GetObject fallito".into());
    }
    let w = bm.bmWidth;
    let h = bm.bmHeight.abs();
    if w <= 0 || h <= 0 {
        return Err("bitmap vuota".into());
    }
    let mut bi = BITMAPINFO::default();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h; // top-down
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB.0;
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let hdc = GetDC(None);
    let lines = GetDIBits(
        hdc,
        hbmp,
        0,
        h as u32,
        Some(buf.as_mut_ptr() as *mut c_void),
        &mut bi,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, hdc);
    if lines == 0 {
        return Err("GetDIBits fallito".into());
    }
    // BGRA premoltiplicato → RGB su sfondo bianco (se c'è trasparenza)
    let has_alpha = buf.chunks_exact(4).any(|p| p[3] != 0);
    let mut px = Vec::with_capacity((w * h * 3) as usize);
    for p in buf.chunks_exact(4) {
        let (b, g, r, a) = (p[0], p[1], p[2], p[3]);
        if has_alpha && a < 255 {
            let k = 255 - a;
            px.extend_from_slice(&[r.saturating_add(k), g.saturating_add(k), b.saturating_add(k)]);
        } else {
            px.extend_from_slice(&[r, g, b]);
        }
    }
    Ok(Rgb {
        w: w as u32,
        h: h as u32,
        px,
    })
}

pub fn encode_jpeg(img: &Rgb, quality: u8) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(img.px.len() / 8);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
        .encode(&img.px, img.w, img.h, image::ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// Estrae un frame chiave dal video con ffmpeg (primo frame a 1s o inizio).
/// Ritorna `Err` se ffmpeg non c'è o il video non ha frame decodificabili.
/// Oltre questo tempo ffmpeg viene terminato: un file rovinato non deve bloccare
/// per sempre un thread delle miniature.
#[cfg(windows)]
const FFMPEG_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// Esegue ffmpeg senza aprire una finestra console e con un tempo massimo.
#[cfg(windows)]
fn run_ffmpeg(args: &[&str]) -> Result<std::process::Output, String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut child = Command::new("ffmpeg")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("ffmpeg spawn: {e}"))?;
    // stdout e stderr vanno letti mentre ffmpeg gira, o si blocca a pipe piena
    let mut so = child.stdout.take().unwrap();
    let mut se = child.stderr.take().unwrap();
    let t_out = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = so.read_to_end(&mut b);
        b
    });
    let t_err = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = se.read_to_end(&mut b);
        b
    });
    let start = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if start.elapsed() > FFMPEG_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("ffmpeg: tempo scaduto".into());
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(e) => return Err(format!("ffmpeg wait: {e}")),
        }
    };
    Ok(std::process::Output {
        status,
        stdout: t_out.join().unwrap_or_default(),
        stderr: t_err.join().unwrap_or_default(),
    })
}

#[cfg(windows)]
pub fn ffmpeg_frame(path: &Path, size: i32) -> Result<Rgb, String> {
    let input = path.to_string_lossy();
    let scale = format!("scale='min({},iw)':-2", size);
    let tail = ["-vframes", "1", "-vf", &scale, "-f", "image2pipe", "-vcodec", "ppm", "-"];
    let mut seek: Vec<&str> = vec!["-hide_banner", "-loglevel", "error", "-ss", "00:00:00.5", "-i", &input];
    seek.extend_from_slice(&tail);
    let mut out = run_ffmpeg(&seek);

    // se il seek fallisce (es. video < 0.5s), riprova dall'inizio
    if out.as_ref().map(|o| !o.status.success() || o.stdout.is_empty()).unwrap_or(false) {
        let mut plain: Vec<&str> = vec!["-hide_banner", "-loglevel", "error", "-i", &input];
        plain.extend_from_slice(&tail);
        out = run_ffmpeg(&plain);
    }

    let out = out?;
    if !out.status.success() {
        return Err(format!("ffmpeg failed: {}", String::from_utf8_lossy(&out.stderr)));
    }
    let data = out.stdout;
    if data.len() < 4 || &data[0..2] != b"P6" {
        return Err("output non PPM".into());
    }
    let mut i = 2;
    fn skip_whitespace_and_comments(d: &[u8], i: &mut usize) {
        while *i < d.len() {
            if d[*i].is_ascii_whitespace() { *i += 1; }
            else if d[*i] == b'#' {
                while *i < d.len() && d[*i] != b'\n' { *i += 1; }
            } else { break; }
        }
    }
    skip_whitespace_and_comments(&data, &mut i);
    let w_start = i;
    while i < data.len() && data[i].is_ascii_digit() { i += 1; }
    let w: u32 = std::str::from_utf8(&data[w_start..i]).unwrap_or("0").parse().unwrap_or(0);
    skip_whitespace_and_comments(&data, &mut i);
    let h_start = i;
    while i < data.len() && data[i].is_ascii_digit() { i += 1; }
    let h: u32 = std::str::from_utf8(&data[h_start..i]).unwrap_or("0").parse().unwrap_or(0);
    skip_whitespace_and_comments(&data, &mut i);
    while i < data.len() && data[i].is_ascii_digit() { i += 1; } // maxval
    while i < data.len() && data[i] != b'\n' && data[i] != b' ' { i += 1; } // skip rest of header
    i += 1; // skip newline
    let px_data = &data[i..];
    if w == 0 || h == 0 || px_data.len() < (w * h * 3) as usize {
        return Err("dati PPM non validi".into());
    }
    Ok(Rgb { w, h, px: px_data.to_vec() })
}

#[cfg(not(windows))]
pub fn ffmpeg_frame(_path: &Path, _size: i32) -> Result<Rgb, String> {
    Err("non supportato".into())
}

/// Riduce l'immagine perché stia in un quadrato `size`×`size` (mai ingrandisce).
/// Come `shell_image`, ma dritta anche per gli HEIC riesportati che hanno la rotazione solo
/// nell'EXIF: lì Windows la ignora e la miniatura uscirebbe storta.
pub fn photo_image(path: &Path, size: i32, cache_only: bool) -> Result<Rgb, String> {
    if !cache_only && crate::meta::is_heif(path) && crate::wic::heif_orientation(path) != 1 {
        if let Ok(img) = crate::wic::decode(path, size) {
            return Ok(img);
        }
    }
    shell_image(path, size, cache_only)
}

pub fn fit(img: Rgb, size: i32) -> Rgb {
    let size = size.max(1) as u32;
    if img.w <= size && img.h <= size {
        return img;
    }
    let k = size as f64 / img.w.max(img.h) as f64;
    let (w, h) = (
        ((img.w as f64 * k).round() as u32).max(1),
        ((img.h as f64 * k).round() as u32).max(1),
    );
    let Some(buf) = image::RgbImage::from_raw(img.w, img.h, img.px) else {
        return Rgb { w: 0, h: 0, px: Vec::new() };
    };
    let out = image::imageops::thumbnail(&buf, w, h);
    Rgb { w, h, px: out.into_raw() }
}

/// Ruota di 90/180/270 gradi in senso orario.
fn rotate_cw(img: Rgb, deg: u32) -> Rgb {
    let Some(buf) = image::RgbImage::from_raw(img.w, img.h, img.px) else {
        return Rgb { w: 0, h: 0, px: Vec::new() };
    };
    let out = match deg % 360 {
        90 => image::imageops::rotate90(&buf),
        180 => image::imageops::rotate180(&buf),
        270 => image::imageops::rotate270(&buf),
        _ => buf,
    };
    Rgb { w: out.width(), h: out.height(), px: out.into_raw() }
}

/// Anteprima JPEG incorporata nel file (DNG e quasi tutti i RAW ne hanno una):
/// prende la più grande che il decoder JPEG riesce a leggere.
pub fn embedded_jpeg(path: &Path, size: i32) -> Result<Rgb, String> {
    use image::ImageDecoder;
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut best: Option<(u64, usize)> = None;
    let mut i = 0;
    while let Some(p) = data[i..].windows(3).position(|w| w == [0xFF, 0xD8, 0xFF]) {
        let at = i + p;
        i = at + 3;
        // dopo SOI deve esserci un marcatore plausibile (APPn, DQT, DHT, SOF0/1/2)
        if !matches!(data.get(at + 3), Some(0xE0..=0xEF | 0xDB | 0xC4 | 0xC0..=0xC2)) {
            continue;
        }
        let Ok(dec) = image::codecs::jpeg::JpegDecoder::new(std::io::Cursor::new(&data[at..])) else {
            continue;
        };
        let (w, h) = dec.dimensions();
        let area = w as u64 * h as u64;
        if best.is_none_or(|(a, _)| area > a) {
            best = Some((area, at));
        }
    }
    let (_, at) = best.ok_or("nessuna anteprima JPEG")?;
    let img = image::load_from_memory_with_format(&data[at..], image::ImageFormat::Jpeg)
        .map_err(|e| e.to_string())?
        .into_rgb8();
    // l'anteprima incorporata non è ruotata: vale l'orientamento EXIF del file
    let orientation = exif::Reader::new()
        .read_from_container(&mut std::io::Cursor::new(&data))
        .ok()
        .and_then(|ex| ex.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?.value.get_uint(0))
        .unwrap_or(1);
    let img = fit_rgb(img, size);
    let img = match orientation {
        2 => image::imageops::flip_horizontal(&img),
        3 => image::imageops::rotate180(&img),
        4 => image::imageops::flip_vertical(&img),
        5 => image::imageops::flip_horizontal(&image::imageops::rotate90(&img)),
        6 => image::imageops::rotate90(&img),
        7 => image::imageops::flip_horizontal(&image::imageops::rotate270(&img)),
        8 => image::imageops::rotate270(&img),
        _ => img,
    };
    let (w, h) = img.dimensions();
    Ok(Rgb { w, h, px: img.into_raw() })
}

fn fit_rgb(img: image::RgbImage, size: i32) -> image::RgbImage {
    let (w, h) = img.dimensions();
    let r = fit(Rgb { w, h, px: img.into_raw() }, size);
    image::RgbImage::from_raw(r.w, r.h, r.px).unwrap_or_default()
}

/// Estrae un frame del video con Media Foundation, lo stesso decoder che usa
/// Windows: niente programmi esterni. Serve quando la miniatura di Esplora file
/// non è disponibile (succede con video molto grandi o non ancora indicizzati).
#[cfg(windows)]
pub fn mf_frame(path: &Path, size: i32) -> Result<Rgb, String> {
    use windows::core::{HSTRING, GUID};
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::Media::MediaFoundation::*;
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| unsafe {
        let _ = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET);
    });
    let e = |what: &'static str| move |err: windows::core::Error| format!("{what}: {err}");
    unsafe {
        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 1).map_err(e("attributi"))?;
        let attrs = attrs.ok_or("attributi")?;
        // converte da solo il formato del decoder in RGB32
        attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).map_err(e("attributi"))?;
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &attrs)
            .map_err(e("apertura"))?;
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let _ = reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
        reader.SetStreamSelection(stream, true).map_err(e("stream"))?;
        let rotation = reader
            .GetNativeMediaType(stream, 0)
            .and_then(|t| t.GetUINT32(&MF_MT_VIDEO_ROTATION))
            .unwrap_or(0);
        let mt = MFCreateMediaType().map_err(e("tipo"))?;
        mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(e("tipo"))?;
        mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(e("tipo"))?;
        reader.SetCurrentMediaType(stream, None, &mt).map_err(e("formato RGB"))?;
        let cur = reader.GetCurrentMediaType(stream).map_err(e("tipo"))?;
        let packed = cur.GetUINT64(&MF_MT_FRAME_SIZE).map_err(e("dimensioni"))?;
        let (w, h) = ((packed >> 32) as u32, packed as u32);
        if w == 0 || h == 0 {
            return Err("dimensioni nulle".into());
        }
        let stride = cur
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .map(|s| s as i32)
            .unwrap_or(w as i32 * 4);

        // mezzo secondo dentro, come Foto: il primo frame è spesso nero
        let pos = PROPVARIANT::from(5_000_000i64);
        let _ = reader.SetCurrentPosition(&GUID::zeroed(), &pos);

        let mut sample: Option<IMFSample> = None;
        for _ in 0..64 {
            let mut flags = 0u32;
            reader
                .ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut sample))
                .map_err(e("lettura"))?;
            if sample.is_some() || flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
        }
        let sample = sample.ok_or("nessun frame")?;
        let buf = sample.ConvertToContiguousBuffer().map_err(e("buffer"))?;
        let mut ptr = std::ptr::null_mut();
        let mut len = 0u32;
        buf.Lock(&mut ptr, None, Some(&mut len)).map_err(e("buffer"))?;
        let row = stride.unsigned_abs() as usize;
        let need = row * (h as usize - 1) + w as usize * 4;
        let mut px = Vec::with_capacity((w * h * 3) as usize);
        if (len as usize) >= need {
            let data = std::slice::from_raw_parts(ptr, len as usize);
            for y in 0..h as usize {
                // stride negativo = immagine dal basso verso l'alto
                let yy = if stride < 0 { h as usize - 1 - y } else { y };
                for p in data[yy * row..yy * row + w as usize * 4].chunks_exact(4) {
                    px.extend_from_slice(&[p[2], p[1], p[0]]);
                }
            }
        }
        let _ = buf.Unlock();
        if px.is_empty() {
            return Err("buffer troppo corto".into());
        }
        Ok(fit(rotate_cw(Rgb { w, h, px }, rotation), size))
    }
}

#[cfg(not(windows))]
pub fn mf_frame(_path: &Path, _size: i32) -> Result<Rgb, String> {
    Err("non supportato".into())
}

#[cfg(test)]
mod tests {
    /// Prova a mano sui file veri: `THUMB_TEST="a.mov;b.dng" THUMB_OUT=dir cargo test -- --ignored`
    #[test]
    #[ignore]
    fn manual_fallbacks() {
        super::init_thread();
        let out = std::path::PathBuf::from(std::env::var("THUMB_OUT").unwrap());
        for p in std::env::var("THUMB_TEST").unwrap().split(';') {
            let path = std::path::Path::new(p);
            let shell = super::shell_image(path, 256, false).map(|i| (i.w, i.h));
            let video = matches!(
                path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
                Some("mov" | "mp4" | "m4v")
            );
            let t = std::time::Instant::now();
            let img = if video { super::mf_frame(path, 512) } else { super::embedded_jpeg(path, 512) };
            println!("{p}: shell={shell:?} fallback={:?} in {:?}", img.as_ref().map(|i| (i.w, i.h)), t.elapsed());
            if let Ok(img) = img {
                let name = path.file_name().unwrap().to_string_lossy().to_string() + ".jpg";
                std::fs::write(out.join(name), super::encode_jpeg(&img, 85).unwrap()).unwrap();
            }
        }
    }
}
