//! Decodifica a piena risoluzione con Windows Imaging Component (HEIC, RAW, TIFF, PNG…).

use crate::thumbs::{self, Rgb};
use std::path::Path;

/// Lato massimo chiesto alla shell quando WIC non sa leggere il file e serve la dimensione piena.
const FALLBACK_SIZE: i32 = 8192;

/// Immagine dritta (orientamento già applicato). `max` = lato massimo, 0 = dimensione piena.
pub fn decode(path: &Path, max: i32) -> Result<Rgb, String> {
    decode_with(path, |_, _| max)
}

/// Come `decode`, ma il lato massimo si decide conoscendo le dimensioni dell'immagine dritta.
pub fn decode_with(path: &Path, max: impl Fn(u32, u32) -> i32) -> Result<Rgb, String> {
    thumbs::init_thread();
    decode_wic(path, &max).or_else(|e| {
        let img = thumbs::embedded_jpeg(path, FALLBACK_SIZE)
            .or_else(|_| thumbs::shell_image(path, FALLBACK_SIZE, false))
            .map_err(|_| e)?;
        let (w, h) = fit(img.w, img.h, max(img.w, img.h));
        if (w, h) == (img.w, img.h) {
            return Ok(img);
        }
        let buf = image::RgbImage::from_raw(img.w, img.h, img.px).ok_or("immagine non valida")?;
        Ok(Rgb { w, h, px: image::imageops::thumbnail(&buf, w, h).into_raw() })
    })
}

/// Dimensioni ridotte perché il lato lungo stia in `max` (0 = nessun limite), senza ingrandire.
pub fn fit(w: u32, h: u32, max: i32) -> (u32, u32) {
    let long = w.max(h);
    if max <= 0 || long <= max as u32 {
        return (w, h);
    }
    let k = max as f64 / long as f64;
    let side = |v: u32| ((v as f64 * k).round() as u32).max(1);
    (side(w), side(h))
}

#[cfg(not(windows))]
fn decode_wic(_path: &Path, _max: &dyn Fn(u32, u32) -> i32) -> Result<Rgb, String> {
    Err("non supportato su questo sistema".into())
}

#[cfg(windows)]
fn decode_wic(path: &Path, max: &dyn Fn(u32, u32) -> i32) -> Result<Rgb, String> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    let e = |what: &'static str| move |err: windows::core::Error| format!("{what}: {err}");
    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(e("WIC"))?;
        let decoder = wic
            .CreateDecoderFromFilename(
                &HSTRING::from(path.as_os_str()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .map_err(e("apertura"))?;
        let frame = decoder.GetFrame(0).map_err(e("fotogramma"))?;
        let heif = decoder.GetContainerFormat().is_ok_and(|f| f == GUID_ContainerFormatHeif);
        let orientation = if heif { heif_orientation(path) } else { orientation(&frame) };
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h).map_err(e("dimensioni"))?;
        if w == 0 || h == 0 {
            return Err("dimensioni nulle".into());
        }
        let limit = if orientation >= 5 { max(h, w) } else { max(w, h) };

        let format = frame.GetPixelFormat().map_err(e("formato"))?;
        let mut src: IWICBitmapSource = frame.cast().map_err(e("fotogramma"))?;
        if needs_flatten(&wic, &format) {
            src = flatten(&wic, &src, w, h).map_err(e("trasparenza"))?;
        }
        let (w, h) = {
            let (nw, nh) = fit(w, h, limit);
            if (nw, nh) != (w, h) {
                if heif {
                    // il ridimensionamento legge a pezzi e il codec HEIF ogni volta
                    // decodifica da capo: meglio una sola lettura intera
                    let mut px = vec![0u8; w as usize * h as usize * 3];
                    WICConvertBitmapSource(&GUID_WICPixelFormat24bppBGR, &src)
                        .and_then(|s| s.CopyPixels(std::ptr::null(), w * 3, &mut px))
                        .and_then(|_| memory_bitmap(&wic, w, h, &px))
                        .map(|b| src = b)
                        .map_err(e("lettura"))?;
                }
                let s = wic.CreateBitmapScaler().map_err(e("ridimensionamento"))?;
                s.Initialize(&src, nw, nh, WICBitmapInterpolationModeFant)
                    .map_err(e("ridimensionamento"))?;
                src = s.cast().map_err(e("ridimensionamento"))?;
            }
            (nw, nh)
        };
        // senza un profilo utilizzabile si tengono i colori così come sono
        let managed = color_profile(&wic, &frame).and_then(|p| to_srgb(&wic, &src, &p).ok());
        let mut px = vec![0u8; w as usize * h as usize * 3];
        let copied = managed.is_some_and(|m| m.CopyPixels(std::ptr::null(), w * 3, &mut px).is_ok());
        if !copied {
            WICConvertBitmapSource(&GUID_WICPixelFormat24bppBGR, &src)
                .map_err(e("conversione"))?
                .CopyPixels(std::ptr::null(), w * 3, &mut px)
                .map_err(e("lettura"))?;
        }
        for p in px.chunks_exact_mut(3) {
            p.swap(0, 2);
        }
        Ok(upright(Rgb { w, h, px }, orientation))
    }
}

/// Orientamento ancora da applicare a un HEIF. Il codec esegue già le proprietà `irot`/`imir`
/// (stanno all'inizio del file); in qualche foto riesportata mancano e vale l'EXIF, che WIC
/// per gli HEIF non espone.
pub fn heif_orientation(path: &Path) -> u16 {
    use std::io::{Read, Seek};
    let Ok(mut f) = std::fs::File::open(path) else { return 1 };
    let mut head = Vec::new();
    if (&f).take(64 * 1024).read_to_end(&mut head).is_err()
        || head.windows(4).any(|w| w == b"irot" || w == b"imir")
        || f.rewind().is_err()
    {
        return 1;
    }
    exif::Reader::new()
        .read_from_container(&mut std::io::BufReader::new(f))
        .ok()
        .and_then(|x| x.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?.value.get_uint(0))
        .filter(|o| (1..=8).contains(o))
        .unwrap_or(1) as u16
}

/// Orientamento EXIF (1..8).
#[cfg(windows)]
unsafe fn orientation(frame: &windows::Win32::Graphics::Imaging::IWICBitmapFrameDecode) -> u16 {
    use windows::core::w;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    let mut v = PROPVARIANT::default();
    frame
        .GetMetadataQueryReader()
        .and_then(|q| q.GetMetadataByName(w!("System.Photo.Orientation"), &mut v))
        .ok()
        .and_then(|_| u16::try_from(&v).ok())
        .filter(|o| (1..=8).contains(o))
        .unwrap_or(1)
}

fn upright(img: Rgb, orientation: u16) -> Rgb {
    use image::imageops::*;
    if orientation <= 1 {
        return img;
    }
    let Some(mut b) = image::RgbImage::from_raw(img.w, img.h, img.px) else {
        return Rgb { w: 0, h: 0, px: Vec::new() };
    };
    match orientation {
        2 => flip_horizontal_in_place(&mut b),
        3 => rotate180_in_place(&mut b),
        4 => flip_vertical_in_place(&mut b),
        5 | 6 => b = rotate90(&b),
        _ => b = rotate270(&b),
    }
    if matches!(orientation, 5 | 7) {
        flip_horizontal_in_place(&mut b);
    }
    Rgb { w: b.width(), h: b.height(), px: b.into_raw() }
}

/// Formati con trasparenza o tavolozza: vanno appiattiti prima di ridimensionare.
#[cfg(windows)]
unsafe fn needs_flatten(
    wic: &windows::Win32::Graphics::Imaging::IWICImagingFactory,
    format: &windows::core::GUID,
) -> bool {
    use windows::core::Interface;
    use windows::Win32::Graphics::Imaging::*;
    let Ok(info) = wic.CreateComponentInfo(format).and_then(|c| c.cast::<IWICPixelFormatInfo2>()) else {
        return false;
    };
    info.SupportsTransparency().is_ok_and(|t| t.as_bool())
        || info
            .GetNumericRepresentation()
            .is_ok_and(|n| n == WICPixelFormatNumericRepresentationIndexed)
}

/// Appoggia l'immagine su uno sfondo bianco.
#[cfg(windows)]
unsafe fn flatten(
    wic: &windows::Win32::Graphics::Imaging::IWICImagingFactory,
    src: &windows::Win32::Graphics::Imaging::IWICBitmapSource,
    w: u32,
    h: u32,
) -> windows::core::Result<windows::Win32::Graphics::Imaging::IWICBitmapSource> {
    use windows::Win32::Graphics::Imaging::*;
    let mut buf = vec![0u8; w as usize * h as usize * 4];
    WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, src)?
        .CopyPixels(std::ptr::null(), w * 4, &mut buf)?;
    let mut px = Vec::with_capacity(w as usize * h as usize * 3);
    for p in buf.chunks_exact(4) {
        let k = 255 - p[3];
        px.extend_from_slice(&[p[0].saturating_add(k), p[1].saturating_add(k), p[2].saturating_add(k)]);
    }
    memory_bitmap(wic, w, h, &px)
}

/// Copia di pixel BGR come sorgente WIC.
#[cfg(windows)]
unsafe fn memory_bitmap(
    wic: &windows::Win32::Graphics::Imaging::IWICImagingFactory,
    w: u32,
    h: u32,
    px: &[u8],
) -> windows::core::Result<windows::Win32::Graphics::Imaging::IWICBitmapSource> {
    use windows::core::Interface;
    use windows::Win32::Graphics::Imaging::*;
    wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat24bppBGR, w * 3, px)?.cast()
}

/// Profilo colore del file, `None` se manca o se dichiara già sRGB.
#[cfg(windows)]
unsafe fn color_profile(
    wic: &windows::Win32::Graphics::Imaging::IWICImagingFactory,
    frame: &windows::Win32::Graphics::Imaging::IWICBitmapFrameDecode,
) -> Option<windows::Win32::Graphics::Imaging::IWICColorContext> {
    use windows::Win32::Graphics::Imaging::*;
    let mut n = 0;
    frame.GetColorContexts(&mut [], &mut n).ok()?;
    let mut all: Vec<_> = (0..n.min(8)).map(|_| wic.CreateColorContext().ok()).collect();
    if all.is_empty() {
        return None;
    }
    frame.GetColorContexts(&mut all, &mut n).ok()?;
    let all: Vec<_> = all.into_iter().flatten().collect();
    let is = |c: &IWICColorContext, t| c.GetType().is_ok_and(|x| x == t);
    // il profilo ICC è più preciso del campo ColorSpace dell'EXIF, dove 2 = Adobe RGB
    all.iter()
        .find(|c| is(c, WICColorContextProfile))
        .or_else(|| {
            all.iter()
                .find(|c| is(c, WICColorContextExifColorSpace) && c.GetExifColorSpace().is_ok_and(|s| s == 2))
        })
        .cloned()
}

#[cfg(windows)]
unsafe fn to_srgb(
    wic: &windows::Win32::Graphics::Imaging::IWICImagingFactory,
    src: &windows::Win32::Graphics::Imaging::IWICBitmapSource,
    profile: &windows::Win32::Graphics::Imaging::IWICColorContext,
) -> windows::core::Result<windows::Win32::Graphics::Imaging::IWICColorTransform> {
    use windows::Win32::Graphics::Imaging::*;
    let srgb = wic.CreateColorContext()?;
    srgb.InitializeFromExifColorSpace(1)?;
    let t = wic.CreateColorTransformer()?;
    let bgr = &GUID_WICPixelFormat24bppBGR;
    if t.Initialize(src, profile, &srgb, bgr).is_err() {
        // non tutti i formati di partenza sono accettati (es. 16 bit in virgola mobile)
        t.Initialize(&WICConvertBitmapSource(bgr, src)?, profile, &srgb, bgr)?;
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_never_enlarges() {
        assert_eq!(fit(4032, 3024, 0), (4032, 3024));
        assert_eq!(fit(4032, 3024, 1600), (1600, 1200));
        assert_eq!(fit(3024, 4032, 1600), (1200, 1600));
        assert_eq!(fit(100, 50, 1600), (100, 50));
        assert_eq!(fit(10000, 3, 100), (100, 1));
    }

    #[test]
    fn upright_orientations() {
        // A B C      il pixel in alto a sinistra dell'immagine dritta, per ogni orientamento
        // D E F
        let img = || Rgb { w: 3, h: 2, px: b"ABCDEF".iter().flat_map(|c| [*c; 3]).collect() };
        for (o, want, size) in [
            (1, "ABCDEF", (3, 2)),
            (2, "CBAFED", (3, 2)),
            (3, "FEDCBA", (3, 2)),
            (4, "DEFABC", (3, 2)),
            (5, "ADBECF", (2, 3)),
            (6, "DAEBFC", (2, 3)),
            (7, "FCEBDA", (2, 3)),
            (8, "CFBEAD", (2, 3)),
        ] {
            let r = upright(img(), o);
            let got: String = r.px.chunks(3).map(|p| p[0] as char).collect();
            assert_eq!((got.as_str(), (r.w, r.h)), (want, size), "orientamento {o}");
        }
    }

    /// Prova a mano sui file veri, in sola lettura:
    /// `WIC_TEST="a.heic;b.dng" WIC_OUT=dir cargo test --lib real_files -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_files() {
        thumbs::init_thread();
        let out = std::path::PathBuf::from(std::env::var("WIC_OUT").unwrap());
        for (i, p) in std::env::var("WIC_TEST").unwrap().split(';').enumerate() {
            let path = Path::new(p);
            let ext = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            let t = std::time::Instant::now();
            let full = decode_wic(path, &|_, _| 0).map(|i| (i.w, i.h));
            let t_full = t.elapsed();
            let t = std::time::Instant::now();
            let img = decode(path, 1600);
            let t_1600 = t.elapsed();
            let shell = thumbs::shell_image(path, 512, false);
            // la shell può restituire una misura più grande di quella chiesta
            let small = decode(path, shell.as_ref().map_or(512, |s| s.w.max(s.h) as i32));
            // differenza media dai colori e dall'orientamento della miniatura di Windows
            let diff = match (&small, &shell) {
                (Ok(a), Ok(b)) if (a.w, a.h) == (b.w, b.h) => {
                    let s: u64 = a.px.iter().zip(&b.px).map(|(x, y)| x.abs_diff(*y) as u64).sum();
                    format!("{:.2}", s as f64 / a.px.len() as f64)
                }
                (a, b) => format!(
                    "{:?} contro {:?}",
                    a.as_ref().map(|i| (i.w, i.h)),
                    b.as_ref().map(|i| (i.w, i.h))
                ),
            };
            let exif = std::fs::File::open(path)
                .ok()
                .and_then(|f| exif::Reader::new().read_from_container(&mut std::io::BufReader::new(f)).ok())
                .and_then(|x| x.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?.value.get_uint(0));
            println!(
                "{i} {ext} (EXIF {exif:?}): piena {full:?} {t_full:?}, 1600 {:?} {t_1600:?}, diff dalla shell {diff}",
                img.as_ref().map(|i| (i.w, i.h))
            );
            for (tag, r) in [("wic", &small), ("shell", &shell)] {
                if let Ok(r) = r {
                    std::fs::write(out.join(format!("{i}-{ext}-{tag}.jpg")), thumbs::encode_jpeg(r, 90).unwrap())
                        .unwrap();
                }
            }
        }
    }
}
