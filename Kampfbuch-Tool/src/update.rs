//! Automatische Updates für Tool und Addon.
//!
//! Neue Versionen liegen als signierte Zip auf GitHub. Installiert wird nur, was mit dem Schlüssel des Entwicklers
//! unterschrieben ist (öffentlicher Teil unten) und eine höhere Version trägt. Es werden keine Daten gesendet.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

pub const VERSION: &str = match option_env!("BISA_TESTVERSION") {
    Some(v) => v, // nur zum Testen des Updates
    None => "1.2.1",
};
const LATEST: &str = "https://github.com/dandulox/BiS-Analytics/releases/latest/download/latest.txt";
const RELEASES: &str = "https://github.com/dandulox/BiS-Analytics/releases/download";
const PUBKEY: &str = "RWTzvVGHdZVksrJUTcuSdPXeCT998rtWKzwwvXSklnP/KJ2+Zg/vnrls";
const MAX_BYTES: u64 = 50_000_000;

/// letzte Meldung fürs Fenster: (Art, Text); Art = "neu" oder "fehler"
static STATUS: Mutex<(String, String)> = Mutex::new((String::new(), String::new()));

pub fn note(art: &str, text: &str) {
    if let Ok(mut s) = STATUS.lock() {
        *s = (art.into(), text.into());
    }
}

pub fn status_json() -> String {
    let (a, t) = STATUS.lock().map(|x| x.clone()).unwrap_or_default();
    let e = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"").replace(['\n', '\r'], " ");
    format!("{{\"version\":\"{}\",\"art\":\"{}\",\"text\":\"{}\"}}", VERSION, e(&a), e(&t))
}

/// "1.2.3" -> Zahlen; alles andere ist ungültig (die Version landet in Adressen und Dateinamen)
pub(crate) fn parse_version(s: &str) -> Option<Vec<u32>> {
    let p: Vec<&str> = s.trim().split('.').collect();
    if p.len() != 3 {
        return None;
    }
    p.iter().map(|x| if !x.is_empty() && x.len() <= 5 && x.bytes().all(|b| b.is_ascii_digit()) { x.parse().ok() } else { None }).collect()
}

pub(crate) fn newer(a: &str, b: &str) -> bool {
    match (parse_version(a), parse_version(b)) {
        (Some(x), Some(y)) => x > y,
        _ => false,
    }
}

/// Programme aus dem Windows-Ordner, ohne Konsolenfenster
fn system(name: &str) -> Command {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let mut c = Command::new(Path::new(&root).join("System32").join(name));
    c.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

fn get(url: &str, secs: u32) -> Result<Vec<u8>, String> {
    let out = system("curl.exe")
        .args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "3"])
        .args(["--max-time", &secs.to_string(), "--max-filesize", &MAX_BYTES.to_string(), url])
        .output()
        .map_err(|e| format!("curl: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(out.stdout)
}

pub(crate) fn verify(data: &[u8], sig: &str, key: &str) -> Result<(), String> {
    let pk = minisign_verify::PublicKey::from_base64(key).map_err(|e| format!("Schlüssel: {}", e))?;
    let s = minisign_verify::Signature::decode(sig).map_err(|e| format!("Signatur: {}", e))?;
    pk.verify(data, &s, false).map_err(|e| format!("Signatur passt nicht: {}", e))
}

pub(crate) fn toc_version(addon: &Path) -> Option<String> {
    let t = fs::read_to_string(addon.join("BiSAnalytics.toc")).ok()?;
    t.lines().find_map(|l| l.strip_prefix("## Version:")).map(|x| x.trim().to_string())
}

/// alle Dateien unter `d`, relativ
fn files(d: &Path, rel: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for e in fs::read_dir(d.join(rel))? {
        let e = e?;
        let r = rel.join(e.file_name());
        if e.file_type()?.is_dir() {
            files(d, &r, out)?;
        } else {
            out.push(r);
        }
    }
    Ok(())
}

fn copy_all(from: &Path, to: &Path, list: &[PathBuf]) -> std::io::Result<()> {
    for r in list {
        let z = to.join(r);
        if let Some(p) = z.parent() {
            fs::create_dir_all(p)?;
        }
        fs::copy(from.join(r), z)?;
    }
    Ok(())
}

/// Addon ersetzen. Die Auswertung (Sync) bleibt; vorher wird gesichert, bei einem Fehler zurückgespielt.
pub(crate) fn install_addon(neu: &Path, addon: &Path, vorher: &Path) -> Result<(), String> {
    let sync = Path::new("Sync");
    let e = |x: std::io::Error| x.to_string();
    let (mut a, mut b) = (Vec::new(), Vec::new());
    files(neu, Path::new(""), &mut a).map_err(e)?;
    files(addon, Path::new(""), &mut b).map_err(e)?;
    a.retain(|r| !r.starts_with(sync) || !addon.join(r).exists());
    b.retain(|r| !r.starts_with(sync));
    let _ = fs::remove_dir_all(vorher);
    copy_all(addon, vorher, &b).map_err(|x| format!("Sicherung: {}", x))?;
    if let Err(x) = copy_all(neu, addon, &a) {
        let _ = copy_all(vorher, addon, &b);
        return Err(format!("Addon: {}", x));
    }
    // Lua-Dateien, die es in der neuen Version nicht mehr gibt (liegen noch in der Sicherung)
    for r in b.iter().filter(|r| !a.contains(r) && r.extension().map(|x| x == "lua").unwrap_or(false)) {
        let _ = fs::remove_file(addon.join(r));
    }
    Ok(())
}

/// Die laufende exe lässt sich unter Windows umbenennen, aber nicht überschreiben.
pub(crate) fn swap_exe(neu: &Path, exe: &Path) -> Result<(), String> {
    let stem = exe.file_stem().and_then(|x| x.to_str()).unwrap_or("BiS-Analytics").to_string();
    let tmp = exe.with_file_name(format!("{}-neu.tmp", stem));
    fs::copy(neu, &tmp).map_err(|x| format!("Tool: {}", x))?;
    for i in 1..=5 {
        let alt = exe.with_file_name(if i == 1 { format!("{}-alt.exe", stem) } else { format!("{}-alt{}.exe", stem, i) });
        let _ = fs::remove_file(&alt);
        if alt.exists() {
            continue; // läuft noch
        }
        if fs::rename(exe, &alt).is_ok() {
            if let Err(x) = fs::rename(&tmp, exe) {
                let _ = fs::rename(&alt, exe);
                let _ = fs::remove_file(&tmp);
                return Err(format!("Tool: {}", x));
            }
            return Ok(());
        }
    }
    let _ = fs::remove_file(&tmp);
    Err("Tool: alte Datei lässt sich nicht umbenennen".into())
}

/// Reste des letzten Updates wegräumen
fn cleanup(exe: &Path) {
    if let Some(stem) = exe.file_stem().and_then(|x| x.to_str()) {
        for s in ["-alt", "-alt2", "-alt3", "-alt4", "-alt5"] {
            let _ = fs::remove_file(exe.with_file_name(format!("{}{}.exe", stem, s)));
        }
    }
}

/// Sucht und installiert. Ok(true) = das Tool selbst wurde ersetzt (neu starten).
pub fn run(wow: &Path, dir: &Path) -> Result<bool, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    cleanup(&exe);
    let addon = wow.join("Interface").join("AddOns").join("BiSAnalytics");
    let txt = String::from_utf8_lossy(&get(LATEST, 6)?).to_string();
    let v = txt.lines().find_map(|l| l.strip_prefix("version=")).map(|x| x.trim().to_string()).unwrap_or_default();
    if parse_version(&v).is_none() {
        return Err("unbekannte Versionsangabe".into());
    }
    let tool_alt = newer(&v, VERSION) && !newer(DONE.lock().map(|x| x.clone()).unwrap_or_default().as_str(), VERSION);
    let addon_alt = toc_version(&addon).map(|x| newer(&v, &x)).unwrap_or(false);
    if !tool_alt && !addon_alt {
        return Ok(false);
    }
    let name = format!("BiSAnalytics-{}.zip", v);
    let zip = get(&format!("{}/v{}/{}", RELEASES, v, name), 90)?;
    let sig = String::from_utf8_lossy(&get(&format!("{}/v{}/{}.minisig", RELEASES, v, name), 10)?).to_string();
    verify(&zip, &sig, PUBKEY)?;

    let up = dir.join("update");
    let neu = up.join("neu");
    let _ = fs::remove_dir_all(&neu);
    fs::create_dir_all(&neu).map_err(|e| e.to_string())?;
    let zp = up.join("paket.zip");
    fs::write(&zp, &zip).map_err(|e| e.to_string())?;
    let ok = system("tar.exe").arg("-xf").arg(&zp).arg("-C").arg(&neu).status().map_err(|e| format!("tar: {}", e))?;
    let _ = fs::remove_file(&zp);
    if !ok.success() {
        return Err("Paket lässt sich nicht entpacken".into());
    }
    let na = neu.join("Interface").join("AddOns").join("BiSAnalytics");
    // die Version steht auch im signierten Paket: kein altes Paket unter neuem Namen
    if toc_version(&na).as_deref() != Some(v.as_str()) {
        return Err("Version im Paket passt nicht".into());
    }
    if addon_alt {
        install_addon(&na, &addon, &up.join("vorher"))?;
    }
    if tool_alt {
        swap_exe(&neu.join("BiS-Analytics-Tool").join("BiS-Analytics.exe"), &exe)?;
        if let Ok(mut d) = DONE.lock() {
            *d = v.clone();
        }
    }
    let _ = fs::remove_dir_all(&neu);
    note("neu", &match (tool_alt, addon_alt) {
        (true, true) => format!("Version {} ist installiert. Im Spiel /reload eingeben und dieses Fenster einmal schließen und neu öffnen.", v),
        (true, false) => format!("Version {} ist installiert. Dieses Fenster einmal schließen und neu öffnen.", v),
        _ => format!("Addon {} ist installiert. Im Spiel /reload eingeben.", v),
    });
    Ok(tool_alt)
}
/// schon ausgetauschte Tool-Version dieser Sitzung
static DONE: Mutex<String> = Mutex::new(String::new());
