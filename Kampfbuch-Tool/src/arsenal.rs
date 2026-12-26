//! Charakterkarten aus dem offiziellen Arsenal (worldofwarcraft.blizzard.com, Forever).
//! Je Charakter höchstens einmal am Tag abgerufen (curl), Ergebnis in daten\arsenal.lua.
//! Gelesen werden nur Bild, Volk, Klasse, Gilde, Fraktion, Stufe und Gegenstandsstufe.
use crate::value::V;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const FRESH: u64 = 24 * 3600;
const RETRY: u64 = 6 * 3600;

struct State {
    file: PathBuf,
    cache: HashMap<String, V>,
    busy: HashSet<String>,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();
static CHANGED: AtomicBool = AtomicBool::new(false);

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn state(dir: &Path) -> &'static Mutex<State> {
    STATE.get_or_init(|| {
        let file = dir.join("arsenal.lua");
        let mut cache = HashMap::new();
        if let Ok(src) = fs::read_to_string(&file) {
            if let Ok(top) = crate::luasv::parse(&src) {
                for (k, v) in top {
                    if k == "Arsenal" {
                        if let V::Obj(list) = v {
                            for (n, e) in list {
                                cache.insert(n, e);
                            }
                        }
                    }
                }
            }
        }
        Mutex::new(State { file, cache, busy: HashSet::new() })
    })
}

/// Log-Name "Heldin-Lox-Normal-EU" -> (Region, Name, Realm)
pub fn parts(me_name: &str) -> Option<(String, String, String)> {
    let p: Vec<&str> = me_name.split('-').collect();
    if p.len() < 2 {
        return None;
    }
    let region = p.last().map(|r| r.to_lowercase()).filter(|r| r.len() == 2).unwrap_or_else(|| "eu".into());
    Some((region, p[0].to_string(), p[1].to_string()))
}

fn slug(s: &str) -> String {
    let mut o = String::new();
    for b in s.to_lowercase().bytes() {
        if b.is_ascii_alphanumeric() {
            o.push(b as char);
        } else if b == b' ' || b == b'\'' {
            o.push('-');
        } else {
            o.push_str(&format!("%{:02X}", b));
        }
    }
    o
}

pub fn profile_url(me_name: &str) -> Option<String> {
    let (region, name, realm) = parts(me_name)?;
    Some(format!("https://worldofwarcraft.blizzard.com/de-de/forever/{}/armory/character/{}-{}", region, slug(&name), slug(&realm)))
}

/// JSON-Zeichenkette ab `start` lesen (bis zum schließenden Anführungszeichen), \uXXXX auflösen
fn json_str(s: &str, start: usize) -> Option<String> {
    let mut out = String::new();
    let mut it = s[start..].chars();
    while let Some(c) = it.next() {
        match c {
            '"' => return Some(out),
            '\\' => match it.next()? {
                'u' => {
                    let h: String = it.by_ref().take(4).collect();
                    out.push(char::from_u32(u32::from_str_radix(&h, 16).ok()?).unwrap_or('?'));
                }
                'n' => out.push(' '),
                x => out.push(x),
            },
            c => out.push(c),
        }
    }
    None
}

/// Erstes `"name":"…"` innerhalb des Objekts, das mit `anchor` beginnt (verschachtelte Objekte davor werden übersprungen)
fn name_in(s: &str, anchor: &str) -> Option<String> {
    let i = s.find(anchor)? + anchor.len();
    let mut depth = 1i32;
    let b = s.as_bytes();
    let mut j = i;
    while j < b.len() && j < i + 2000 {
        match b[j] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return None;
                }
            }
            b'"' if depth == 1 && s[j..].starts_with("\"name\":\"") => return json_str(s, j + 8),
            _ => {}
        }
        j += 1;
    }
    None
}

fn num_after(s: &str, key: &str, followed_by: &str) -> Option<f64> {
    let mut from = 0;
    while let Some(i) = s[from..].find(key) {
        let k = from + i + key.len();
        let digits: String = s[k..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        if !digits.is_empty() && s[k + digits.len()..].starts_with(followed_by) {
            return digits.parse().ok();
        }
        from = k;
    }
    None
}

fn url_of(s: &str, key: &str) -> Option<String> {
    let a = format!("\"{}\":{{\"url\":\"", key);
    let i = s.find(&a)? + a.len();
    json_str(s, i)
}

/// Charakterseite auswerten
pub fn parse_profile(html: &str) -> Option<V> {
    let avatar = url_of(html, "avatar")?;
    let mut e = V::obj();
    e.set("avatar", avatar.into())
        .set("bild", url_of(html, "main-raw").into())
        .set("volk", name_in(html, "\"race\":{").into())
        .set("klasse", name_in(html, "\"class\":{").into())
        .set("geschlecht", name_in(html, "\"gender\":{").into())
        .set("fraktion", name_in(html, "\"faction\":{").into())
        .set("gilde", name_in(html, "\"guild\":{").into())
        .set("level", num_after(html, "\"level\":", ",\"media\"").into())
        .set("gegenstandsstufe", num_after(html, "\"averageItemLevel\":", ",").into());
    Some(e)
}

fn fetch(url: &str) -> Result<String, String> {
    use std::process::{Command, Stdio};
    let mut c = Command::new("curl");
    c.args(["-sS", "-L", "--fail", "--max-time", "25", "-A", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Kampfbuch"])
        .arg(url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().map_err(|e| format!("curl: {}", e))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn save(st: &State) {
    let v = V::Obj(st.cache.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
    let tmp = st.file.with_extension("tmp");
    let body = format!("-- Charakterkarten aus dem Arsenal (kampfbuch.exe)
Arsenal = {}
", crate::value::to_lua(&v));
    if fs::create_dir_all(st.file.parent().unwrap_or(Path::new("."))).is_ok() && fs::write(&tmp, body).is_ok() {
        let _ = fs::rename(&tmp, &st.file);
    }
}

/// Fehlende oder alte Charakterkarten im Hintergrund holen
pub fn ensure(dir: &Path, names: &[String]) {
    let m = state(dir);
    let mut st = match m.lock() {
        Ok(s) => s,
        Err(_) => return,
    };
    for n in names {
        let due = match st.cache.get(n) {
            None => true,
            Some(v) => {
                let t = v.get("abgerufen").and_then(|x| x.as_f64()).unwrap_or(0.0) as u64;
                let failed = v.get("fehler").is_some();
                now().saturating_sub(t) > if failed { RETRY } else { FRESH }
            }
        };
        if !due || st.busy.contains(n) {
            continue;
        }
        let url = match profile_url(n) {
            Some(u) => u,
            None => continue,
        };
        st.busy.insert(n.clone());
        let (n, m) = (n.clone(), m);
        std::thread::spawn(move || {
            let mut e = match fetch(&url).map(|h| parse_profile(&h)) {
                Ok(Some(v)) => v,
                Ok(None) => {
                    let mut v = V::obj();
                    v.set("fehler", "Charakter im Arsenal nicht gefunden".into());
                    v
                }
                Err(err) => {
                    let mut v = V::obj();
                    v.set("fehler", err.into());
                    v
                }
            };
            e.set("url", url.into()).set("abgerufen", (now() as f64).into());
            if let Ok(mut st) = m.lock() {
                // alte gute Daten bei einem Fehler behalten, nur Zeitpunkt merken
                let keep = e.get("fehler").is_some() && st.cache.get(&n).map(|o| o.get("avatar").is_some()).unwrap_or(false);
                if keep {
                    if let Some(o) = st.cache.get_mut(&n) {
                        o.set("abgerufen", (now() as f64).into());
                    }
                } else {
                    st.cache.insert(n.clone(), e);
                }
                st.busy.remove(&n);
                save(&st);
            }
            CHANGED.store(true, Ordering::SeqCst);
        });
    }
}

pub fn get(dir: &Path, name: &str) -> Option<V> {
    state(dir).lock().ok()?.cache.get(name).cloned()
}

/// Deutscher Klassenname aus dem Arsenal -> Spiel-Kürzel
pub fn class_enum(de: &str) -> Option<&'static str> {
    let d = de.to_lowercase();
    let map: [(&str, &str); 9] = [
        ("druid", "DRUID"), ("schurk", "ROGUE"), ("jäger", "HUNTER"), ("krieger", "WARRIOR"), ("paladin", "PALADIN"),
        ("schaman", "SHAMAN"), ("priester", "PRIEST"), ("magier", "MAGE"), ("hexenmeister", "WARLOCK"),
    ];
    map.iter().find(|(k, _)| d.starts_with(k)).map(|(_, v)| *v)
}

pub fn take_changed() -> bool {
    CHANGED.swap(false, Ordering::SeqCst)
}
