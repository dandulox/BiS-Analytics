//! kampfbuch-server – Web-Version für einen vServer.
//!
//! Zeigt dasselbe Webfenster wie kampfbuch.exe und nimmt per
//!   POST /api/upload   (Header: Authorization: Bearer <KAMPFBUCH_TOKEN>)
//! eine auswertung.json an. Ohne externe Pakete; TLS macht ein Reverse-Proxy (Caddy).
//!
//! Umgebung:
//!   KAMPFBUCH_TOKEN    Pflicht, mind. 16 Zeichen – Schlüssel für den Upload
//!   KAMPFBUCH_PORT     Port (Standard 8080)
//!   KAMPFBUCH_BIND     Adresse (Standard 0.0.0.0)
//!   KAMPFBUCH_DATEN    Datenordner (Standard ./daten)
//!   KAMPFBUCH_ANSICHT  optional "name:passwort" – dann ist das Ansehen per Browser-Login geschützt
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{env, fs, thread};

const INDEX: &str = include_str!("../../web/index.html");
const MAX_BODY: usize = 32 * 1024 * 1024;

struct Cfg {
    token: String,
    view_auth: Option<String>, // erwarteter Wert von "Authorization: Basic …"
    data: PathBuf,
}

fn b64(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in input.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// Vergleich ohne frühes Abbrechen (gegen Zeitmessung).
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut d = (a.len() ^ b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        d |= a.get(i).unwrap_or(&0) ^ b.get(i).unwrap_or(&0);
    }
    d == 0
}

fn main() {
    let token = env::var("KAMPFBUCH_TOKEN").unwrap_or_default();
    if token.len() < 16 {
        eprintln!("KAMPFBUCH_TOKEN fehlt oder ist kürzer als 16 Zeichen.");
        std::process::exit(2);
    }
    let port: u16 = env::var("KAMPFBUCH_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8080);
    let bind = env::var("KAMPFBUCH_BIND").unwrap_or_else(|_| "0.0.0.0".into());
    let data = PathBuf::from(env::var("KAMPFBUCH_DATEN").unwrap_or_else(|_| "daten".into()));
    let view_auth = env::var("KAMPFBUCH_ANSICHT").ok().filter(|s| s.contains(':')).map(|s| format!("Basic {}", b64(s.as_bytes())));
    if let Err(e) = fs::create_dir_all(&data) {
        eprintln!("Datenordner {}: {}", data.display(), e);
        std::process::exit(2);
    }
    let current = fs::read_to_string(data.join("auswertung.json")).unwrap_or_else(|_| "{}".into());
    let cfg = Arc::new(Cfg { token, view_auth, data });
    let shared = Arc::new(Mutex::new(current));
    let l = match TcpListener::bind((bind.as_str(), port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Port {}:{} nicht verfügbar: {}", bind, port, e);
            std::process::exit(2);
        }
    };
    println!(
        "kampfbuch-server {} auf {}:{} – Daten: {} – Ansicht {}",
        env!("CARGO_PKG_VERSION"),
        bind,
        port,
        cfg.data.display(),
        if cfg.view_auth.is_some() { "mit Passwort" } else { "offen" }
    );
    for s in l.incoming().flatten() {
        let (c, d) = (cfg.clone(), shared.clone());
        thread::spawn(move || {
            if let Err(e) = handle(s, &c, &d) {
                eprintln!("Verbindung: {}", e);
            }
        });
    }
}

fn respond(s: &mut TcpStream, status: &str, ctype: &str, extra: &str, body: &[u8]) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n{}\r\n",
        status,
        ctype,
        body.len(),
        extra
    );
    s.write_all(head.as_bytes())?;
    s.write_all(body)?;
    s.flush()
}

fn handle(mut s: TcpStream, cfg: &Cfg, data: &Mutex<String>) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(30)))?;
    s.set_write_timeout(Some(Duration::from_secs(30)))?;
    let mut r = BufReader::new(s.try_clone()?);
    let mut first = String::new();
    r.read_line(&mut first)?;
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/").to_string();
    let (mut len, mut auth) = (0usize, String::new());
    let mut head_bytes = 0usize;
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? == 0 {
            break;
        }
        head_bytes += h.len();
        if head_bytes > 16 * 1024 {
            return respond(&mut s, "431 Request Header Fields Too Large", "text/plain; charset=utf-8", "", b"zu lang");
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            match k.trim().to_ascii_lowercase().as_str() {
                "content-length" => len = v.trim().parse().unwrap_or(usize::MAX),
                "authorization" => auth = v.trim().to_string(),
                _ => {}
            }
        }
    }
    let txt = "text/plain; charset=utf-8";
    match (method.as_str(), path.as_str()) {
        ("GET", "/gesund") => respond(&mut s, "200 OK", txt, "", b"ok"),
        ("POST", "/api/upload") => {
            let want = format!("Bearer {}", cfg.token);
            if !same(&auth, &want) {
                thread::sleep(Duration::from_millis(800));
                return respond(&mut s, "401 Unauthorized", txt, "", b"falscher Token");
            }
            if len == 0 || len > MAX_BODY {
                return respond(&mut s, "413 Payload Too Large", txt, "", b"Groesse ungueltig (max. 32 MB)");
            }
            let mut body = vec![0u8; len];
            r.read_exact(&mut body)?;
            let body = match String::from_utf8(body) {
                Ok(b) => b,
                Err(_) => return respond(&mut s, "400 Bad Request", txt, "", b"kein UTF-8"),
            };
            let t = body.trim_start();
            if !t.starts_with('{') || !body.contains("\"kampfbuch-auswertung\"") {
                return respond(&mut s, "400 Bad Request", txt, "", b"keine Kampfbuch-Auswertung");
            }
            let p = cfg.data.join("auswertung.json");
            let tmp = p.with_extension("tmp");
            fs::write(&tmp, &body)?;
            fs::rename(&tmp, &p)?;
            if let Ok(mut d) = data.lock() {
                *d = body;
            }
            respond(&mut s, "200 OK", txt, "", b"gespeichert")
        }
        ("GET", "/") | ("GET", "/index.html") | ("GET", "/api/data") => {
            if let Some(va) = &cfg.view_auth {
                if !same(&auth, va) {
                    return respond(&mut s, "401 Unauthorized", txt, "WWW-Authenticate: Basic realm=\"Kampfbuch\", charset=\"UTF-8\"\r\n", b"Anmeldung noetig");
                }
            }
            if path == "/api/data" {
                let d = data.lock().map(|x| x.clone()).unwrap_or_default();
                respond(&mut s, "200 OK", "application/json; charset=utf-8", "", d.as_bytes())
            } else {
                respond(&mut s, "200 OK", "text/html; charset=utf-8", "", INDEX.as_bytes())
            }
        }
        _ => respond(&mut s, "404 Not Found", txt, "", b"nicht gefunden"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn base64() {
        assert_eq!(b64(b"a:b"), "YTpi");
        assert_eq!(b64(b"ich:geheim1"), "aWNoOmdlaGVpbTE=");
        assert_eq!(b64(b"ab"), "YWI=");
    }
    #[test]
    fn vergleich() {
        assert!(same("Bearer abc", "Bearer abc"));
        assert!(!same("Bearer abc", "Bearer abd"));
        assert!(!same("Bearer ab", "Bearer abc"));
        assert!(!same("", "x"));
    }
}
