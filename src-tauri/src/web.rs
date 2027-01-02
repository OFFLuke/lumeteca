//! Pagina web per iPhone: un piccolo server HTTP, di sola lettura e spento finché non lo si attiva.
//!
//! Chi può entrare: solo dispositivi della rete di casa, o di una rete privata virtuale (VPN), che
//! hanno la chiave contenuta nel QR. Ogni richiesta ricontrolla chiave, rete e visibilità della
//! foto, quindi revocare la chiave o nascondere una foto ha effetto subito.
//!
//! Il server vive in un processo suo, `almond.exe --server`, senza finestra: parte con Windows e
//! resta acceso anche ad app chiusa. L'app lo comanda scrivendo le impostazioni, che lui rilegge
//! a ogni richiesta; il server non le scrive mai.

use crate::{commands, db, faces, AppState, FileRef, Library, PREVIEW_SIZE, THUMB_SIZES};
use flate2::{write::GzEncoder, Compression};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Manager, State};

const PORT: u16 = 8430;
const MAX_CONNECTIONS: usize = 64;
const MAX_HEAD: u64 = 16 * 1024;
/// argomento che avvia il solo server, senza finestra
pub const SERVER_ARG: &str = "--server";
const STATE: &str = "/api/stato";
const COOKIE: &str = "almond";
const FOREVER: &str = "private, max-age=31536000, immutable";
const REVALIDATE: &str = "private, no-cache";
const NO_STORE: &str = "no-store";
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
    img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self' https://tiles.openfreemap.org; worker-src 'self'; font-src 'self'; \
    manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const ICON: &[u8] = include_bytes!("../icons/128x128@2x.png");
const LOCKED_PAGE: &str = r#"<!doctype html><html lang="{lang}"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Almond Camera Roll</title><style>:root{color-scheme:light dark}body{font:17px/1.45 -apple-system,system-ui,sans-serif;display:grid;place-content:center;min-height:90vh;margin:0;padding:24px;text-align:center}h1{font-size:22px;margin:0 0 8px}p{margin:0;max-width:320px;opacity:.7}</style><h1>{title}</h1><p>{text}</p></html>"#;
/// lingua, titolo e testo della pagina per un telefono non collegato; la prima vale per le lingue che mancano
const LOCKED_TEXTS: [(&str, &str, &str); 6] = [
    ("en", "Phone not connected", "On the PC, open Almond, choose “Phone…” and scan the QR code again."),
    ("it", "Telefono non collegato", "Sul PC apri Almond, scegli «Telefono…» e inquadra di nuovo il codice QR."),
    ("es", "Teléfono no conectado", "En el PC abre Almond, elige «Teléfono…» y vuelve a escanear el código QR."),
    ("fr", "Téléphone non connecté", "Sur le PC, ouvrez Almond, choisissez « Téléphone… » et scannez à nouveau le code QR."),
    ("de", "Handy nicht verbunden", "Öffne Almond auf dem PC, wähle „Handy …“ und scanne den QR-Code erneut."),
    ("pt", "Celular não conectado", "No PC, abra o Almond, escolha “Celular…” e escaneie o código QR de novo."),
];

// ----------------------------------------------------------------- impostazioni

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Phone {
    enabled: bool,
    token: String,
    port: Option<u16>,
}

#[derive(Default)]
pub struct Server {
    phone: RwLock<Phone>,
    error: Mutex<Option<String>>,
    /// indice già letto: quando il file cambia (l'app ha lavorato) si rilegge
    seen: Mutex<Option<(Stamp, Instant)>>,
    connections: AtomicUsize,
    last_seen: AtomicI64,
    /// chiave usata nell'ultimo accesso: dopo una revoca il conto riparte
    key_seen: Mutex<String>,
    starting: Mutex<()>,
}

impl Server {
    fn seen_by(&self, key: &str) -> i64 {
        if *self.key_seen.lock().unwrap() == key { self.last_seen.load(Ordering::Relaxed) } else { 0 }
    }
}

/// Dimensione e data di indice e WAL. Solo metadati: nessun file resta aperto, così il disco
/// esterno può riposare ed essere rimosso.
type Stamp = [Option<(u64, SystemTime)>; 2];

fn stamp(db: &Path) -> Stamp {
    let of = |p: &Path| std::fs::metadata(p).ok().filter(|m| m.len() > 0).and_then(|m| Some((m.len(), m.modified().ok()?)));
    let mut wal = db.as_os_str().to_owned();
    wal.push("-wal");
    [of(db), of(Path::new(&wal))]
}

#[derive(Serialize)]
pub struct PhoneStatus {
    enabled: bool,
    /// indirizzo con la chiave: va solo nel QR
    url: Option<String>,
    address: Option<String>,
    error: Option<String>,
    last_seen: Option<i64>,
}

fn new_token() -> Result<String, String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// All'avvio dell'app: se l'accesso è attivo, il server deve essere acceso.
pub fn init(app: &AppHandle, phone: Phone) {
    let on = phone.enabled && !phone.token.is_empty();
    *app.state::<AppState>().web.phone.write().unwrap() = phone;
    if on {
        let app = app.clone();
        std::thread::spawn(move || start(&app));
    }
}

/// Salva su disco e solo dopo applica: una revoca non salvata tornerebbe indietro al riavvio.
fn change(state: &AppState, f: impl FnOnce(&mut Phone) -> Result<(), String>) -> Result<(), String> {
    let mut g = state.web.phone.write().unwrap();
    let mut next = g.clone();
    f(&mut next)?;
    let saved = next.clone();
    crate::update_settings(&state.config_dir, move |s| s.phone = saved)?;
    *g = next;
    Ok(())
}

// --------------------------------------------------------- lato app: comanda il server

enum Probe {
    /// ultimo accesso di un telefono
    Ours(i64),
    Foreign,
    Off,
}

/// Chiede al server di questo PC se è acceso.
fn probe(p: &Phone) -> Probe {
    let me = SocketAddr::from((Ipv4Addr::LOCALHOST, p.port.unwrap_or(PORT)));
    let Ok(mut s) = TcpStream::connect_timeout(&me, Duration::from_millis(400)) else { return Probe::Off };
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(1)));
    let ask = format!("GET {STATE} HTTP/1.1\r\nHost: localhost\r\nCookie: {COOKIE}={}\r\nConnection: close\r\n\r\n", p.token);
    let mut answer = String::new();
    if s.write_all(ask.as_bytes()).is_err() || s.take(4096).read_to_string(&mut answer).is_err() {
        return Probe::Foreign;
    }
    match answer.split_once("\r\n\r\nalmond ").and_then(|(_, n)| n.trim().parse().ok()) {
        Some(n) => Probe::Ours(n),
        None => Probe::Foreign,
    }
}

/// Accende il server, se non lo è già, e lo fa partire con Windows.
fn start(app: &AppHandle) {
    let state = app.state::<AppState>();
    let _one = state.web.starting.lock().unwrap_or_else(|e| e.into_inner());
    let p = state.web.phone.read().unwrap().clone();
    let result = launch(&p).and_then(|_| autostart(app, true));
    *state.web.error.lock().unwrap() = result.err();
}

fn launch(p: &Phone) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let busy = || format!("La porta {} è già usata da un altro programma", p.port.unwrap_or(PORT));
    match probe(p) {
        Probe::Ours(_) => return Ok(()),
        Probe::Foreign => return Err(busy()),
        Probe::Off => {}
    }
    let err = |e: std::io::Error| format!("Non riesco ad avviare il server delle foto: {e}");
    let exe = std::env::current_exe().map_err(err)?;
    const DETACHED_PROCESS: u32 = 8;
    let mut cmd = Command::new(&exe);
    cmd.arg(SERVER_ARG).creation_flags(DETACHED_PROCESS);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn().map_err(err)?;
    let limit = Instant::now() + Duration::from_secs(12);
    while Instant::now() < limit {
        std::thread::sleep(Duration::from_millis(150));
        match probe(p) {
            Probe::Ours(_) => return Ok(()),
            Probe::Foreign => return Err(busy()),
            Probe::Off => {}
        }
    }
    Err("Il server delle foto non risponde: disattiva e riattiva l'accesso".into())
}

/// Voce «Esecuzione automatica» dell'utente. In sviluppo non si tocca.
fn autostart(app: &AppHandle, on: bool) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    if cfg!(debug_assertions) {
        return Ok(());
    }
    let key = HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let name = HSTRING::from(app.config().identifier.as_str());
    let r = if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut line: Vec<u16> = vec![b'"' as u16];
        line.extend(HSTRING::from(exe.as_os_str()).iter());
        line.extend(format!("\" {SERVER_ARG}\0").encode_utf16());
        let bytes = (line.len() * 2) as u32;
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_SZ.0, Some(line.as_ptr().cast()), bytes) }
    } else {
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name) } {
            ERROR_FILE_NOT_FOUND => return Ok(()),
            r => r,
        }
    };
    r.ok().map_err(|e| format!("Non riesco a impostare l'avvio con Windows: {e}"))
}

// ----------------------------------------------------------- processo del server

/// Avvio con `--server`: resta acceso finché l'accesso da iPhone è attivo, poi si chiude da solo.
pub fn run_server(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if serve_until_off(&app).is_none() {
            eprintln!("iphone: server chiuso");
        }
        app.exit(0);
    });
}

fn serve_until_off(app: &AppHandle) -> Option<()> {
    let state = app.state::<AppState>();
    let on = || {
        sync_phone(&state);
        let p = state.web.phone.read().unwrap();
        (p.enabled && !p.token.is_empty()).then(|| p.port.unwrap_or(PORT))
    };
    // nelle prove si resta sul PC: aprirsi alla rete fa comparire l'avviso del firewall
    let only_here = std::env::var_os("ALMOND_SOLO_LOCALE").is_some();
    let ip = if only_here { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED };
    // un server appena spento può tenere la porta ancora per un attimo
    let limit = Instant::now() + Duration::from_secs(10);
    let listener = loop {
        match TcpListener::bind((ip, on()?)) {
            Ok(l) => break l,
            Err(_) if Instant::now() < limit => std::thread::sleep(Duration::from_millis(300)),
            Err(_) => return None, // ce n'è già uno acceso, o la porta è di altri
        }
    };
    let handle = app.clone();
    std::thread::Builder::new()
        .name("web".into())
        .spawn(move || {
            for stream in listener.incoming() {
                match stream {
                    Ok(s) => accept(&handle, s),
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        })
        .ok()?;
    while on().is_some() {
        std::thread::sleep(Duration::from_secs(1));
    }
    Some(())
}

/// Rilegge chiave, rete e interruttore. Un file illeggibile lascia tutto com'è.
fn sync_phone(state: &AppState) -> Option<Option<PathBuf>> {
    let s = crate::read_settings(&state.config_dir)?;
    *state.web.phone.write().unwrap() = s.phone;
    Some(s.library)
}

/// Prima di ogni risposta: impostazioni, libreria e indice aggiornati a ciò che ha fatto l'app.
/// La libreria può comparire più tardi, se sta su un disco esterno.
fn refresh(state: &AppState) {
    let Some(root) = sync_phone(state).flatten() else { return };
    let mut seen = state.web.seen.lock().unwrap_or_else(|e| e.into_inner());
    let open = state.lib.read().unwrap().clone().filter(|l| l.root == root);
    let lib = match open {
        Some(l) => l,
        None => match Library::open(root, &state.data_dir) {
            Ok(l) => {
                let l = Arc::new(l);
                *state.lib.write().unwrap() = Some(l.clone());
                *seen = None;
                l
            }
            Err(_) => return,
        },
    };
    let now = stamp(&lib.db);
    if let Some((old, at)) = *seen {
        // durante una scansione l'indice cambia di continuo: basta rileggerlo ogni tanto
        if old == now || at.elapsed() < Duration::from_secs(2) {
            return;
        }
    }
    if state.reload_index().is_ok() {
        state.thumb_mem.clear();
        *seen = Some((now, Instant::now()));
    }
}

// ------------------------------------------------------------------------- rete

/// Indirizzi 100.64.0.0/10, usati da alcune reti private virtuali.
fn is_vpn(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 100 && (64..128).contains(&o[1])
}

/// `local` è l'indirizzo del PC a cui ci si è collegati, `peer` il dispositivo.
fn allowed(local: IpAddr, peer: IpAddr) -> bool {
    let (IpAddr::V4(local), IpAddr::V4(peer)) = (local, peer) else { return false };
    if peer.is_loopback() {
        return true; // il PC stesso
    }
    let lan = |ip: Ipv4Addr| ip.is_private() || ip.is_link_local();
    (lan(local) && lan(peer)) || (is_vpn(local) && is_vpn(peer))
}

/// Indirizzo con cui il PC raggiungerebbe `to`. Con UDP `connect` non spedisce nulla.
fn local_ip(to: Ipv4Addr) -> Option<Ipv4Addr> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((to, 53)).ok()?;
    match s.local_addr().ok()?.ip() {
        IpAddr::V4(ip) => Some(ip),
        IpAddr::V6(_) => None,
    }
}

fn status(state: &AppState) -> PhoneStatus {
    let web = &state.web;
    let p = web.phone.read().unwrap().clone();
    let found = if p.enabled { probe(&p) } else { Probe::Off };
    let last_seen = match found {
        Probe::Ours(n) => Some(n).filter(|n| *n > 0),
        _ => None,
    };
    let on = matches!(found, Probe::Ours(_));
    let stopped = (p.enabled && !on && web.starting.try_lock().is_ok())
        .then(|| "Il server delle foto è fermo: disattiva e riattiva l'accesso".to_string());
    let ip = local_ip(Ipv4Addr::new(8, 8, 8, 8)).filter(|ip| ip.is_private());
    let address = ip.filter(|_| on).map(|ip| format!("http://{ip}:{}", p.port.unwrap_or(PORT)));
    PhoneStatus {
        enabled: p.enabled,
        url: address.as_ref().map(|a| format!("{a}/entra?k={}", p.token)),
        address,
        error: web.error.lock().unwrap().clone().or(stopped),
        last_seen,
    }
}

// ---------------------------------------------------------------------- comandi

#[tauri::command]
pub async fn phone_status(state: State<'_, AppState>) -> Result<PhoneStatus, String> {
    Ok(status(&state))
}

#[tauri::command]
pub async fn phone_set(app: AppHandle, enabled: bool) -> Result<PhoneStatus, String> {
    let state = app.state::<AppState>();
    change(&state, |p| {
        if p.token.is_empty() {
            p.token = new_token()?;
        }
        p.enabled = enabled;
        Ok(())
    })?;
    if enabled {
        start(&app);
    } else {
        let _one = state.web.starting.lock().unwrap_or_else(|e| e.into_inner());
        *state.web.error.lock().unwrap() = autostart(&app, false).err();
        // il server se ne accorge da solo e si chiude
        let p = state.web.phone.read().unwrap().clone();
        let limit = Instant::now() + Duration::from_secs(3);
        while Instant::now() < limit && !matches!(probe(&p), Probe::Off) {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    Ok(status(&state))
}

/// Nuova chiave: i telefoni collegati finora non entrano più.
#[tauri::command]
pub async fn phone_revoke(app: AppHandle) -> Result<PhoneStatus, String> {
    let state = app.state::<AppState>();
    change(&state, |p| {
        p.token = new_token()?;
        Ok(())
    })?;
    Ok(status(&state))
}

// ------------------------------------------------------------------ connessioni

struct Slot<'a>(&'a AtomicUsize);
impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Clone, Copy)]
struct Link {
    local: IpAddr,
    peer: IpAddr,
}

fn accept(app: &AppHandle, stream: TcpStream) {
    let (Ok(local), Ok(peer)) = (stream.local_addr(), stream.peer_addr()) else { return };
    let link = Link { local: local.ip(), peer: peer.ip() };
    let state = app.state::<AppState>();
    if !allowed(link.local, link.peer) {
        return; // si chiude senza rispondere
    }
    if state.web.connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
        state.web.connections.fetch_sub(1, Ordering::SeqCst);
        return;
    }
    let app2 = app.clone();
    let spawned = std::thread::Builder::new().name("web-conn".into()).spawn(move || {
        let state = app2.state::<AppState>();
        let _slot = Slot(&state.web.connections);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| serve(&app2, &state, stream, link)));
    });
    if spawned.is_err() {
        state.web.connections.fetch_sub(1, Ordering::SeqCst);
    }
}

fn serve(app: &AppHandle, state: &AppState, stream: TcpStream, link: Link) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(60)))?;
    stream.set_nodelay(true)?;
    let mut out = stream.try_clone()?;
    let mut input = BufReader::new(stream);
    loop {
        let (req, res) = match read_request(&mut input) {
            Ok(Some(r)) => {
                refresh(state);
                let res = route(app, state, &r, link);
                (r, res)
            }
            Ok(None) => return Ok(()),
            Err(code) => {
                let r = Request { close: true, ..Request::default() };
                (r, Reply::text(code, "Richiesta non valida"))
            }
        };
        send(state, &mut out, &req, res, link)?;
        if req.close {
            return Ok(());
        }
    }
}

#[derive(Default, Debug)]
struct Request {
    head: bool,
    path: String,
    query: String,
    cookie: String,
    language: String,
    range: Option<String>,
    etag: Option<String>,
    gzip: bool,
    close: bool,
}

/// `None` = connessione chiusa. L'errore è il codice da restituire prima di chiudere.
fn read_request(input: &mut impl BufRead) -> Result<Option<Request>, u16> {
    let mut input = input.take(MAX_HEAD);
    let mut line = |first: bool| -> Result<Option<String>, u16> {
        let mut b = Vec::new();
        match input.read_until(b'\n', &mut b) {
            Ok(0) if first => return Ok(None),
            Err(_) if first && b.is_empty() => return Ok(None), // tempo scaduto a connessione ferma
            Err(_) => return Err(408),
            Ok(_) => {}
        }
        if b.pop() != Some(b'\n') {
            return Err(431);
        }
        if b.last() == Some(&b'\r') {
            b.pop();
        }
        String::from_utf8(b).map(Some).map_err(|_| 400)
    };
    let Some(first) = line(true)? else { return Ok(None) };
    let mut it = first.split(' ');
    let (Some(method), Some(target), Some(version), None) = (it.next(), it.next(), it.next(), it.next()) else {
        return Err(400);
    };
    if !version.starts_with("HTTP/1.") || !target.starts_with('/') {
        return Err(400);
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut r = Request {
        head: method == "HEAD",
        path: path.into(),
        query: query.into(),
        close: version == "HTTP/1.0",
        ..Request::default()
    };
    loop {
        let l = line(false)?.ok_or(400u16)?;
        if l.is_empty() {
            break;
        }
        let (name, value) = l.split_once(':').ok_or(400u16)?;
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "cookie" => r.cookie = value.into(),
            "accept-language" => r.language = value.into(),
            "range" => r.range = Some(value.into()),
            "if-none-match" => r.etag = Some(value.into()),
            "accept-encoding" => r.gzip = value.split(',').any(|v| v.split(';').next().unwrap_or("").trim() == "gzip"),
            "connection" => r.close |= value.eq_ignore_ascii_case("close"),
            // la pagina non spedisce mai dati
            "content-length" if value != "0" => return Err(413),
            "transfer-encoding" => return Err(413),
            _ => {}
        }
    }
    if method != "GET" && method != "HEAD" {
        return Err(405);
    }
    Ok(Some(r))
}

enum Body {
    Bytes(Vec<u8>),
    File(PathBuf),
}

struct Reply {
    status: u16,
    mime: String,
    cache: &'static str,
    body: Body,
    extra: Vec<(&'static str, String)>,
}

impl Reply {
    fn new(status: u16, mime: &str, cache: &'static str, body: Vec<u8>) -> Self {
        Reply { status, mime: mime.into(), cache, body: Body::Bytes(body), extra: Vec::new() }
    }
    fn text(status: u16, msg: &str) -> Self {
        Self::new(status, "text/plain; charset=utf-8", NO_STORE, msg.into())
    }
    fn not_found() -> Self {
        Self::text(404, "Non trovato")
    }
    fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.extra.push((name, value.into()));
        self
    }
}

fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        206 => "Partial Content",
        303 => "See Other",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        413 => "Content Too Large",
        416 => "Range Not Satisfiable",
        431 => "Request Header Fields Too Large",
        _ => "Internal Server Error",
    }
}

/// `Ok(None)` = file intero, `Err` = intervallo impossibile.
fn parse_range(h: Option<&str>, len: u64) -> Result<Option<(u64, u64)>, ()> {
    // più intervalli insieme non servono a nessun browser per foto e video: si manda tutto
    let Some(s) = h.and_then(|h| h.strip_prefix("bytes=")).filter(|s| !s.contains(',')) else { return Ok(None) };
    let Some((a, b)) = s.split_once('-') else { return Ok(None) };
    let (a, b) = match (a.trim().parse::<u64>(), b.trim()) {
        (Ok(a), "") => (a, u64::MAX),
        (Ok(a), b) => match b.parse::<u64>() {
            Ok(b) if b >= a => (a, b),
            _ => return Ok(None),
        },
        (Err(_), n) if a.trim().is_empty() => match n.parse::<u64>() {
            Ok(0) => return Err(()),
            Ok(n) => (len.saturating_sub(n), u64::MAX),
            Err(_) => return Ok(None),
        },
        _ => return Ok(None),
    };
    if a >= len {
        return Err(());
    }
    Ok(Some((a, b.min(len - 1))))
}

fn send(state: &AppState, out: &mut TcpStream, req: &Request, mut res: Reply, link: Link) -> std::io::Result<()> {
    let mut source: Option<(std::fs::File, u64)> = None;
    let mut bytes = Vec::new();
    match std::mem::replace(&mut res.body, Body::Bytes(Vec::new())) {
        Body::Bytes(b) => bytes = b,
        Body::File(p) => match std::fs::File::open(&p).and_then(|f| Ok((f.metadata()?.len(), f))) {
            Ok((len, mut f)) => match parse_range(req.range.as_deref(), len) {
                Ok(r) => {
                    res = res.with("Accept-Ranges", "bytes");
                    let (a, n) = match r {
                        Some((a, b)) => {
                            res.status = 206;
                            res = res.with("Content-Range", format!("bytes {a}-{b}/{len}"));
                            (a, b - a + 1)
                        }
                        None => (0, len),
                    };
                    f.seek(SeekFrom::Start(a))?;
                    source = Some((f, n));
                }
                Err(()) => res = Reply::text(416, "").with("Content-Range", format!("bytes */{len}")),
            },
            Err(_) => res = Reply::not_found(),
        },
    }
    let len = source.as_ref().map_or(bytes.len() as u64, |s| s.1);
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nCache-Control: {}\r\nContent-Security-Policy: {CSP}\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Resource-Policy: same-origin\r\n",
        res.status, reason(res.status), res.mime, res.cache
    );
    if res.status != 304 {
        head += &format!("Content-Length: {len}\r\n");
    }
    if res.status == 405 {
        head += "Allow: GET, HEAD\r\n";
    }
    for (k, v) in &res.extra {
        head += &format!("{k}: {v}\r\n");
    }
    head += if req.close { "Connection: close\r\n\r\n" } else { "\r\n" };
    out.write_all(head.as_bytes())?;
    if req.head || res.status == 304 {
        return Ok(());
    }
    let Some((mut f, mut left)) = source else { return out.write_all(&bytes) };
    let mut buf = vec![0u8; 256 * 1024];
    while left > 0 {
        // un video lungo si interrompe appena la chiave viene revocata o il server spento
        if !authorized(state, req, link) {
            return Err(std::io::ErrorKind::ConnectionAborted.into());
        }
        let want = buf.len().min(left as usize);
        let n = f.read(&mut buf[..want])?;
        if n == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        out.write_all(&buf[..n])?;
        left -= n as u64;
    }
    Ok(())
}

// ---------------------------------------------------------------------- accesso

/// Confronto a tempo costante; una chiave vuota non vale mai.
fn same_token(a: &str, b: &str) -> bool {
    !a.is_empty() && a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

fn cookie_token(cookie: &str) -> &str {
    cookie
        .split(';')
        .find_map(|c| c.trim().strip_prefix(COOKIE)?.strip_prefix('='))
        .unwrap_or("")
}

/// Server acceso e dispositivo su una rete ammessa: restituisce la chiave valida.
fn open_key(state: &AppState, link: Link) -> Option<String> {
    let p = state.web.phone.read().unwrap();
    (p.enabled && allowed(link.local, link.peer)).then(|| p.token.clone())
}

fn authorized(state: &AppState, req: &Request, link: Link) -> bool {
    open_key(state, link).is_some_and(|k| same_token(&k, cookie_token(&req.cookie)))
}

// ----------------------------------------------------------------------- pagine

/// Pagina per un telefono non collegato, nella prima lingua del browser che conosciamo.
fn locked(accept: &str) -> Reply {
    let (lang, title, text) = accept
        .split(',')
        .filter_map(|tag| tag.trim().get(..2))
        .find_map(|l| LOCKED_TEXTS.iter().find(|t| t.0.eq_ignore_ascii_case(l)))
        .unwrap_or(&LOCKED_TEXTS[0]);
    let page = LOCKED_PAGE.replace("{lang}", lang).replace("{title}", title).replace("{text}", text);
    Reply::new(401, "text/html; charset=utf-8", NO_STORE, page.into())
}

fn route(app: &AppHandle, state: &AppState, req: &Request, link: Link) -> Reply {
    if req.path == "/icona.png" {
        return Reply::new(200, "image/png", "max-age=86400", ICON.to_vec());
    }
    let Some(key) = open_key(state, link) else { return Reply::text(401, "Accesso spento") };
    if req.path == "/entra" {
        let k = req.query.split('&').find_map(|kv| kv.strip_prefix("k=")).unwrap_or("");
        if !same_token(&key, k) {
            return locked(&req.language);
        }
        return Reply::new(303, "text/plain", NO_STORE, Vec::new())
            .with("Location", "/")
            .with("Set-Cookie", format!("{COOKIE}={key}; Path=/; Max-Age=34560000; HttpOnly; SameSite=Lax"));
    }
    if !same_token(&key, cookie_token(&req.cookie)) {
        return match req.path.as_str() {
            "/" => locked(&req.language),
            _ => Reply::text(401, "Accesso negato"),
        };
    }
    if req.path == STATE {
        // solo per l'app su questo PC
        if !link.peer.is_loopback() {
            return Reply::not_found();
        }
        return Reply::text(200, &format!("almond {}", state.web.seen_by(&key)));
    }
    *state.web.key_seen.lock().unwrap() = key.clone();
    state.web.last_seen.store(chrono::Utc::now().timestamp(), Ordering::Relaxed);

    match req.path.as_str() {
        "/" => page(app, "iphone.html", NO_STORE),
        "/manifest.json" => {
            // l'app sulla schermata Home non condivide i cookie con Safari: entra con la chiave
            let m = serde_json::json!({
                "name": "Almond Camera Roll", "short_name": "Almond", "start_url": format!("/entra?k={key}"), "scope": "/",
                "display": "standalone", "background_color": "#000000", "theme_color": "#000000",
                "icons": [{ "src": "/icona.png", "sizes": "256x256", "type": "image/png" }]
            });
            Reply::new(200, "application/manifest+json", NO_STORE, m.to_string().into_bytes())
        }
        "/api/libreria" => match library_json(state) {
            Ok(b) => {
                let tag = format!("\"{:016x}{}\"", crate::stable_hash_bytes(&b), if req.gzip { "-gz" } else { "" });
                let mut r = Reply::new(200, "application/json", REVALIDATE, Vec::new())
                    .with("ETag", tag.clone())
                    .with("Vary", "Accept-Encoding");
                if req.etag.as_deref().is_some_and(|e| e.split(',').any(|t| t.trim().trim_start_matches("W/") == tag)) {
                    r.status = 304;
                } else if req.gzip {
                    let mut z = GzEncoder::new(Vec::new(), Compression::fast());
                    match z.write_all(&b).and_then(|_| z.finish()) {
                        Ok(b) => r.body = Body::Bytes(b),
                        Err(_) => return Reply::text(500, "Errore"),
                    }
                    r = r.with("Content-Encoding", "gzip");
                } else {
                    r.body = Body::Bytes(b);
                }
                r
            }
            Err(e) => {
                eprintln!("iphone: {e}");
                Reply::text(500, "Libreria non disponibile")
            }
        },
        p => {
            if let Some(name) = p.strip_prefix("/assets/") {
                let ok = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
                if name.is_empty() || name.starts_with('.') || !name.chars().all(ok) {
                    return Reply::not_found();
                }
                return page(app, &format!("assets/{name}"), FOREVER);
            }
            match p.strip_prefix("/foto/").and_then(|p| p.split_once('/')) {
                Some((kind, id)) => match id.parse::<i64>() {
                    Ok(id) => image(app, state, kind, id, &req.query).unwrap_or_else(Reply::not_found),
                    Err(_) => Reply::not_found(),
                },
                None => Reply::not_found(),
            }
        }
    }
}

/// File dell'interfaccia: dentro l'app installata, dalla cartella `dist` in sviluppo.
fn page(app: &AppHandle, path: &str, cache: &'static str) -> Reply {
    let bytes = if tauri::is_dev() {
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../dist").join(path)).ok()
    } else {
        app.asset_resolver().get(path.to_string()).map(|a| a.bytes)
    };
    let mime = match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "json" => "application/json",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    };
    bytes.map_or_else(Reply::not_found, |b| Reply::new(200, mime, cache, b))
}

#[derive(Serialize)]
struct LibraryDto {
    name: String,
    assets: Vec<crate::AssetLite>,
    docs: Vec<commands::SearchDoc>,
    links: Vec<(i64, i64)>,
    persons: Vec<faces::Person>,
    albums: Vec<commands::Album>,
}

/// Tutto quello che serve alla pagina, senza foto nascoste, eliminate o doppie e senza percorsi.
fn library_json(state: &AppState) -> Result<Vec<u8>, String> {
    let lib = state.library()?;
    let conn = state.conn()?;
    let mut assets = crate::assets(&conn)?;
    assets.retain(|a| a.f & (2 | 65536) == 0);
    let seen: HashSet<i64> = assets.iter().map(|a| a.id).collect();
    let mut docs = commands::docs(&conn)?;
    docs.retain(|d| seen.contains(&d.id));
    let mut links = commands::links(&conn)?;
    links.retain(|l| seen.contains(&l.0));
    let mut albums = commands::albums(&conn).map_err(|e| e.to_string())?;
    for a in &mut albums {
        a.ids.retain(|i| seen.contains(i));
    }
    let dto = LibraryDto {
        name: lib.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        assets,
        docs,
        links,
        persons: faces::list(&conn).map_err(|e| e.to_string())?,
        albums,
    };
    serde_json::to_vec(&dto).map_err(|e| e.to_string())
}

/// Esegue sul pool (con COM già pronto) e aspetta. `None` se il lavoro va in errore.
fn on_pool<T: Send + 'static>(pool: &crate::pool::Pool, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    pool.spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv().ok()
}

const VISIBLE: &str = "a.dup=0 AND a.hidden=0 AND a.trashed_at IS NULL";

fn image(app: &AppHandle, state: &AppState, kind: &str, id: i64, query: &str) -> Option<Reply> {
    let lib = state.library().ok()?;
    let conn = db::open(&lib.db).ok()?;
    let seen = |sql: String| conn.query_row(&sql, [id], |_| Ok(())).is_ok();
    if kind == "face" {
        if !seen(format!("SELECT 1 FROM faces f JOIN assets a ON a.id=f.asset_id WHERE f.id=?1 AND {VISIBLE}")) {
            return None;
        }
        let b = std::fs::read(faces::crop_path(&lib, id)).ok()?;
        return Some(Reply::new(200, "image/jpeg", FOREVER, b));
    }
    if !seen(format!("SELECT 1 FROM assets a WHERE a.id=?1 AND {VISIBLE}")) {
        return None;
    }
    drop(conn);
    let f = state.index.read().unwrap().get(&id).cloned()?;
    match kind {
        "thumb" => {
            let want = query.split('&').find_map(|kv| kv.strip_prefix("s=")?.parse::<i32>().ok()).unwrap_or(256);
            let size = *THUMB_SIZES.iter().find(|s| **s >= want).unwrap_or(&512);
            render(app, state, &lib, f, id, size, &size.to_string(), true)
        }
        // le GIF devono muoversi; il resto arriva ridotto, più leggero fuori casa
        "preview" if f.ext == "gif" && !f.cloud && f.edits.is_none() => Some(file_reply(&f.path, REVALIDATE)),
        "preview" => render(app, state, &lib, f, id, PREVIEW_SIZE, "p", false),
        "original" | "scarica" => {
            let handle = app.clone();
            let path = if f.cloud {
                None
            } else if f.edits.is_none() {
                Some(f.path)
            } else {
                // la versione modificata si genera al primo uso
                on_pool(&state.io_pool, move || commands::deliverable(&handle.state::<AppState>(), &lib, id).ok()).flatten()
            }?;
            let r = file_reply(&path, REVALIDATE);
            Some(if kind == "scarica" { r.with("Content-Disposition", disposition(&path)) } else { r })
        }
        _ => None,
    }
}

fn file_reply(path: &Path, cache: &'static str) -> Reply {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    Reply { status: 200, mime: crate::mime_for(&ext).into(), cache, body: Body::File(path.into()), extra: Vec::new() }
}

/// Nome del file per il salvataggio, codificato: non può aggiungere intestazioni.
fn disposition(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"._-".contains(&b);
    let plain: String = name.chars().map(|c| if c.is_ascii() && safe(c as u8) { c } else { '_' }).collect();
    let utf8: String = name.bytes().map(|b| if safe(b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    format!("attachment; filename=\"{plain}\"; filename*=UTF-8''{utf8}")
}

#[allow(clippy::too_many_arguments)]
fn render(app: &AppHandle, state: &AppState, lib: &Arc<Library>, f: FileRef, id: i64, size: i32, tag: &str, thumb: bool) -> Option<Reply> {
    let pool = if thumb { &state.thumb_pool } else { &state.io_pool };
    let (app, lib, tag) = (app.clone(), lib.clone(), tag.to_string());
    let r = on_pool(pool, move || {
        let state = app.state::<AppState>();
        crate::cached_render(&lib, thumb.then_some(&state.thumb_mem), &f, id, size, &tag)
    })?;
    r.status().is_success().then(|| Reply::new(200, "image/jpeg", FOREVER, r.into_body()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }
    fn read(s: &str) -> Result<Option<Request>, u16> {
        read_request(&mut BufReader::new(s.as_bytes()))
    }

    #[test]
    fn networks() {
        let (vpn, vpn2, lan, lan2) = (ip("100.101.1.2"), ip("100.90.3.4"), ip("192.168.1.10"), ip("192.168.1.20"));
        assert!(allowed(lan, lan2));
        assert!(allowed(vpn, vpn2));
        assert!(!allowed(lan, vpn2));
        assert!(!allowed(vpn, lan2));
        assert!(!allowed(lan, ip("8.8.8.8"))); // da internet, mai
        assert!(!allowed(ip("93.40.1.1"), lan2));
        assert!(!allowed(vpn, ip("100.128.0.1"))); // fuori da 100.64.0.0/10
        assert!(allowed(ip("127.0.0.1"), ip("127.0.0.1")));
    }

    #[test]
    fn tokens() {
        let (a, b) = (new_token().unwrap(), new_token().unwrap());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        assert!(same_token(&a, &a) && !same_token(&a, &b) && !same_token("", "") && !same_token(&a, &a[..31]));
        assert_eq!(cookie_token("x=1; almond=abc; y=2"), "abc");
        assert_eq!(cookie_token("almondx=abc"), "");
    }

    #[test]
    fn locked_page_language() {
        let page = |accept: &str| match locked(accept).body {
            Body::Bytes(b) => String::from_utf8(b).unwrap(),
            Body::File(_) => unreachable!(),
        };
        assert!(page("de-DE,de;q=0.9,en;q=0.8").contains("nicht verbunden"));
        assert!(page("ja, pt-BR;q=0.5").contains(r#"lang="pt""#));
        assert!(page("ja").contains("not connected") && page("é").contains("not connected"));
    }

    #[test]
    fn requests() {
        let r = read("GET /foto/thumb/3?s=256 HTTP/1.1\r\nCookie: almond=k\r\nAccept-Encoding: gzip, br\r\nRange: bytes=0-1\r\n\r\n");
        let r = r.unwrap().unwrap();
        assert_eq!((r.path.as_str(), r.query.as_str(), r.cookie.as_str(), r.gzip), ("/foto/thumb/3", "s=256", "almond=k", true));
        assert!(read("").unwrap().is_none());
        assert_eq!(read("POST / HTTP/1.1\r\n\r\n").unwrap_err(), 405);
        assert_eq!(read("GET / HTTP/1.1\r\nContent-Length: 5\r\n\r\nciao!").unwrap_err(), 413);
        assert_eq!(read("GET http://altro/ HTTP/1.1\r\n\r\n").unwrap_err(), 400);
        assert_eq!(read(&format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(20_000))).unwrap_err(), 431);
    }

    #[test]
    fn ranges() {
        assert_eq!(parse_range(None, 10), Ok(None));
        assert_eq!(parse_range(Some("bytes=0-1"), 10), Ok(Some((0, 1))));
        assert_eq!(parse_range(Some("bytes=4-"), 10), Ok(Some((4, 9))));
        assert_eq!(parse_range(Some("bytes=4-99"), 10), Ok(Some((4, 9))));
        assert_eq!(parse_range(Some("bytes=-3"), 10), Ok(Some((7, 9))));
        assert_eq!(parse_range(Some("bytes=10-"), 10), Err(()));
        assert_eq!(parse_range(Some("bytes=-0"), 10), Err(()));
        assert_eq!(parse_range(Some("bytes=0-1,3-4"), 10), Ok(None));
        assert_eq!(parse_range(Some("bytes=0-"), 0), Err(()));
    }

    #[test]
    fn file_names_cannot_add_headers() {
        let d = disposition(Path::new("a \"b\"\r\nX: è.jpg"));
        assert!(!d.contains('\r') && !d.contains('\n') && d.contains("%C3%A8.jpg"));
        assert_eq!(d.matches('"').count(), 2);
    }
}
