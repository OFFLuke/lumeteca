//! Aggiornamento dell'app: chiede a GitHub l'ultima versione pubblicata, ne scarica l'installer,
//! lo confronta con l'impronta SHA-256 dichiarata da GitHub e lo avvia. Non parte mai da solo:
//! è l'interfaccia a chiamare questi comandi.

use crate::{AppState, PROJECT};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const LATEST: &str = "https://api.github.com/repos/OFFLuke/almond-camera-roll/releases/latest";
/// Solo per le prove, e solo decidendolo quando si compila: un finto GitHub su questo PC.
const TEST_SERVER: Option<&str> = option_env!("ALMOND_UPDATE_TEST");
/// Nessun installer di Almond si avvicina a questa dimensione.
const MAX_SIZE: u64 = 500 * 1024 * 1024;

const UNREACHABLE: &str = "Non riesco a controllare gli aggiornamenti: verifica la connessione a Internet";
const INTERRUPTED: &str = "Lo scaricamento dell'aggiornamento si è interrotto: riprova";
const DAMAGED: &str = "Il file dell'aggiornamento non è integro: non è stato installato";
const NOT_STARTED: &str = "Non riesco ad avviare l'aggiornamento: scaricalo dal sito del progetto";

#[derive(Debug, PartialEq)]
struct Release {
    version: String,
    url: String,
    size: u64,
    sha256: String,
}

/// Installer già scaricato e controllato.
#[derive(Default)]
pub struct Updater(Mutex<Option<(PathBuf, String)>>);

#[derive(Serialize, Clone)]
struct Progress {
    done: u64,
    total: u64,
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|n| n.parse().ok());
    let v = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(v)
}

fn newer(latest: &str, current: &str) -> bool {
    matches!((numbers(latest), numbers(current)), (Some(a), Some(b)) if a > b)
}

/// Legge la risposta di GitHub. Accetta solo un installer che stia tra i file del progetto.
fn parse(json: &str, files: &str) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let version = v["tag_name"].as_str()?.strip_prefix('v')?;
    numbers(version)?;
    let asset = v["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| n.ends_with("_x64-setup.exe")))?;
    let url = asset["browser_download_url"].as_str().filter(|u| u.starts_with(files))?;
    let size = asset["size"].as_u64().filter(|s| (1..=MAX_SIZE).contains(s))?;
    let sha256 = asset["digest"].as_str()?.strip_prefix("sha256:")?.to_ascii_lowercase();
    (sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| Release { version: version.into(), url: url.into(), size, sha256 })
}

fn agent() -> ureq::Agent {
    // certificati e cifratura di Windows
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder()
        .https_only(TEST_SERVER.is_none())
        .tls_config(tls)
        .user_agent("Almond-Camera-Roll")
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(3600)))
        .build()
        .new_agent()
}

fn latest() -> Result<Release, String> {
    let (api, files) = match TEST_SERVER {
        Some(s) => (format!("{s}/latest"), format!("{s}/")),
        None => (LATEST.to_string(), format!("{PROJECT}/releases/download/")),
    };
    let json = agent()
        .get(&api)
        .header("Accept", "application/vnd.github+json")
        .call()
        .and_then(|mut r| r.body_mut().read_to_string())
        .map_err(|_| UNREACHABLE)?;
    parse(&json, &files).ok_or_else(|| UNREACHABLE.into())
}

fn hex(digest: impl AsRef<[u8]>) -> String {
    digest.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn file_hash(path: &Path) -> std::io::Result<String> {
    let mut hash = Sha256::new();
    std::io::copy(&mut std::fs::File::open(path)?, &mut hash)?;
    Ok(hex(hash.finalize()))
}

/// Copia al più `size` byte e controlla che siano proprio quelli attesi.
fn save(mut from: impl Read, to: &Path, r: &Release, progress: impl Fn(u64)) -> Result<(), String> {
    let mut file = std::fs::File::create(to).map_err(|_| INTERRUPTED)?;
    let (mut hash, mut done, mut buf) = (Sha256::new(), 0u64, vec![0u8; 64 * 1024]);
    loop {
        let n = from.read(&mut buf).map_err(|_| INTERRUPTED)?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > r.size {
            return Err(DAMAGED.into());
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|_| INTERRUPTED)?;
        progress(done);
    }
    file.sync_all().map_err(|_| INTERRUPTED)?;
    if done < r.size {
        return Err(INTERRUPTED.into());
    }
    if hex(hash.finalize()) == r.sha256 { Ok(()) } else { Err(DAMAGED.into()) }
}

fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join("update")
}

/// All'avvio: l'installer di un aggiornamento già fatto non serve più.
pub fn clean(data_dir: &Path) {
    let _ = std::fs::remove_dir_all(folder(data_dir));
}

/// Versione più nuova di questa, se c'è.
#[tauri::command(async)]
pub fn update_check(app: AppHandle) -> Result<Option<String>, String> {
    let r = latest()?;
    Ok(newer(&r.version, &app.package_info().version.to_string()).then_some(r.version))
}

/// Scarica e controlla l'installer, senza avviarlo.
#[tauri::command(async)]
pub fn update_download(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    // un solo scaricamento alla volta
    let Ok(mut ready) = state.updater.0.try_lock() else { return Err(INTERRUPTED.into()) };
    *ready = None;
    let r = latest()?;
    if !newer(&r.version, &app.package_info().version.to_string()) {
        return Err(UNREACHABLE.into());
    }
    let dir = folder(&state.data_dir);
    std::fs::create_dir_all(&dir).map_err(|_| INTERRUPTED)?;
    let path = dir.join(format!("Almond-{}-setup.exe", r.version));
    let body = agent().get(&r.url).call().map_err(|_| INTERRUPTED)?;
    let last = Mutex::new(Instant::now() - Duration::from_secs(1));
    let done = save(body.into_body().into_reader(), &path, &r, |done| {
        let mut last = last.lock().unwrap();
        if last.elapsed() > Duration::from_millis(150) || done == r.size {
            *last = Instant::now();
            let _ = app.emit("update-progress", Progress { done, total: r.size });
        }
    });
    if let Err(e) = done {
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    *ready = Some((path, r.sha256));
    Ok(())
}

/// Avvia l'installer scaricato e chiude l'app, che si riapre da sola aggiornata.
#[tauri::command(async)]
pub fn update_install(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let ready = state.updater.0.lock().unwrap_or_else(|e| e.into_inner()).take();
    let (path, sha256) = ready.ok_or(NOT_STARTED)?;
    if file_hash(&path).ok().as_deref() != Some(&sha256) {
        return Err(DAMAGED.into());
    }
    // solo la barra di avanzamento, riapri l'app alla fine, tieni le impostazioni
    std::process::Command::new(&path).args(["/P", "/R", "/UPDATE"]).spawn().map_err(|_| NOT_STARTED)?;
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: &str = "https://github.com/OFFLuke/almond-camera-roll/releases/download/";

    fn answer(tag: &str, url: &str, digest: &str) -> String {
        serde_json::json!({ "tag_name": tag, "assets": [
            { "name": "SHA256SUMS.txt", "size": 105, "browser_download_url": format!("{FILES}x") },
            { "name": "Almond-Camera-Roll_1.2.3_x64-setup.exe", "size": 3, "browser_download_url": url, "digest": digest },
        ] })
        .to_string()
    }

    #[test]
    fn compares_versions_as_numbers() {
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("1.0.0", "0.99.99"));
        assert!(!newer("0.3.0", "0.3.0"));
        assert!(!newer("0.2.9", "0.3.0"));
        assert!(!newer("1.0", "0.3.0") && !newer("1.0.0-beta", "0.3.0") && !newer("1.0.0.0", "0.3.0"));
    }

    #[test]
    fn reads_only_a_complete_release_of_the_project() {
        let (url, digest) = (format!("{FILES}v1.2.3/a.exe"), format!("sha256:{}", "AB".repeat(32)));
        let r = parse(&answer("v1.2.3", &url, &digest), FILES).unwrap();
        assert_eq!((r.version.as_str(), r.size, r.sha256), ("1.2.3", 3, "ab".repeat(32)));
        assert_eq!(r.url, url);
        assert!(parse(&answer("v1.2.3", "https://example.com/a.exe", &digest), FILES).is_none());
        assert!(parse(&answer("v1.2.3", &url, ""), FILES).is_none());
        assert!(parse(&answer("v1.2.3", &url, "sha256:12"), FILES).is_none());
        assert!(parse(&answer("latest", &url, &digest), FILES).is_none());
        assert!(parse("{}", FILES).is_none() && parse("<html>", FILES).is_none());
    }

    #[test]
    fn refuses_a_file_that_is_not_the_expected_one() {
        let path = std::env::temp_dir().join(format!("almond-update-{}", std::process::id()));
        let r = Release { version: "1.2.3".into(), url: String::new(), size: 3, sha256: hex(Sha256::digest(b"abc")) };
        assert_eq!(save(&b"abc"[..], &path, &r, |_| {}), Ok(()));
        assert_eq!(file_hash(&path).unwrap(), r.sha256);
        assert_eq!(save(&b"abd"[..], &path, &r, |_| {}), Err(DAMAGED.into()));
        assert_eq!(save(&b"abcd"[..], &path, &r, |_| {}), Err(DAMAGED.into()));
        assert_eq!(save(&b"ab"[..], &path, &r, |_| {}), Err(INTERRUPTED.into()));
        std::fs::remove_file(&path).unwrap();
    }

    /// Con Internet: `cargo test -- --ignored real_release`
    #[test]
    #[ignore]
    fn real_release() {
        let r = latest().unwrap();
        assert!(newer(&r.version, "0.2.0"));
        let path = std::env::temp_dir().join(format!("almond-real-{}", std::process::id()));
        let body = agent().get(&r.url).call().unwrap();
        let done = save(body.into_body().into_reader(), &path, &r, |_| {});
        let _ = std::fs::remove_file(&path);
        assert_eq!(done, Ok(()));
    }
}
