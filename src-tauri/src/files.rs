//! Operazioni sui file: Cestino di Windows, Appunti, trascinamento, copia, importazione.

use crate::scan::{PHOTO_EXT, RAW_EXT, VIDEO_EXT};
use crate::thumbs::Rgb;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;
use windows::core::{w, Interface, GUID, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    GlobalFree, E_ABORT, E_NOINTERFACE, HANDLE, HGLOBAL, HWND, PROPERTYKEY, S_OK,
};
use windows::Win32::Graphics::Gdi::BITMAPINFOHEADER;
use windows::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, GetVolumeNameForVolumeMountPointW,
    GetVolumePathNameW, MoveFileExW, MOVE_FILE_FLAGS,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IDataObject, IStream,
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, STATFLAG_NONAME, STATSTG,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{
    OleInitialize, OleUninitialize, CF_DIB, CF_HDROP, DROPEFFECT_COPY,
};
use windows::Win32::System::SystemServices::{SFGAO_FILESYSTEM, SFGAO_FLAGS, SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_DataObject, BHID_EnumItems, BHID_Stream, FOLDERID_ComputerFolder, FileOperation, IEnumShellItems,
    IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Vtbl, ILFree, IShellItem,
    IShellItem2, SHCreateItemFromParsingName, SHCreateShellItemArrayFromIDLists, SHDoDragDrop, SHGetKnownFolderItem,
    SHParseDisplayName, SHQueryRecycleBinW, SHRegGetUSValueW, DROPFILES, FOFX_RECYCLEONDELETE,
    FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_NO_CONNECTED_ELEMENTS, FOF_SILENT,
    FOF_WANTNUKEWARNING, KF_FLAG_DEFAULT, SHQUERYRBINFO, SIGDN, SIGDN_DESKTOPABSOLUTEPARSING,
    SIGDN_NORMALDISPLAY, TSF_DELETE_RECYCLE_IF_POSSIBLE,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};

// Dichiarate a mano per non attivare altre due feature del crate `windows`.
#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(key: i32) -> i16;
}
#[link(name = "kernel32")]
extern "system" {
    fn SetThreadErrorMode(mode: u32, old: *mut u32) -> i32;
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Inizializza COM sul thread finché il valore è in vita: va creato prima degli oggetti COM.
struct Com(bool);

impl Com {
    fn init() -> Self {
        // se il thread usa già COM in un altro modo va bene lo stesso, ma non va chiuso da qui
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

/// Percorso come lo vuole la shell: solo "\", senza prefisso "\\?\".
fn shell_path(p: &Path) -> HSTRING {
    let s = p.to_string_lossy().replace('/', "\\");
    HSTRING::from(match s.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => s.strip_prefix(r"\\?\").unwrap_or(&s).to_string(),
    })
}

/// Percorso per le funzioni di file di Windows: col prefisso che toglie il limite di 260 caratteri.
fn long_path(p: &Path) -> HSTRING {
    let s = shell_path(p).to_string_lossy();
    HSTRING::from(if s.len() >= 248 && !s.starts_with(r"\\") { format!(r"\\?\{s}") } else { s })
}

fn take_string(p: PWSTR) -> String {
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0 as *const c_void)) };
    s
}

// ------------------------------------------------------------------------ Cestino

/// Osservatore dell'eliminazione: annulla i file che Windows cancellerebbe per sempre.
/// Senza stato, quindi basta un'istanza statica e il conteggio dei riferimenti non serve.
/// (La macro `implement` richiederebbe `windows-core` tra le dipendenze dirette.)
mod sink {
    use super::*;

    type This = *mut c_void;

    /// `TSF_DELETE_RECYCLE_IF_POSSIBLE` manca quando il file non può andare nel Cestino.
    pub fn may_delete(flags: u32) -> bool {
        flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0
    }

    unsafe extern "system" fn query(this: This, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
        let iid = unsafe { *iid };
        let ok = iid == IFileOperationProgressSink::IID || iid == windows::core::IUnknown::IID;
        unsafe { *out = if ok { this } else { std::ptr::null_mut() } };
        if ok { S_OK } else { E_NOINTERFACE }
    }
    unsafe extern "system" fn count(_: This) -> u32 {
        1
    }
    unsafe extern "system" fn nothing(_: This) -> HRESULT {
        S_OK
    }
    unsafe extern "system" fn finish(_: This, _: HRESULT) -> HRESULT {
        S_OK
    }
    unsafe extern "system" fn work(_: This, _: u32, _: u32) -> HRESULT {
        S_OK
    }
    unsafe extern "system" fn pre_delete(_: This, flags: u32, _: This) -> HRESULT {
        if may_delete(flags) { S_OK } else { E_ABORT }
    }
    unsafe extern "system" fn post_delete(_: This, _: u32, _: This, _: HRESULT, _: This) -> HRESULT {
        S_OK
    }
    // rinomine, spostamenti, copie e creazioni non sono previsti: rifiutati
    unsafe extern "system" fn pre_rename(_: This, _: u32, _: This, _: PCWSTR) -> HRESULT {
        E_ABORT
    }
    unsafe extern "system" fn post_rename(_: This, _: u32, _: This, _: PCWSTR, _: HRESULT, _: This) -> HRESULT {
        S_OK
    }
    unsafe extern "system" fn pre_transfer(_: This, _: u32, _: This, _: This, _: PCWSTR) -> HRESULT {
        E_ABORT
    }
    unsafe extern "system" fn post_transfer(
        _: This, _: u32, _: This, _: This, _: PCWSTR, _: HRESULT, _: This,
    ) -> HRESULT {
        S_OK
    }
    unsafe extern "system" fn pre_new(_: This, _: u32, _: This, _: PCWSTR) -> HRESULT {
        E_ABORT
    }
    unsafe extern "system" fn post_new(
        _: This, _: u32, _: This, _: PCWSTR, _: PCWSTR, _: u32, _: HRESULT, _: This,
    ) -> HRESULT {
        S_OK
    }

    static VTABLE: IFileOperationProgressSink_Vtbl = IFileOperationProgressSink_Vtbl {
        base__: windows::core::IUnknown_Vtbl { QueryInterface: query, AddRef: count, Release: count },
        StartOperations: nothing,
        FinishOperations: finish,
        PreRenameItem: pre_rename,
        PostRenameItem: post_rename,
        PreMoveItem: pre_transfer,
        PostMoveItem: post_transfer,
        PreCopyItem: pre_transfer,
        PostCopyItem: post_transfer,
        PreDeleteItem: pre_delete,
        PostDeleteItem: post_delete,
        PreNewItem: pre_new,
        PostNewItem: post_new,
        UpdateProgress: work,
        ResetTimer: nothing,
        PauseTimer: nothing,
        ResumeTimer: nothing,
    };

    #[repr(C)]
    struct Object(&'static IFileOperationProgressSink_Vtbl);
    static OBJECT: Object = Object(&VTABLE);

    pub fn get() -> IFileOperationProgressSink {
        unsafe { IFileOperationProgressSink::from_raw(&OBJECT as *const Object as *mut c_void) }
    }
}

/// Quanti byte può ancora accogliere il Cestino del volume che contiene `path`.
/// Oltre la capienza Windows elimina per sempre: o il file stesso o quelli già nel Cestino.
/// `None` se la capienza non è nota: decide solo il controllo durante l'eliminazione.
fn bin_room(volume: &[u16]) -> Option<u64> {
    let mut guid = [0u16; 64];
    unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(volume.as_ptr()), &mut guid) }.ok()?;
    let name = String::from_utf16_lossy(&guid);
    let id = &name[name.find('{')?..=name.find('}')?];
    let key = HSTRING::from(format!(
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{id}"
    ));
    let read = |value: PCWSTR| {
        let (mut v, mut len) = (0u32, 4u32);
        let ptr = &mut v as *mut u32 as *mut c_void;
        let r = unsafe { SHRegGetUSValueW(&key, value, None, Some(ptr), Some(&mut len), false, None, 0) };
        r.is_ok().then_some(v)
    };
    if read(w!("NukeOnDelete")).unwrap_or(0) != 0 {
        return Some(0); // "Non spostare i file nel Cestino"
    }
    let capacity = u64::from(read(w!("MaxCapacity"))?) << 20;
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(PCWSTR(volume.as_ptr()), &mut info) }.ok()?;
    let used = info.i64Size;
    Some(capacity.saturating_sub(used.max(0) as u64))
}

/// Il file non c'è più, ma la sua cartella sì (un disco scollegato non conta come eliminazione).
fn is_gone(p: &Path) -> bool {
    matches!(p.try_exists(), Ok(false)) && p.parent().is_some_and(|d| d.is_dir())
}

/// Sposta i file nel Cestino di Windows (mai cancellazione diretta). Per ogni file: riuscito?
pub fn recycle(paths: &[PathBuf]) -> Result<Vec<bool>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    // IFileOperation vuole un thread STA tutto suo
    std::thread::scope(|s| s.spawn(|| recycle_sta(paths)).join())
        .map_err(|_| "Errore durante lo spostamento nel Cestino".to_string())??;
    Ok(paths.iter().map(|p| is_gone(p)).collect())
}

fn recycle_sta(paths: &[PathBuf]) -> Result<(), String> {
    let _com = Com::init();
    let mut rooms: HashMap<Vec<u16>, Option<u64>> = HashMap::new();
    let mut batch = Vec::new();
    for p in paths {
        let Ok(md) = p.metadata() else { continue };
        let mut volume = vec![0u16; 300];
        if !md.is_file() || unsafe { GetVolumePathNameW(&long_path(p), &mut volume) }.is_err() {
            continue;
        }
        let room = rooms.entry(volume).or_insert_with_key(|v| bin_room(v));
        match room {
            Some(r) if *r < md.len() => continue,
            Some(r) => *r -= md.len(),
            None => {}
        }
        batch.push(p);
    }
    // un rifiuto dell'osservatore può fermare tutto il gruppo: i rimasti si riprovano uno per uno
    if batch.len() > 1 {
        let _ = delete_to_bin(&batch);
        batch.retain(|p| p.exists());
    }
    for p in batch {
        let _ = delete_to_bin(&[p]);
    }
    Ok(())
}

fn delete_to_bin(paths: &[&PathBuf]) -> windows::core::Result<()> {
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        op.SetOperationFlags(
            FOFX_RECYCLEONDELETE
                | FOF_ALLOWUNDO
                | FOF_SILENT
                | FOF_NOCONFIRMATION
                | FOF_NOERRORUI
                | FOF_NO_CONNECTED_ELEMENTS
                | FOF_WANTNUKEWARNING,
        )?;
        op.Advise(&sink::get())?;
        for p in paths {
            // un file sparito nel frattempo non deve fermare gli altri
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&shell_path(p), None) {
                op.DeleteItem(&item, None)?;
            }
        }
        op.PerformOperations()
    }
}

// ------------------------------------------------------------------------ Appunti

/// Memoria globale da passare agli Appunti; se non viene consegnata si libera da sola.
struct Global(HGLOBAL);

impl Global {
    fn new(parts: &[&[u8]]) -> Result<Self, String> {
        unsafe {
            let mem = Global(GlobalAlloc(GMEM_MOVEABLE, parts.iter().map(|p| p.len()).sum()).map_err(err)?);
            let mut dst = GlobalLock(mem.0) as *mut u8;
            if dst.is_null() {
                return Err("Memoria insufficiente".into());
            }
            for p in parts {
                std::ptr::copy_nonoverlapping(p.as_ptr(), dst, p.len());
                dst = dst.add(p.len());
            }
            let _ = GlobalUnlock(mem.0);
            Ok(mem)
        }
    }
}

impl Drop for Global {
    fn drop(&mut self) {
        unsafe {
            let _ = GlobalFree(Some(self.0));
        }
    }
}

fn bytes_of<T: Copy>(v: &T) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v as *const T as *const u8, size_of::<T>()) }
}

fn hdrop(paths: &[PathBuf]) -> Result<Global, String> {
    let head = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
    let mut list = Vec::new();
    for p in paths {
        list.extend(shell_path(p).iter().chain(&[0]).flat_map(|c| c.to_le_bytes()));
    }
    list.extend([0, 0]);
    Global::new(&[bytes_of(&head), &list])
}

fn dib(img: &Rgb) -> Result<Global, String> {
    let (w, h) = (img.w as usize, img.h as usize);
    if w == 0 || h == 0 || img.px.len() < w * h * 3 {
        return Err("Immagine non valida".into());
    }
    let stride = (w * 3).next_multiple_of(4);
    let head = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: img.w as i32,
        biHeight: img.h as i32,
        biPlanes: 1,
        biBitCount: 24,
        biSizeImage: u32::try_from(stride * h).map_err(err)?,
        ..Default::default()
    };
    let mut px = vec![0u8; stride * h];
    // righe dal basso verso l'alto, in BGR
    for (src, dst) in img.px.chunks_exact(w * 3).take(h).rev().zip(px.chunks_exact_mut(stride)) {
        for (s, d) in src.chunks_exact(3).zip(dst.chunks_exact_mut(3)) {
            d.copy_from_slice(&[s[2], s[1], s[0]]);
        }
    }
    Global::new(&[bytes_of(&head), &px])
}

/// Mette i file negli Appunti; `image` (una sola foto) si può incollare anche come immagine.
pub fn copy_to_clipboard(paths: &[PathBuf], image: Option<&Rgb>) -> Result<(), String> {
    if paths.is_empty() {
        return Err("Nessun file da copiare".into());
    }
    let effect = unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) };
    let mut data = vec![
        (CF_HDROP.0 as u32, hdrop(paths)?),
        (effect, Global::new(&[&DROPEFFECT_COPY.0.to_le_bytes()])?),
    ];
    if let Some(img) = image {
        data.push((CF_DIB.0 as u32, dib(img)?));
    }
    // un'altra app può tenere aperti gli Appunti per qualche istante
    let mut tries = 0;
    while unsafe { OpenClipboard(None) }.is_err() {
        tries += 1;
        if tries == 10 {
            return Err("Gli Appunti sono occupati da un'altra app: riprova".into());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let res = (|| unsafe {
        EmptyClipboard()?;
        for (format, mem) in data {
            SetClipboardData(format, Some(HANDLE(mem.0 .0)))?;
            std::mem::forget(mem); // ora è degli Appunti
        }
        Ok(())
    })();
    unsafe {
        let _ = CloseClipboard();
    }
    res.map_err(|e: windows::core::Error| err(e))
}

// ------------------------------------------------------------------- trascinamento

struct Pidl(*mut ITEMIDLIST);

impl Drop for Pidl {
    fn drop(&mut self) {
        unsafe { ILFree(Some(self.0)) }
    }
}

fn data_object(paths: &[PathBuf]) -> Result<IDataObject, String> {
    let mut items = Vec::with_capacity(paths.len());
    for p in paths {
        let mut pidl = std::ptr::null_mut();
        unsafe { SHParseDisplayName(&shell_path(p), None, &mut pidl, 0, None) }.map_err(err)?;
        items.push(Pidl(pidl));
    }
    let raw: Vec<*const ITEMIDLIST> = items.iter().map(|p| p.0 as *const _).collect();
    // non SHCreateDataObject: con file di cartelle diverse non offre CF_HDROP
    unsafe { SHCreateShellItemArrayFromIDLists(&raw).map_err(err)?.BindToHandler(None, &BHID_DataObject) }.map_err(err)
}

/// Il pulsante principale del mouse è premuto (anche coi pulsanti scambiati)?
fn button_down() -> bool {
    const VK_LBUTTON: i32 = 1;
    const VK_RBUTTON: i32 = 2;
    unsafe {
        let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        GetAsyncKeyState(key) < 0
    }
}

/// Trascina i file fuori dalla finestra. Va chiamata sul thread principale, col pulsante premuto.
pub fn drag_out(hwnd: isize, paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() || !button_down() {
        return Ok(());
    }
    unsafe { OleInitialize(None) }.map_err(err)?;
    let res = data_object(paths).and_then(|data| {
        // preparare molti file richiede tempo: col pulsante già rilasciato Windows
        // lascerebbe subito cadere i file su ciò che sta sotto il puntatore
        if !button_down() {
            return Ok(());
        }
        let hwnd = HWND(hwnd as *mut c_void);
        unsafe { SHDoDragDrop(Some(hwnd), &data, None, DROPEFFECT_COPY) }.map(|_| ()).map_err(err)
    });
    unsafe { OleUninitialize() };
    res
}

// -------------------------------------------------------------------------- copia

/// Nome accettato da Windows, con spazio per aggiungere " (2)".
fn clean_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .collect();
    let s = s.trim_start().trim_end_matches([' ', '.']);
    let (stem, ext) = split_name(s);
    let mut stem = stem.to_string();
    while stem.encode_utf16().count() + ext.encode_utf16().count() > 240 && !stem.is_empty() {
        stem.pop();
    }
    if stem.is_empty() {
        stem = "Senza nome".into();
    }
    let device = stem.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let numbered = |p: &str| device.strip_prefix(p).is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']));
    if ["CON", "PRN", "AUX", "NUL"].contains(&device.as_str()) || numbered("COM") || numbered("LPT") {
        stem.insert(0, '_');
    }
    stem + ext
}

/// ("IMG_1", ".jpg"); un'estensione troppo lunga è solo un pezzo del nome.
fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 && name.len() - i <= 16 => name.split_at(i),
        _ => (name, ""),
    }
}

fn numbered_name(name: &str, n: usize) -> String {
    let (stem, ext) = split_name(name);
    if n < 2 { name.to_string() } else { format!("{stem} ({n}){ext}") }
}

/// Primo percorso libero per `name` in `dir`.
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let name = clean_name(name);
    let mut n = 1;
    loop {
        let p = dir.join(numbered_name(&name, n));
        if p.symlink_metadata().is_err() {
            return p;
        }
        n += 1;
    }
}

/// Scrive `src` in un file temporaneo dentro `dir` e solo alla fine gli dà il nome,
/// così nella libreria non compaiono mai file a metà.
fn write_unique(
    src: &mut dyn Read,
    size: Option<u64>,
    mtime: Option<SystemTime>,
    dir: &Path,
    name: &str,
) -> Result<PathBuf, String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    std::fs::create_dir_all(dir).map_err(err)?;
    let tmp = dir.join(format!(".copia-{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let mut out = OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(err)?;
    let res = (|| {
        let mut buf = vec![0u8; 1 << 20];
        let mut done = 0u64;
        loop {
            let n = src.read(&mut buf).map_err(err)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(err)?;
            done += n as u64;
        }
        if size.is_some_and(|s| done < s) {
            return Err("copia incompleta".to_string());
        }
        if let Some(t) = mtime {
            out.set_modified(t).map_err(err)?;
        }
        drop(out);
        loop {
            let to = unique_path(dir, name);
            // senza MOVEFILE_REPLACE_EXISTING fallisce se nel frattempo il nome è stato preso
            match unsafe { MoveFileExW(&long_path(&tmp), &long_path(&to), MOVE_FILE_FLAGS(0)) } {
                Ok(()) => return Ok(to),
                Err(_) if to.symlink_metadata().is_ok() => continue,
                Err(e) => return Err(err(e)),
            }
        }
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Copia `src` in `dir` col nome `name` senza sovrascrivere ("nome (2).ext"). Restituisce il percorso.
pub fn copy_unique(src: &Path, dir: &Path, name: &str) -> Result<PathBuf, String> {
    let mut f = File::open(src).map_err(err)?;
    let md = f.metadata().map_err(err)?;
    write_unique(&mut f, Some(md.len()), md.modified().ok(), dir, name)
}

// ------------------------------------------------------------------- importazione

#[derive(Serialize, Deserialize, Clone)]
pub struct ImportSource {
    /// percorso di un'unità ("E:\\") o nome di analisi della shell di un dispositivo portatile
    pub id: String,
    pub name: String,
    /// "drive" | "device"
    pub kind: String,
}

/// Interfaccia dei dispositivi portatili (WPD): compare nel nome di analisi di telefoni e fotocamere.
const WPD_INTERFACE: &str = "6ac27878-a6fa-4155-ba85-f98f491d4f33";

/// Schede SD / chiavette con cartella DCIM e dispositivi portatili (iPhone, fotocamere).
pub fn import_sources() -> Vec<ImportSource> {
    // un lettore o un telefono che non risponde non deve bloccare l'elenco:
    // si restituisce quello che è arrivato in tempo
    let (tx, rx) = mpsc::channel();
    let tx2 = tx.clone();
    std::thread::spawn(move || drive_sources(&tx));
    std::thread::spawn(move || {
        let _com = Com::init();
        let _ = device_sources(&tx2);
    });
    let end = Instant::now() + Duration::from_secs(5);
    let mut out = Vec::new();
    while let Ok(s) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
        out.push(s);
    }
    out.sort_by(|a: &ImportSource, b| (&b.kind, &a.id).cmp(&(&a.kind, &b.id)));
    out
}

fn drive_sources(tx: &mpsc::Sender<ImportSource>) {
    const SEM_FAILCRITICALERRORS: u32 = 1;
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let mask = unsafe {
        // niente finestre "Inserire un disco" per i lettori di schede vuoti
        SetThreadErrorMode(SEM_FAILCRITICALERRORS, std::ptr::null_mut());
        GetLogicalDrives()
    };
    for i in 0..26u8 {
        let letter = format!("{}:", (b'A' + i) as char);
        if mask & (1 << i) == 0 || letter.eq_ignore_ascii_case(&system) {
            continue;
        }
        let id = format!("{letter}\\");
        let root = HSTRING::from(&id);
        // i dischi USB e molti lettori si presentano come fissi: conta la cartella DCIM
        if !matches!(unsafe { GetDriveTypeW(&root) }, DRIVE_REMOVABLE | DRIVE_FIXED)
            || !Path::new(&id).join("DCIM").is_dir()
        {
            continue;
        }
        let mut label = [0u16; 64];
        let _ = unsafe { GetVolumeInformationW(&root, Some(&mut label), None, None, None, None) };
        let label = String::from_utf16_lossy(&label);
        let label = label.split('\0').next().unwrap_or_default();
        let name = if label.is_empty() { format!("Disco ({letter})") } else { format!("{label} ({letter})") };
        let _ = tx.send(ImportSource { id, name, kind: "drive".into() });
    }
}

fn device_sources(tx: &mpsc::Sender<ImportSource>) -> windows::core::Result<()> {
    let pc: IShellItem = unsafe { SHGetKnownFolderItem(&FOLDERID_ComputerFolder, KF_FLAG_DEFAULT, None) }?;
    let mut others = Vec::new();
    let send = |item: &IShellItem, id: String| {
        let _ = tx.send(ImportSource { id, name: display_name(item, SIGDN_NORMALDISPLAY), kind: "device".into() });
    };
    for item in children(&pc).0 {
        if has_attr(&item, SFGAO_FILESYSTEM) || !has_attr(&item, SFGAO_FOLDER) {
            continue;
        }
        let id = display_name(&item, SIGDN_DESKTOPABSOLUTEPARSING);
        if id.to_ascii_lowercase().contains(WPD_INTERFACE) {
            send(&item, id);
        } else if !id.is_empty() {
            others.push((item, id));
        }
    }
    // per ultimi gli elementi di altro tipo, che potrebbero essere lenti da aprire
    for (item, id) in others {
        if !dcim_folders(&item).is_empty() {
            send(&item, id);
        }
    }
    Ok(())
}

fn display_name(item: &IShellItem, kind: SIGDN) -> String {
    unsafe { item.GetDisplayName(kind) }.map(take_string).unwrap_or_default()
}

fn has_attr(item: &IShellItem, attr: SFGAO_FLAGS) -> bool {
    // il risultato può essere S_FALSE: conta solo il bit
    unsafe { item.GetAttributes(attr) }.is_ok_and(|a| a.0 & attr.0 != 0)
}

/// Una cartella vera, non un archivio che la shell mostra come cartella.
fn is_folder(item: &IShellItem) -> bool {
    has_attr(item, SFGAO_FOLDER) && !has_attr(item, SFGAO_STREAM)
}

/// Contenuto di una cartella della shell; `false` se l'elenco si è interrotto.
fn children(folder: &IShellItem) -> (Vec<IShellItem>, bool) {
    children_with(folder, &|_| ())
}

/// Come `children`, ma dice via via quanti elementi sono arrivati: un telefono ci mette parecchio.
fn children_with(folder: &IShellItem, found: &dyn Fn(usize)) -> (Vec<IShellItem>, bool) {
    let mut out = Vec::new();
    let Ok(list) = (unsafe { folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) }) else {
        return (out, false);
    };
    loop {
        let mut chunk: [Option<IShellItem>; 32] = Default::default();
        let mut got = 0;
        if unsafe { list.Next(&mut chunk, Some(&mut got)) }.is_err() {
            return (out, false);
        }
        if got == 0 {
            return (out, true);
        }
        out.extend(chunk.into_iter().flatten());
        found(out.len());
    }
}

/// Le cartelle DCIM di un dispositivo: subito sotto o dentro una delle sue memorie.
fn dcim_folders(device: &IShellItem) -> Vec<IShellItem> {
    let is_dcim = |i: &IShellItem| display_name(i, SIGDN_NORMALDISPLAY).eq_ignore_ascii_case("DCIM");
    let top: Vec<_> = children(device).0.into_iter().filter(is_folder).collect();
    if top.iter().any(is_dcim) {
        return top.into_iter().filter(is_dcim).collect();
    }
    top.iter().flat_map(|s| children(s).0).filter(|i| is_dcim(i) && is_folder(i)).collect()
}

#[derive(Serialize, Clone, Default)]
pub struct ImportResult {
    pub imported: usize,
    pub skipped: usize,
    pub failed: usize,
}

struct Incoming {
    name: String,
    size: Option<u64>,
    mtime: Option<SystemTime>,
    open: Box<dyn Fn() -> Result<Box<dyn Read>, String>>,
}

fn is_media(name: &str) -> bool {
    let ext = Path::new(name).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    // "._nome" sono i file di risorse di macOS
    !name.starts_with("._") && [PHOTO_EXT, VIDEO_EXT, RAW_EXT].iter().any(|l| l.contains(&ext.as_str()))
}

/// Già in libreria, col suo nome o con quello numerato di un'importazione precedente.
fn is_known(known: &dyn Fn(&str, u64) -> bool, name: &str, size: u64) -> bool {
    let name = name.to_lowercase();
    (1..10).any(|n| known(&numbered_name(&name, n), size))
}

/// Già copiato in `dest` (importazione appena fatta, non ancora nell'indice)?
fn is_copied(dest: &Path, name: &str, size: u64, mtime: SystemTime) -> bool {
    (1..10)
        .map_while(|n| dest.join(numbered_name(name, n)).metadata().ok())
        .filter(|md| md.len() == size)
        .filter_map(|md| md.modified().ok())
        // exFAT e FAT arrotondano gli orari
        .any(|t| t.duration_since(mtime).unwrap_or_else(|e| e.duration()) <= Duration::from_secs(2))
}

/// Limite per provare l'importazione senza copiare tutto il telefono.
fn import_max() -> Option<usize> {
    std::env::var("LUMETECA_IMPORTA_MAX").ok()?.parse().ok()
}

/// Solo le `n` foto più recenti; il video di una Live Photo va con la sua foto.
fn latest(mut items: Vec<Incoming>, n: usize) -> Vec<Incoming> {
    items.sort_by(|a, b| b.mtime.cmp(&a.mtime));
    let mut kept = HashSet::new();
    items.retain(|it| {
        let stem = Path::new(&it.name).with_extension("");
        kept.contains(&stem) || (kept.len() < n && kept.insert(stem))
    });
    items
}

fn import_all(
    items: Vec<Incoming>,
    mut res: ImportResult,
    dest: &Path,
    known: &dyn Fn(&str, u64) -> bool,
    progress: &dyn Fn(usize, usize),
) -> ImportResult {
    let items = match import_max() {
        Some(n) => latest(items, n),
        None => items,
    };
    let total = items.len();
    for (i, it) in items.into_iter().enumerate() {
        progress(i, total);
        let name = clean_name(&it.name);
        let present = it.size.is_some_and(|size| {
            is_known(known, &name, size) || it.mtime.is_some_and(|t| is_copied(dest, &name, size, t))
        });
        if present {
            res.skipped += 1;
            continue;
        }
        match (it.open)().and_then(|mut src| write_unique(&mut *src, it.size, it.mtime, dest, &name)) {
            Ok(_) => res.imported += 1,
            Err(_) => res.failed += 1,
        }
    }
    progress(total, total);
    res
}

/// Importa file e cartelle in `dest`. `known(nome minuscolo, dimensione)` = già in libreria.
pub fn import_paths(
    paths: &[PathBuf],
    dest: &Path,
    known: &dyn Fn(&str, u64) -> bool,
    progress: &dyn Fn(usize, usize),
) -> Result<ImportResult, String> {
    let mut res = ImportResult::default();
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    // percorsi reali, per riconoscere `dest` e le selezioni sovrapposte
    let real_dest = dest.canonicalize().ok();
    for root in paths {
        let root = root.canonicalize().unwrap_or_else(|_| root.clone());
        if real_dest.as_ref().is_some_and(|d| root.starts_with(d)) {
            continue;
        }
        let walk = WalkDir::new(&root).follow_links(false).into_iter().filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            let skip = name.starts_with('.')
                || name.eq_ignore_ascii_case("$RECYCLE.BIN")
                || name.eq_ignore_ascii_case("System Volume Information")
                || real_dest.as_deref() == Some(e.path());
            e.depth() == 0 || !(e.file_type().is_dir() && skip)
        });
        for e in walk {
            let Ok(e) = e else {
                res.failed += 1;
                continue;
            };
            let name = e.file_name().to_string_lossy().to_string();
            if !e.file_type().is_file() || !is_media(&name) || !seen.insert(e.path().to_path_buf()) {
                continue;
            }
            let Ok(md) = e.metadata() else {
                res.failed += 1;
                continue;
            };
            let path = e.into_path();
            items.push(Incoming {
                name,
                size: Some(md.len()),
                mtime: md.modified().ok(),
                open: Box::new(move || Ok(Box::new(File::open(&path).map_err(err)?))),
            });
        }
    }
    Ok(import_all(items, res, dest, known, progress))
}

const PKEY_SIZE: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac), pid: 12 };
const PKEY_DATE_MODIFIED: PROPERTYKEY = PROPERTYKEY { pid: 14, ..PKEY_SIZE };
const PKEY_DATE_CREATED: PROPERTYKEY = PROPERTYKEY { pid: 15, ..PKEY_SIZE };
const PKEY_FILE_NAME: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0x41cf5ae0_f75a_4806_bd87_59c7d9248eb9), pid: 100 };

struct StreamReader(IStream);

impl StreamReader {
    fn open(item: &IShellItem) -> windows::core::Result<Self> {
        unsafe { item.BindToHandler(None, &BHID_Stream) }.map(StreamReader)
    }

    fn size(&self) -> Option<u64> {
        let mut st = STATSTG::default();
        unsafe { self.0.Stat(&mut st, STATFLAG_NONAME) }.ok()?;
        Some(st.cbSize).filter(|s| *s > 0)
    }
}

impl Read for StreamReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut got = 0;
        unsafe { self.0.Read(buf.as_mut_ptr() as *mut c_void, buf.len() as u32, Some(&mut got)) }
            .ok()
            .map_err(std::io::Error::other)?;
        Ok(got as usize)
    }
}

fn item_time(item: &IShellItem2, key: &PROPERTYKEY) -> Option<SystemTime> {
    let t = unsafe { item.GetFileTime(key) }.ok()?;
    let ticks = (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    // decimi di microsecondo dal 1601
    let unix = ticks.checked_sub(116_444_736_000_000_000)?;
    (unix > 0).then(|| UNIX_EPOCH + Duration::from_micros(unix / 10))
}

/// File multimediale della shell; `None` se è di un altro tipo.
fn shell_file(item: IShellItem) -> Option<Incoming> {
    let props = item.cast::<IShellItem2>().ok();
    // il nome mostrato può essere senza estensione, secondo le impostazioni di Esplora file
    let name = props
        .as_ref()
        .and_then(|p| unsafe { p.GetString(&PKEY_FILE_NAME) }.ok())
        .map(take_string)
        .filter(|n| is_media(n))
        .unwrap_or_else(|| display_name(&item, SIGDN_NORMALDISPLAY));
    if !is_media(&name) {
        return None;
    }
    let size = props
        .as_ref()
        .and_then(|p| unsafe { p.GetUInt64(&PKEY_SIZE) }.ok())
        .filter(|s| *s > 0)
        .or_else(|| StreamReader::open(&item).ok()?.size());
    let mtime = props
        .as_ref()
        .and_then(|p| item_time(p, &PKEY_DATE_MODIFIED).or_else(|| item_time(p, &PKEY_DATE_CREATED)));
    let open = Box::new(move || Ok(Box::new(StreamReader::open(&item).map_err(err)?) as Box<dyn Read>));
    Some(Incoming { name, size, mtime, open })
}

/// Foto e video nelle cartelle `roots`, dalle cartelle più recenti (i nomi sono progressivi);
/// con `max` ci si ferma appena ce ne sono abbastanza. `reading(cartelle lette, cartelle, file trovati)`.
fn shell_files(
    roots: Vec<IShellItem>,
    max: Option<usize>,
    failed: &mut usize,
    reading: &dyn Fn(usize, usize, usize),
) -> Vec<Incoming> {
    let mut out = Vec::new();
    let mut queue: VecDeque<_> = roots.into_iter().map(|r| (r, 0)).collect();
    let mut done = 0;
    while let Some((folder, depth)) = queue.pop_front() {
        let total = done + 1 + queue.len();
        let before = out.len();
        reading(done, total, before);
        let (items, complete) = children_with(&folder, &|n| reading(done, total, before + n));
        *failed += usize::from(!complete);
        let mut inner = Vec::new();
        for item in items {
            if is_folder(&item) {
                let name = display_name(&item, SIGDN_NORMALDISPLAY);
                if depth < 16 && !name.starts_with('.') {
                    inner.push((name, item));
                }
            } else {
                out.extend(shell_file(item));
            }
        }
        inner.sort_by(|a, b| b.0.cmp(&a.0));
        queue.extend(inner.into_iter().map(|(_, item)| (item, depth + 1)));
        done += 1;
        if max.is_some_and(|n| shots(&out) >= n) {
            break;
        }
    }
    out
}

/// Quanti scatti: foto e video di una Live Photo contano uno.
fn shots(items: &[Incoming]) -> usize {
    items.iter().map(|it| Path::new(&it.name).with_extension("")).collect::<HashSet<_>>().len()
}

/// Come `import_paths`, da un dispositivo portatile elencato da `import_sources`.
pub fn import_device(
    id: &str,
    dest: &Path,
    known: &dyn Fn(&str, u64) -> bool,
    reading: &dyn Fn(usize, usize, usize),
    progress: &dyn Fn(usize, usize),
) -> Result<ImportResult, String> {
    let _com = Com::init();
    let device: IShellItem = unsafe { SHCreateItemFromParsingName(&HSTRING::from(id), None) }
        .map_err(|_| "Il dispositivo non è più collegato".to_string())?;
    // sui telefoni Android le altre cartelle sono piene di file delle app;
    // alcuni iPhone invece mostrano le cartelle delle foto senza DCIM
    let mut roots = dcim_folders(&device);
    if roots.is_empty() {
        roots.push(device);
    }
    let mut res = ImportResult::default();
    let items = shell_files(roots, import_max(), &mut res.failed, reading);
    if items.is_empty() {
        return Err("Nessuna foto trovata: sblocca il dispositivo, autorizza questo computer e riprova".into());
    }
    Ok(import_all(items, res, dest, known, progress))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

    struct Dir(PathBuf);

    impl Dir {
        fn new() -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let p = std::env::temp_dir()
                .join(format!("foto-files-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
            std::fs::create_dir_all(&p).unwrap();
            Dir(p.canonicalize().unwrap())
        }
        fn file(&self, name: &str, data: &[u8]) -> PathBuf {
            let p = self.0.join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, data).unwrap();
            p
        }
        fn names(&self, sub: &str) -> Vec<String> {
            let mut v: Vec<_> = std::fs::read_dir(self.0.join(sub))
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
                .collect();
            v.sort();
            v
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const NONE: &dyn Fn(&str, u64) -> bool = &|_, _| false;
    const QUIET: &dyn Fn(usize, usize) = &|_, _| {};

    /// Misura su un iPhone collegato: `cargo test --lib tempi_iphone -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn tempi_iphone() {
        let _com = Com::init();
        for s in import_sources().iter().filter(|s| s.kind == "device") {
            let t = Instant::now();
            let device: IShellItem = unsafe { SHCreateItemFromParsingName(&HSTRING::from(&s.id), None) }.unwrap();
            println!("{} dcim={} {:?}", s.name, dcim_folders(&device).len(), t.elapsed());
            for m in children(&device).0 {
                for f in children(&m).0 {
                    let t = Instant::now();
                    let (items, ok) = children(&f);
                    let (n, listed) = (items.len(), t.elapsed());
                    let media = items.into_iter().filter_map(shell_file).count();
                    println!("{} {n} file, {media} foto, completo={ok}, elenco {listed:?}, totale {:?}", display_name(&f, SIGDN_NORMALDISPLAY), t.elapsed());
                }
            }
        }
    }

    #[test]
    fn solo_le_piu_recenti() {
        let item = |name: &str, t: u64| Incoming {
            name: name.into(),
            size: None,
            mtime: Some(UNIX_EPOCH + Duration::from_secs(t)),
            open: Box::new(|| Err(String::new())),
        };
        let items = vec![item("1.HEIC", 1), item("3.MOV", 4), item("2.HEIC", 2), item("3.HEIC", 3), item("2.MOV", 1)];
        let names: Vec<_> = latest(items, 2).into_iter().map(|i| i.name).collect();
        assert_eq!(names, ["3.MOV", "3.HEIC", "2.HEIC", "2.MOV"]);
    }

    #[test]
    fn nomi_ripuliti() {
        assert_eq!(clean_name("a:b/c?.jpg"), "a_b_c_.jpg");
        assert_eq!(clean_name("fine. . "), "fine");
        assert_eq!(clean_name("con.jpg"), "_con.jpg");
        assert_eq!(clean_name("COM1.a.jpg"), "_COM1.a.jpg");
        assert_eq!(clean_name("Contatto.jpg"), "Contatto.jpg");
        assert_eq!(clean_name("..."), "Senza nome");
        assert_eq!(clean_name("..\\..\\x.jpg"), ".._.._x.jpg");
        let long = clean_name(&format!("{}.jpg", "è".repeat(400)));
        assert!(long.ends_with("è.jpg") && long.encode_utf16().count() == 240);
        assert_eq!(numbered_name("a.b.jpg", 2), "a.b (2).jpg");
        assert_eq!(numbered_name("senza", 3), "senza (3)");
    }

    #[test]
    fn copia_senza_sovrascrivere() {
        let d = Dir::new();
        let src = d.file("src/a.jpg", b"nuovo");
        let old = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        File::options().write(true).open(&src).unwrap().set_modified(old).unwrap();
        d.file("out/a.jpg", b"vecchio");
        let out = d.0.join("out");
        let p = copy_unique(&src, &out, "a.jpg").unwrap();
        assert_eq!(p, out.join("a (2).jpg"));
        assert_eq!(copy_unique(&src, &out, "a.jpg").unwrap(), out.join("a (3).jpg"));
        assert_eq!(std::fs::read(&p).unwrap(), b"nuovo");
        assert_eq!(std::fs::read(out.join("a.jpg")).unwrap(), b"vecchio");
        assert_eq!(p.metadata().unwrap().modified().unwrap(), old);
        assert!(copy_unique(&d.0.join("manca.jpg"), &out, "b.jpg").is_err());
        assert_eq!(d.names("out"), ["a (2).jpg", "a (3).jpg", "a.jpg"]);
    }

    #[test]
    fn copie_simultanee() {
        let d = Dir::new();
        let src = d.file("a.jpg", &[7; 3000]);
        let out = d.0.join("out");
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| (0..10).for_each(|_| drop(copy_unique(&src, &out, "a.jpg").unwrap())));
            }
        });
        assert_eq!(d.names("out").len(), 80);
        assert!(d.names("out").iter().all(|n| n.ends_with(".jpg")));
    }

    #[test]
    fn copia_interrotta() {
        let d = Dir::new();
        let res = write_unique(&mut &b"corto"[..], Some(10), None, &d.0, "a.jpg");
        assert!(res.is_err() && d.names("").is_empty());
    }

    #[test]
    fn importa_con_duplicati() {
        let d = Dir::new();
        let one = d.file("card/DCIM/100/IMG_1.JPG", b"uno");
        let two = d.file("card/DCIM/101/IMG_1.JPG", b"un altro");
        let noto = d.file("card/DCIM/101/IMG_2.MOV", b"video");
        d.file("card/DCIM/101/IMG_2.THM", b"no");
        d.file("card/DCIM/101/._IMG_1.JPG", b"no");
        d.file("card/DCIM/.cache/IMG_3.JPG", b"no");
        let dest = d.0.join("card/DCIM/dest"); // dentro la sorgente
        let known: &dyn Fn(&str, u64) -> bool = &|n, s| n == "img_2.mov" && s == 5;
        let calls = RefCell::new(Vec::new());
        let progress = |a, b| calls.borrow_mut().push((a, b));

        let paths = [d.0.join("card"), one.clone(), d.0.join("manca.jpg")];
        let r = import_paths(&paths, &dest, known, &progress).unwrap();
        assert_eq!((r.imported, r.skipped, r.failed), (2, 1, 1));
        assert_eq!(d.names("card/DCIM/dest"), ["IMG_1 (2).JPG", "IMG_1.JPG"]);
        assert_eq!(*calls.borrow(), [(0, 3), (1, 3), (2, 3), (3, 3)]);

        // di nuovo, prima che la libreria sia indicizzata: niente copie doppie, dest ignorata
        let r = import_paths(&paths[..1], &dest, known, QUIET).unwrap();
        assert_eq!((r.imported, r.skipped, r.failed), (0, 3, 0));
        // il nome numerato di un'importazione precedente si riconosce
        let numbered: &dyn Fn(&str, u64) -> bool = &|n, s| n == "img_1 (2).jpg" && s == 8;
        let r = import_paths(&[two], &d.0.join("altra"), numbered, QUIET).unwrap();
        assert_eq!((r.imported, r.skipped), (0, 1));
        // niente da importare: la cartella non si crea
        import_paths(&[noto], &d.0.join("vuota"), known, QUIET).unwrap();
        assert!(!d.0.join("vuota").exists());
    }

    #[test]
    fn importa_dalla_shell() {
        // stessa strada dei dispositivi (IShellItem + IStream) su una cartella normale
        let d = Dir::new();
        let big = vec![42u8; 3_000_000];
        let src = d.file("tel/Memoria/DCIM/100APPLE/IMG_1.HEIC", &big);
        d.file("tel/Memoria/DCIM/100APPLE/nota.txt", b"no");
        d.file("tel/Memoria/App/IMG_9.JPG", b"file di un'app");
        let id = shell_path(&d.0.join("tel")).to_string_lossy();
        let dest = d.0.join("dest");
        let last = Cell::new((0, 0));
        let r = import_device(&id, &dest, NONE, &|_, _, _| (), &|a, b| last.set((a, b))).unwrap();
        assert_eq!((r.imported, r.skipped, r.failed), (1, 0, 0));
        assert_eq!(last.get(), (1, 1));
        let out = dest.join("IMG_1.HEIC");
        assert_eq!(std::fs::read(&out).unwrap(), big);
        let gap = |a: SystemTime, b: SystemTime| a.duration_since(b).unwrap_or_else(|e| e.duration());
        let time = |p: &Path| p.metadata().unwrap().modified().unwrap();
        assert!(gap(time(&out), time(&src)) < Duration::from_millis(1));
        let r = import_device(&id, &dest, NONE, &|_, _, _| (), QUIET).unwrap();
        assert_eq!((r.imported, r.skipped), (0, 1));
        assert!(import_device(r"C:\non\esiste", &dest, NONE, &|_, _, _| (), QUIET).is_err());
    }

    #[test]
    fn elenco_sorgenti_senza_blocchi() {
        let t = Instant::now();
        let list = import_sources();
        assert!(t.elapsed() < Duration::from_secs(6));
        assert!(list.iter().all(|s| !s.id.is_empty() && (s.kind == "drive" || s.kind == "device")));
        println!("{} sorgenti in {:?}", list.len(), t.elapsed());
    }

    #[test]
    fn senza_cestino_niente_eliminazione() {
        assert!(sink::may_delete(TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 | 1));
        assert!(!sink::may_delete(0));
        assert!(!sink::may_delete(!(TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32)));
        // attraverso la vtable, come fa Windows
        let s = sink::get();
        unsafe {
            assert_eq!(s.PreDeleteItem(0, None).unwrap_err().code(), E_ABORT);
            assert!(s.PreDeleteItem(TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32, None).is_ok());
            assert!(s.cast::<windows::core::IUnknown>().is_ok());
            assert!(s.cast::<IShellItem>().is_err());
        }
    }

    /// File finti nel Cestino con questo percorso d'origine ($I = metadati, $R = contenuto).
    fn in_bin(original: &Path) -> Option<(PathBuf, PathBuf)> {
        let want: Vec<u8> = shell_path(original).iter().flat_map(|c| c.to_le_bytes()).collect();
        for user in std::fs::read_dir(r"C:\$Recycle.Bin").ok()?.flatten() {
            for f in std::fs::read_dir(user.path()).into_iter().flatten().flatten() {
                let name = f.file_name().to_string_lossy().to_string();
                let is_match = name.starts_with("$I")
                    && std::fs::read(f.path()).is_ok_and(|b| b.windows(want.len()).any(|w| w == want));
                if is_match {
                    return Some((f.path(), user.path().join(name.replacen("$I", "$R", 1))));
                }
            }
        }
        None
    }

    #[test]
    fn cestino_vero() {
        let d = Dir::new();
        let files: Vec<PathBuf> = (0..3).map(|i| d.file(&format!("prova {i}.jpg"), &[i; 100])).collect();
        let held = d.file("in uso.jpg", b"aperto");
        let lock = {
            use std::os::windows::fs::OpenOptionsExt;
            File::options().read(true).share_mode(1).open(&held).unwrap()
        };
        let mut all = files.clone();
        all.insert(1, held.clone());
        all.push(d.0.clone()); // una cartella non si tocca
        assert_eq!(recycle(&all).unwrap(), [true, false, true, true, false]);
        assert!(held.exists() && d.0.is_dir());
        drop(lock);
        for (i, f) in files.iter().enumerate() {
            let (info, data) = in_bin(f).expect("il file deve essere nel Cestino");
            assert_eq!(std::fs::read(&data).unwrap(), [i as u8; 100]);
            // toglie dal Cestino solo i file finti di questo test
            std::fs::remove_file(data).unwrap();
            std::fs::remove_file(info).unwrap();
        }
        assert!(!is_gone(&d.0.join("cartella assente/x.jpg")));
    }

    /// Le cartelle di rete non hanno Cestino: qui Windows cancellerebbe davvero per sempre.
    #[test]
    fn rete_senza_cestino() {
        let d = Dir::new();
        let files = [d.file("uno.jpg", b"1"), d.file("due.jpg", b"2")];
        let local = shell_path(&d.0).to_string_lossy();
        let share = PathBuf::from(format!(r"\\localhost\{}", local.replacen(':', "$", 1)));
        if !share.is_dir() {
            println!("condivisione amministrativa non accessibile: prova saltata");
            return;
        }
        let paths = ["uno.jpg", "due.jpg"].map(|n| share.join(n));
        assert_eq!(recycle(&paths).unwrap(), [false, false]);
        assert!(files.iter().all(|f| f.exists()));
    }

    /// Un percorso troppo lungo può non entrare nel Cestino: allora deve restare dov'è.
    #[test]
    fn percorso_lungo() {
        let d = Dir::new();
        let f = d.file(&format!("{0}/{0}/lungo.jpg", "x".repeat(120)), b"lungo");
        let ok = recycle(&[f.clone()]).unwrap()[0];
        println!("percorso lungo nel Cestino: {ok}");
        assert_eq!(ok, !f.exists());
        if ok {
            let (info, data) = in_bin(&f).expect("eliminato per sempre");
            std::fs::remove_file(data).unwrap();
            std::fs::remove_file(info).unwrap();
        }
    }

    #[test]
    fn oggetto_da_trascinare() {
        let d = Dir::new();
        let files = [d.file("a/uno.jpg", b"1"), d.file("b/due è.jpg", b"2")];
        let _com = Com::init();
        let data = data_object(&files).unwrap();
        let fmt = FORMATETC {
            cfFormat: CF_HDROP.0,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        let medium = unsafe { data.GetData(&fmt) }.unwrap();
        let mem = Global(unsafe { medium.u.hGlobal });
        assert_eq!(dropped(&mem), files.map(|f| shell_path(&f).to_string_lossy()));
        assert!(data_object(&[d.0.join("manca.jpg")]).is_err());
        // senza pulsante premuto torna subito
        if !button_down() {
            drag_out(0, &[d.0.join("a/uno.jpg")]).unwrap();
        }
    }

    fn dropped(mem: &Global) -> Vec<String> {
        let h = HDROP(mem.0 .0);
        let n = unsafe { DragQueryFileW(h, u32::MAX, None) };
        (0..n)
            .map(|i| {
                let mut buf = [0u16; 1024];
                let len = unsafe { DragQueryFileW(h, i, Some(&mut buf)) } as usize;
                String::from_utf16_lossy(&buf[..len])
            })
            .collect()
    }

    #[test]
    fn dati_per_gli_appunti() {
        let mem = hdrop(&[r"C:\a\uno.jpg".into(), r"\\?\C:\b/due è.jpg".into()]).unwrap();
        assert_eq!(dropped(&mem), [r"C:\a\uno.jpg", r"C:\b\due è.jpg"]);
        let img = Rgb { w: 1, h: 2, px: vec![1, 2, 3, 4, 5, 6] };
        let mem = dib(&img).unwrap();
        let px = unsafe {
            let p = GlobalLock(mem.0) as *const u8;
            let v = std::slice::from_raw_parts(p.add(40), 8).to_vec();
            let _ = GlobalUnlock(mem.0);
            v
        };
        assert_eq!(px, [6, 5, 4, 0, 3, 2, 1, 0]);
        assert!(dib(&Rgb { w: 9, h: 9, px: vec![0; 3] }).is_err());
    }

    /// Sovrascrive gli Appunti: solo a mano.
    #[test]
    #[ignore]
    fn appunti_veri() {
        let d = Dir::new();
        let f = d.file("a.jpg", b"x");
        copy_to_clipboard(&[f], Some(&Rgb { w: 1, h: 1, px: vec![1, 2, 3] })).unwrap();
        use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
        assert!(unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32) }.is_ok());
        assert!(unsafe { IsClipboardFormatAvailable(CF_DIB.0 as u32) }.is_ok());
    }
}
