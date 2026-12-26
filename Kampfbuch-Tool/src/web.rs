//! Winziger HTTP-Server nur für 127.0.0.1: liefert das Webfenster und die aktuelle Auswertung.
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

const INDEX: &str = include_str!("../web/index.html");

/// Begegnungen fürs Web: Liste, laufende Begegnung, fertige im Speicher (Details), Ordner der gespeicherten
#[derive(Default)]
pub struct RaidApi {
    pub index: String,
    pub live: String,
    pub mem: std::collections::HashMap<String, String>,
    pub dir: std::path::PathBuf,
    pub nett: String,
}

pub fn serve(port: u16, data: Arc<Mutex<String>>, raid: Arc<Mutex<RaidApi>>) -> std::io::Result<()> {
    let l = TcpListener::bind(("127.0.0.1", port))?;
    thread::spawn(move || {
        for s in l.incoming().flatten() {
            let (d, r) = (data.clone(), raid.clone());
            thread::spawn(move || {
                let _ = handle(s, d, r);
            });
        }
    });
    Ok(())
}

/// Details einer Begegnung: aus dem Speicher oder aus daten/begegnungen/<id>.json (nur gültige IDs)
fn encounter_json(raid: &Arc<Mutex<RaidApi>>, id: &str) -> Option<String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    let r = raid.lock().ok()?;
    if let Some(j) = r.mem.get(id) {
        return Some(j.clone());
    }
    std::fs::read_to_string(r.dir.join(format!("{}.json", id))).ok()
}

/// Liste der als vermeidbar (+) bzw. nicht vermeidbar (-) markierten Zauber: daten/vermeidbar.txt
fn avoid_path(raid: &Arc<Mutex<RaidApi>>) -> Option<std::path::PathBuf> {
    let r = raid.lock().ok()?;
    Some(r.dir.parent()?.join("vermeidbar.txt"))
}

pub fn avoid_list(p: &std::path::Path) -> (Vec<String>, Vec<String>) {
    let (mut plus, mut minus) = (Vec::new(), Vec::new());
    if let Ok(t) = std::fs::read_to_string(p) {
        for l in t.lines() {
            let l = l.trim();
            if let Some(x) = l.strip_prefix('+') {
                plus.push(x.trim().to_string());
            } else if let Some(x) = l.strip_prefix('-') {
                minus.push(x.trim().to_string());
            }
        }
    }
    (plus, minus)
}

fn json_list(v: &[String]) -> String {
    format!("[{}]", v.iter().map(|x| format!("\"{}\"", x.replace('\\', "\\\\").replace('"', "\\\""))).collect::<Vec<_>>().join(","))
}

/// %-kodierten Formularwert lesen
fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 2;
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Zauber als vermeidbar markieren: wert=ja|nein|auto
fn set_avoid(p: &std::path::Path, zauber: &str, wert: &str) {
    let z = zauber.trim().replace(['\n', '\r'], "");
    if z.is_empty() || z.len() > 120 {
        return;
    }
    let (mut plus, mut minus) = avoid_list(p);
    plus.retain(|x| x != &z);
    minus.retain(|x| x != &z);
    match wert {
        "ja" => plus.push(z),
        "nein" => minus.push(z),
        _ => {}
    }
    let mut t = String::from("# Vermeidbarer Schaden – vom Webfenster gepflegt. +Zauber = vermeidbar, -Zauber = nicht vermeidbar\n");
    for x in plus {
        t.push_str(&format!("+{}\n", x));
    }
    for x in minus {
        t.push_str(&format!("-{}\n", x));
    }
    let _ = std::fs::write(p, t);
}

fn handle(mut s: TcpStream, data: Arc<Mutex<String>>, raid: Arc<Mutex<RaidApi>>) -> std::io::Result<()> {
    s.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
    let mut buf = [0u8; 4096];
    let n = s.read(&mut buf)?;
    let req = String::from_utf8_lossy(&buf[..n]);
    let path = req.split_whitespace().nth(1).unwrap_or("/");
    let path = path.split('?').next().unwrap_or("/");
    let (status, ctype, body): (&str, &str, String) = match path {
        "/" | "/index.html" => ("200 OK", "text/html; charset=utf-8", INDEX.to_string()),
        "/api/data" => ("200 OK", "application/json; charset=utf-8", data.lock().map(|x| x.clone()).unwrap_or_default()),
        "/api/update" => ("200 OK", "application/json; charset=utf-8", crate::update::status_json()),
        "/api/vermeidbar" => {
            let ap = avoid_path(&raid);
            if req.starts_with("POST") {
                if let Some(body) = req.split("\r\n\r\n").nth(1) {
                    let mut z = String::new();
                    let mut w = String::new();
                    for kv in body.split('&') {
                        let mut it = kv.splitn(2, '=');
                        match (it.next(), it.next()) {
                            (Some("zauber"), Some(v)) => z = url_decode(v),
                            (Some("wert"), Some(v)) => w = url_decode(v),
                            _ => {}
                        }
                    }
                    if let Some(p) = &ap {
                        set_avoid(p, &z, &w);
                    }
                }
            }
            let (plus, minus) = ap.as_deref().map(avoid_list).unwrap_or_default();
            ("200 OK", "application/json; charset=utf-8", format!("{{\"ja\":{},\"nein\":{}}}", json_list(&plus), json_list(&minus)))
        }
        "/api/begegnungen" => ("200 OK", "application/json; charset=utf-8", raid.lock().map(|x| x.index.clone()).unwrap_or_default()),
        "/api/nett" => ("200 OK", "application/json; charset=utf-8", raid.lock().map(|x| if x.nett.is_empty() { "{}".to_string() } else { x.nett.clone() }).unwrap_or_default()),
        "/api/live" => ("200 OK", "application/json; charset=utf-8", raid.lock().map(|x| if x.live.is_empty() { "null".to_string() } else { x.live.clone() }).unwrap_or_default()),
        p if p.starts_with("/api/begegnung/") => match encounter_json(&raid, &p["/api/begegnung/".len()..]) {
            Some(j) => ("200 OK", "application/json; charset=utf-8", j),
            None => ("404 Not Found", "text/plain; charset=utf-8", "unbekannte Begegnung".into()),
        },
        _ => ("404 Not Found", "text/plain; charset=utf-8", "nicht gefunden".into()),
    };
    let head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        status,
        ctype,
        body.len()
    );
    s.write_all(head.as_bytes())?;
    s.write_all(body.as_bytes())?;
    s.flush()
}
