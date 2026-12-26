//! kampfbuch – liest Logs\WoWCombatLog*.txt von WoW Forever, wertet den eigenen Schaden aus,
//! zeigt ein Webfenster (http://127.0.0.1:8738) und schreibt die Auswertung
//!   - nach daten\auswertung.json (für Claude / andere Programme) und
//!   - nach Interface\AddOns\BiSAnalytics\Sync\Auswertung.lua (fürs Addon, sichtbar nach /reload).
mod analyze;
mod arsenal;
mod berater;
mod items;
mod luasv;
mod parse;
pub mod raid;
pub mod nett;
mod rollen;
mod report;
pub mod update;
mod value;
mod web;
#[cfg(test)]
mod tests;

use analyze::{Analyzer, Multi};
use report::{Limits, Stands};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use value::V;

const DEFAULT_WOW: &str = r"C:\Program Files (x86)\World of Warcraft\_forever_";
const FORMAT_VERSION: u64 = 1;

/// Programm-Optionen (von kampfbuch.exe und der Desktop-App gemeinsam genutzt).
pub struct Opts {
    pub wow: PathBuf,
    pub port: u16,
    pub once: bool,
    pub web: bool,
    pub sync: bool,
    /// Schaden der Gruppenmitglieder mitzählen
    pub gruppe: bool,
    /// Charakterkarten aus dem Blizzard-Arsenal holen (einmal am Tag je Charakter)
    pub arsenal: bool,
    /// auch Begegnungen der Gruppe und Open-World-Rangliste rechnen (nur für den eigenen Server)
    pub voll: bool,
    pub log: Option<PathBuf>,
    /// Ziel für den Upload zum eigenen Server (Standard: aus)
    pub upload: Option<String>,
    /// Upload-Token; sonst Umgebungsvariable KAMPFBUCH_TOKEN
    pub upload_token: Option<String>,
}

/// Ordner mit procs.txt / daten\ (auch aus target\release\ oder app\src-tauri\target\release\ heraus).
pub fn tool_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let start = exe.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    let mut d = start.clone();
    for _ in 0..6 {
        if d.join("procs.txt").exists() {
            return d;
        }
        match d.parent() {
            Some(p) => d = p.to_path_buf(),
            None => break,
        }
    }
    let mut d = start;
    for _ in 0..3 {
        if d.join("Cargo.toml").exists() || d.join("procs.txt").exists() {
            return d;
        }
        match d.parent() {
            Some(p) => d = p.to_path_buf(),
            None => break,
        }
    }
    exe.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
}

/// Befehlszeile auswerten (ohne Programmnamen).
pub fn parse_args(a: &[String]) -> Opts {
    let td = tool_dir();
    let guess = td.parent().map(Path::to_path_buf).filter(|p| p.join("Interface").exists());
    let mut o = Opts {
        wow: guess.unwrap_or_else(|| PathBuf::from(DEFAULT_WOW)),
        port: 8738,
        once: false,
        web: true,
        sync: true,
        gruppe: true,
        arsenal: true,
        voll: false,
        log: None,
        upload: None,
        upload_token: None,
    };
    let arg = |i: usize| -> String {
        a.get(i).cloned().unwrap_or_else(|| {
            eprintln!("Option {} braucht einen Wert.", a[i - 1]);
            std::process::exit(2)
        })
    };
    let mut i = 0;
    while i < a.len() {
        match a[i].as_str() {
            "einmal" | "--einmal" | "once" => o.once = true,
            "--wow" => {
                i += 1;
                o.wow = PathBuf::from(arg(i));
            }
            "--port" => {
                i += 1;
                o.port = arg(i).parse().unwrap_or(8738);
            }
            "--log" => {
                i += 1;
                o.log = Some(PathBuf::from(arg(i)));
            }
            "--upload" => {
                i += 1;
                o.upload = Some(arg(i));
            }
            "--upload-token" => {
                i += 1;
                o.upload_token = Some(arg(i));
            }
            "--kein-web" => o.web = false,
            "--kein-sync" => o.sync = false,
            "--keine-gruppe" => o.gruppe = false,
            "--kein-arsenal" => o.arsenal = false,
            "--voll" => o.voll = true,
            "--kein-update" => {} // wertet die App aus
            "-h" | "--help" | "hilfe" => {
                println!("kampfbuch [einmal] [--wow <Ordner>] [--log <Datei>] [--port 8738] [--kein-web] [--kein-sync] [--keine-gruppe] [--kein-arsenal] [--voll] [--upload <url>] [--upload-token <token>]");
                println!("  --upload: schickt auswertung.json an den eigenen Server (Token aus KAMPFBUCH_TOKEN). Standard: aus.");
                std::process::exit(0);
            }
            x => eprintln!("Unbekannte Option: {}", x),
        }
        i += 1;
    }
    o
}

fn now_utc() -> (i64, String) {
    let s = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (y, _, _) = parse::civil_from_days(s.div_euclid(86400));
    (y, parse::fmt_time(s as f64) + " UTC")
}

struct Tail {
    path: PathBuf,
    offset: u64,
    rest: String,
}

fn log_files(o: &Opts) -> Vec<PathBuf> {
    if let Some(l) = &o.log {
        return vec![l.clone()];
    }
    let mut v: Vec<PathBuf> = fs::read_dir(o.wow.join("Logs"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    let n = p.file_name().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
                    n.starts_with("wowcombatlog") && n.ends_with(".txt")
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Neue Zeilen aller Logdateien einlesen. Liefert (geändert, neu_aufbauen)
fn pump(o: &Opts, tails: &mut Vec<Tail>, an: &mut Multi, year: i64) -> (bool, bool) {
    let mut changed = false;
    for p in log_files(o) {
        if !tails.iter().any(|t| t.path == p) {
            tails.push(Tail { path: p.clone(), offset: 0, rest: String::new() });
        }
    }
    for t in tails.iter_mut() {
        let len = fs::metadata(&t.path).map(|m| m.len()).unwrap_or(0);
        if len < t.offset {
            return (true, true); // Datei gekürzt/ersetzt -> alles neu
        }
        if len == t.offset {
            continue;
        }
        let mut f = match fs::File::open(&t.path) {
            Ok(f) => f,
            Err(_) => continue,
        };
        if f.seek(SeekFrom::Start(t.offset)).is_err() {
            continue;
        }
        let mut buf = Vec::new();
        if f.take(len - t.offset).read_to_end(&mut buf).is_err() {
            continue;
        }
        t.offset = len;
        let text = String::from_utf8_lossy(&buf);
        let mut all = std::mem::take(&mut t.rest);
        all.push_str(&text);
        let complete = all.ends_with('\n');
        let mut lines: Vec<&str> = all.split('\n').collect();
        let last = lines.pop().unwrap_or("");
        if !complete {
            t.rest = last.to_string();
        }
        for l in lines {
            let l = l.trim_end_matches('\r');
            if l.is_empty() {
                continue;
            }
            match parse::parse_line(l, year) {
                Some(line) => an.feed(&line),
                None => an.bad_lines += 1,
            }
            changed = true;
        }
    }
    (changed, false)
}

fn sv_files(o: &Opts) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(rd) = fs::read_dir(o.wow.join("WTF").join("Account")) {
        for e in rd.flatten() {
            // BiSAnalytics = neues Addon, WieDollHaut = alter Name (bis zum ersten Start des neuen)
            for n in ["BiSAnalytics.lua", "WieDollHaut.lua"] {
                let p = e.path().join("SavedVariables").join(n);
                if p.exists() {
                    v.push(p);
                }
            }
        }
    }
    v
}

fn mtime(p: &Path) -> u64 {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn load_stands(o: &Opts, name: Option<&str>, guid: Option<&str>, class: Option<&str>) -> (Option<Stands>, Option<String>) {
    let mut files = sv_files(o);
    // neues Addon immer zuerst: die Datei des alten wird beim Ausloggen weitergeschrieben, ist inhaltlich aber stehen geblieben
    files.sort_by_key(|p| (p.ends_with("WieDollHaut.lua"), std::cmp::Reverse(mtime(p))));
    for p in files {
        let src = match fs::read_to_string(&p) {
            Ok(s) => s,
            Err(_) => continue,
        };
        match luasv::parse(&src) {
            Ok(list) => {
                for (k, v) in list {
                    if k == "BiSAnalyticsDB" || k == "WieDollHautDB" {
                        if let Some(mut s) = report::stands_from_sv(&v, name, guid, class) {
                            let fac = s
                                .timeline
                                .last()
                                .and_then(|(_, id, _)| s.info.get(id))
                                .and_then(|i| i.get("faction"))
                                .and_then(|x| x.as_str())
                                .map(|x| x.to_string());
                            s.preise = wlp_prices(&p, fac.as_deref());
                            return (Some(s), Some(p.display().to_string()));
                        }
                    }
                }
            }
            Err(e) => eprintln!("SavedVariables nicht lesbar ({}): {}", p.display(), e),
        }
    }
    (None, None)
}

/// AH-Preise aus den SavedVariables von „Was letzte Preis?“ (gleicher Ordner), nur gelesen.
/// Je Item: Durchschnitt, sonst Marktpreis, sonst günstigstes Angebot (Kupfer je Stück).
/// Zwischengespeichert, solange sich die Datei nicht ändert.
fn wlp_prices(sv: &Path, faction: Option<&str>) -> HashMap<u64, f64> {
    static CACHE: Mutex<Option<(PathBuf, Option<std::time::SystemTime>, String, HashMap<u64, f64>)>> = Mutex::new(None);
    let p = match sv.parent() {
        Some(d) => d.join("WasLetztePreis.lua"),
        None => return HashMap::new(),
    };
    let mt = fs::metadata(&p).and_then(|m| m.modified()).ok();
    let fac = faction.unwrap_or("").to_string();
    if let Ok(c) = CACHE.lock() {
        if let Some((cp, cm, cf, map)) = c.as_ref() {
            if *cp == p && *cm == mt && *cf == fac {
                return map.clone();
            }
        }
    }
    let mut out = HashMap::new();
    if let Ok(src) = fs::read_to_string(&p) {
        if let Ok(list) = luasv::parse(&src) {
            for (k, v) in list {
                if k != "WasLetztePreisDB" {
                    continue;
                }
                if let Some(V::Obj(markets)) = v.get("markets") {
                    // passender Markt: "Realm|Fraktion"; sonst der mit den meisten Preisen
                    let pick = markets
                        .iter()
                        .filter(|(mk, _)| fac.is_empty() || mk.ends_with(&format!("|{}", fac)))
                        .max_by_key(|(_, m)| match m.get("items") {
                            Some(V::Obj(i)) => i.len(),
                            _ => 0,
                        });
                    if let Some((_, m)) = pick {
                        if let Some(V::Obj(items)) = m.get("items") {
                            for (id, e) in items {
                                let val = ["a", "m", "p"].iter().find_map(|f| e.get(f).and_then(|x| x.as_f64()).filter(|x| *x > 0.0));
                                if let (Ok(id), Some(val)) = (id.parse::<u64>(), val) {
                                    out.insert(id, val);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if let Ok(mut c) = CACHE.lock() {
        *c = Some((p, mt, fac, out.clone()));
    }
    out
}

fn proc_ids(td: &Path) -> HashSet<u64> {
    let mut s = HashSet::new();
    if let Ok(t) = fs::read_to_string(td.join("procs.txt")) {
        for l in t.lines() {
            let l = l.split('#').next().unwrap_or("").trim();
            if let Ok(n) = l.parse() {
                s.insert(n);
            }
        }
    }
    s
}

fn write_atomic(p: &Path, content: &str) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d)?;
    }
    let tmp = p.with_extension("tmp");
    fs::write(&tmp, content)?;
    fs::rename(&tmp, p)
}

struct Out {
    json: String,
    lua: String,
}

type StandsMap = HashMap<String, (Option<Stands>, Option<String>)>;

fn short_name(n: &str) -> String {
    n.split('-').next().unwrap_or(n).to_string()
}

fn char_entry(a: &Analyzer, st: Option<&Stands>, active: bool, data_dir: &Path) -> V {
    let name = a.me_name.clone().unwrap_or_default();
    let mut e = V::obj();
    e.set("schluessel", name.as_str().into())
        .set("name", short_name(&name).into())
        .set("kaempfe", ((a.fights.len() + a.cur.is_some() as usize) as u64).into())
        .set("zuletzt", (if a.last_t > 0.0 { parse::fmt_time(a.last_t) } else { String::new() }).into())
        .set("aktiv", active.into())
        .set("arsenalUrl", arsenal::profile_url(&name).into());
    if let Some(ar) = arsenal::get(data_dir, &name) {
        e.set("arsenal", ar);
    }
    if let Some(s) = st {
        if let Some((_, id, lvl)) = s.timeline.last() {
            e.set("level", lvl.map(|x| x as u64).into());
            if let Some(c) = s.info.get(id).and_then(|i| i.get("class")) {
                e.set("klasse", c.clone());
            }
        }
    }
    e
}

/// Kernzahlen für die Charakterauswahl: DPS, Kämpfe, Kampfzeit, Krit, stärkste Fähigkeit, bester Kampf
fn kennzahlen(r: &V) -> V {
    let mut k = V::obj();
    let g = match r.get("gesamt") {
        Some(g) => g,
        None => return k,
    };
    let n = |v: &V, key: &str| v.get(key).and_then(|x| x.as_f64()).unwrap_or(0.0);
    for key in ["dps", "kaempfe", "dauer", "schaden"] {
        k.set(key, n(g, key).into());
    }
    if let Some(V::Arr(fs)) = g.get("faehigkeiten") {
        let (mut hits, mut crits, mut maxhit) = (0.0, 0.0, 0.0);
        for f in fs {
            hits += n(f, "treffer");
            crits += n(f, "krits");
            if n(f, "max") > maxhit {
                maxhit = n(f, "max");
            }
        }
        if hits + crits > 0.0 {
            k.set("kritQuote", (((crits / (hits + crits)) * 1000.0).round() / 1000.0).into());
        }
        k.set("groessterTreffer", maxhit.into());
        if let Some(top) = fs.iter().filter(|f| f.get("art").and_then(|x| x.as_str()) != Some("nahkampf")).max_by(|a, b| n(a, "schaden").partial_cmp(&n(b, "schaden")).unwrap()) {
            k.set("topFaehigkeit", top.get("name").cloned().unwrap_or(V::Null))
                .set("topId", top.get("id").cloned().unwrap_or(V::Null))
                .set("topAnteil", top.get("anteil").cloned().unwrap_or(V::Null));
        }
    }
    if let Some(V::Arr(ks)) = r.get("kaempfe") {
        let best = ks.iter().filter(|f| n(f, "dauer") >= 10.0).map(|f| n(f, "dps")).fold(0.0, f64::max);
        if best > 0.0 {
            k.set("besterKampfDps", best.into());
        }
        let elite = ks.iter().filter(|f| matches!(f.get("elite"), Some(V::Bool(true)))).count();
        k.set("eliteKaempfe", (elite as u64).into());
        if let Some(z) = ks.first().and_then(|f| f.get("zone")) {
            k.set("zone", z.clone());
        }
    }
    k
}

fn render(o: &Opts, multi: &Multi, stands: &StandsMap, procs: &HashSet<u64>, files: &[PathBuf]) -> Out {
    let (_, now) = now_utc();
    let meta = |sync: bool, sv_path: Option<&String>| {
        let mut m = V::obj();
        m.set("format", "kampfbuch-auswertung".into())
            .set("formatVersion", FORMAT_VERSION.into())
            .set("erzeugtUtc", now.as_str().into())
            .set("zeitBasis", "Ortszeit des Spiel-PCs (wie im Kampflog), ohne Zeitzone".into())
            .set(
                "quelle",
                V::Obj(vec![
                    ("logs".into(), V::Arr(files.iter().map(|p| V::Str(p.display().to_string())).collect())),
                    ("savedVariables".into(), sv_path.cloned().into()),
                ]),
            );
        if !sync {
            m.set(
                "hinweise",
                V::Arr(vec![
                    "Kampf = eigene Schadensereignisse ohne Pause > 8 s; Dauer = erster bis letzter Treffer (mind. 1 s).".into(),
                    "kritQuote/durchschnitt beziehen sich auf gelandete Treffer; trefferQuote = gelandet / (gelandet + verfehlt).".into(),
                    "Procs: Schaden von Zaubern, die nie selbst gewirkt wurden (nicht körperlich), Auren von mir auf mir ohne eigenen Zauber, Extra-Angriffe. proTreffer = Anzahl / Nahkampftreffer.".into(),
                    "level/angriffskraft stammen aus dem erweiterten Kampflog (Einheiteninfo); Stat-Stände (Stärke, Krit, Waffen-DPS, Ausrüstung) aus den SavedVariables des Addons „BiS Analytics“ (BiSAnalytics).".into(),
                    "Mehrere Charaktere: oben steht der zuletzt gespielte, die anderen unter „andere“ (Schlüssel = Name aus dem Kampflog; in der Sync-Datei die GUID), Übersicht in „charaktere“.".into(),
                ]),
            );
        }
        m
    };
    let empty = Analyzer::default();
    let active_idx = multi.cur;
    let main = multi.active().unwrap_or(&empty);
    let st_of = |a: &Analyzer| a.me_name.as_ref().and_then(|n| stands.get(n));
    let main_st = st_of(main);
    let mut full = report::build(main, main_st.and_then(|x| x.0.as_ref()), procs, &Limits { fights: 300, abilities: 60, verlauf: 40 }, meta(false, main_st.and_then(|x| x.1.as_ref())));
    let mut small = report::build(main, main_st.and_then(|x| x.0.as_ref()), procs, &Limits { fights: 40, abilities: 25, verlauf: 0 }, meta(true, None));
    let mut list = Vec::new();
    let mut others_full = Vec::new();
    let mut others_small = Vec::new();
    for (i, a) in multi.chars.iter().enumerate() {
        let name = match &a.me_name {
            Some(n) => n.clone(),
            None => continue,
        };
        let st = st_of(a);
        let mut entry = char_entry(a, st.and_then(|x| x.0.as_ref()), Some(i) == active_idx, &tool_dir().join("daten"));
        if Some(i) == active_idx {
            entry.set("kennzahlen", kennzahlen(&full));
            list.push(entry);
            continue;
        }
        let mut rep = report::build(a, st.and_then(|x| x.0.as_ref()), procs, &Limits { fights: 300, abilities: 60, verlauf: 40 }, meta(false, st.and_then(|x| x.1.as_ref())));
        if let Some(b) = st.and_then(|x| x.0.as_ref()).and_then(|x| x.bis_listen.clone()) {
            rep.set("bisListen", b);
        }
        if let Some(b) = st.and_then(|x| x.0.as_ref()).and_then(|x| x.angelegt.clone()) {
            rep.set("angelegt", b);
        }
        if let Some(b) = st.and_then(|x| x.0.as_ref()).and_then(|x| x.set_boni.clone()) {
            rep.set("setBoni", b);
        }
        entry.set("kennzahlen", kennzahlen(&rep));
        list.push(entry);
        others_full.push((name.clone(), rep));
        others_small.push((a.me.clone().unwrap_or_else(|| short_name(&name)), report::build(a, st.and_then(|x| x.0.as_ref()), procs, &Limits { fights: 40, abilities: 25, verlauf: 0 }, meta(true, None))));
    }
    full.set("charaktere", V::Arr(list.clone())).set("andere", V::Obj(others_full));
    small.set("charaktere", V::Arr(list)).set("andere", V::Obj(others_small));
    // BiS-Listen aus dem Addon: nur fürs Fenster, nicht zurück in die Sync-Datei
    if let Some(b) = main_st.and_then(|x| x.0.as_ref()).and_then(|x| x.bis_listen.clone()) {
        full.set("bisListen", b);
    }
    if let Some(b) = main_st.and_then(|x| x.0.as_ref()).and_then(|x| x.angelegt.clone()) {
        full.set("angelegt", b);
    }
    if let Some(b) = main_st.and_then(|x| x.0.as_ref()).and_then(|x| x.set_boni.clone()) {
        full.set("setBoni", b);
    }
    let _ = o;
    Out {
        json: value::to_json(&full, true),
        lua: format!(
            "-- Automatisch erzeugt von kampfbuch.exe ({}). Nicht von Hand ändern.\n-- Das Addon liest diese Datei beim Einloggen bzw. /reload.\nBiSAnalyticsSync = {}\n",
            now,
            value::to_lua(&small)
        ),
    }
}

const UPLOAD_EVERY: Duration = Duration::from_secs(15);

/// Schickt `json` per curl an den eigenen Server. Der Token geht über stdin als Header,
/// steht also nicht in der Befehlszeile. Die Daten kommen aus einer eigenen Kopie (upload.json),
/// damit das Ersetzen von auswertung.json nie an einer offenen Datei scheitert.
fn upload(url: &str, token: &str, snapshot: &Path, json: &str) -> Result<String, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    write_atomic(snapshot, json).map_err(|e| format!("{}: {}", snapshot.display(), e))?;
    let mut c = Command::new("curl");
    c.args(["-sS", "--fail-with-body", "--max-time", "60", "-X", "POST", "-H", "Content-Type: application/json", "-H", "@-", "--data-binary"])
        .arg(format!("@{}", snapshot.display()))
        .arg(url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: kein Konsolenblitzen in der App
    }
    let mut ch = c.spawn().map_err(|e| format!("curl nicht startbar: {}", e))?;
    if let Some(mut si) = ch.stdin.take() {
        let _ = si.write_all(format!("Authorization: Bearer {}\n", token).as_bytes());
    }
    let out = ch.wait_with_output().map_err(|e| e.to_string())?;
    let txt = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() {
        Ok(txt)
    } else {
        Err(format!("{} {}", String::from_utf8_lossy(&out.stderr).trim(), txt).trim().to_string())
    }
}

fn upload_target(o: &Opts) -> Option<(String, String)> {
    let url = o.upload.clone()?;
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        eprintln!("--upload: Adresse muss mit https:// beginnen ({}). Upload aus.", url);
        return None;
    }
    let token = o.upload_token.clone().or_else(|| std::env::var("KAMPFBUCH_TOKEN").ok()).unwrap_or_default();
    if token.trim().is_empty() {
        eprintln!("--upload: kein Token (Umgebungsvariable KAMPFBUCH_TOKEN oder --upload-token). Upload aus.");
        return None;
    }
    let local = url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost");
    if url.starts_with("http://") && !local {
        eprintln!("Warnung: Upload ohne HTTPS – der Token geht unverschlüsselt durchs Netz.");
    }
    Some((url, token.trim().to_string()))
}

/// Hauptschleife: Logs lesen, auswerten, Dateien schreiben, Webfenster füttern, optional hochladen.
pub fn run(o: Opts) {
    let td = tool_dir();
    let data_dir = td.join("daten");
    let addons = o.wow.join("Interface").join("AddOns");
    let sync_path = addons.join("BiSAnalytics").join("Sync").join("Auswertung.lua");
    // altes Addon weiter versorgen, solange es noch da ist (bis zum Neustart des Spiels läuft noch dieses)
    let sync_alt = addons.join("WieDollHaut").join("Sync").join("Auswertung.lua");
    let (year, _) = now_utc();
    let procs = proc_ids(&td);

    println!("BiS Analytics – Tool {} – WoW-Ordner: {}", update::VERSION, o.wow.display());
    let files = log_files(&o);
    if files.is_empty() {
        println!("Noch keine Kampflog-Datei in {}\\Logs. Im Spiel /combatlog eingeben (Aufzeichnung an).", o.wow.display());
    }

    let shared = Arc::new(Mutex::new(String::from("{}")));
    let enc_dir = data_dir.join("begegnungen");
    let raid_api = Arc::new(Mutex::new(web::RaidApi { dir: enc_dir.clone(), ..Default::default() }));
    let mut enc_stored = raid::scan_dir(&enc_dir);
    let nett_path = data_dir.join("nett.json");
    let nett_stored = nett::load(&nett_path);
    let mut raid_seen = (usize::MAX, 0.0f64);
    if o.web && !o.once {
        match web::serve(o.port, shared.clone(), raid_api.clone()) {
            Ok(()) => println!("Webfenster: http://127.0.0.1:{}", o.port),
            Err(e) => eprintln!("Webfenster konnte nicht starten (Port {}): {}", o.port, e),
        }
    }

    let mut an = Multi::new(o.gruppe);
    an.schlank = !o.voll;
    an.raid.out_dir = Some(enc_dir.clone());
    let mut tails: Vec<Tail> = Vec::new();
    let mut last_json = String::new();
    let mut sv_m = 0u64;
    let mut stands: StandsMap = HashMap::new();
    let mut last_write = Instant::now() - Duration::from_secs(60);
    let mut dirty = true;
    let up = upload_target(&o);
    if let Some((u, _)) = &up {
        println!("Upload an: {} (höchstens alle {} s)", u, UPLOAD_EVERY.as_secs());
    }
    let snapshot = data_dir.join("upload.json");
    let up_busy = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut up_pending: Option<String> = None;
    let mut up_last = Instant::now() - UPLOAD_EVERY;

    loop {
        let (ch, rebuild) = pump(&o, &mut tails, &mut an, year);
        if rebuild {
            println!("Logdatei wurde ersetzt – lese neu ein.");
            an = Multi::new(o.gruppe);
            an.schlank = !o.voll;
            an.raid.out_dir = Some(enc_dir.clone());
            enc_stored = raid::scan_dir(&enc_dir);
            tails.clear();
            continue;
        }
        dirty |= ch;
        let m = sv_files(&o).iter().map(|p| mtime(p)).max().unwrap_or(0);
        let names: Vec<String> = an.chars.iter().filter_map(|a| a.me_name.clone()).collect();
        if o.arsenal {
            arsenal::ensure(&data_dir, &names);
        }
        dirty |= arsenal::take_changed();
        if m != sv_m || names.iter().any(|n| !stands.contains_key(n)) {
            sv_m = m;
            stands.clear();
            for n in names {
                let guid = an.chars.iter().find(|a| a.me_name.as_deref() == Some(n.as_str())).and_then(|a| a.me.clone());
                let class = arsenal::get(&data_dir, &n).and_then(|v| v.get("klasse").and_then(|x| x.as_str()).and_then(arsenal::class_enum));
                let s = load_stands(&o, Some(&n), guid.as_deref(), class);
                stands.insert(n, s);
            }
            dirty = true;
        }
        if o.once {
            an.flush();
        }
        // Open-World-Ranking „nette Spieler“: Datei und Web nur bei Änderungen
        if an.nett.changed {
            an.nett.changed = false;
            let j = nett::merged_json(&nett_stored, &an.nett);
            let _ = write_atomic(&nett_path, &j);
            if let Ok(mut r) = raid_api.lock() {
                r.nett = j;
            }
        } else if let Ok(mut r) = raid_api.lock() {
            if r.nett.is_empty() {
                r.nett = nett::merged_json(&nett_stored, &an.nett);
            }
        }
        // Begegnungen fürs Web (Liste nur neu, wenn sich etwas geändert hat; Live-Begegnung bei jedem Durchlauf)
        if o.voll {
            let key = (an.raid.done.len(), an.raid.cur.as_ref().map(|e| e.end).unwrap_or(-1.0));
            if key != raid_seen {
                raid_seen = key;
                let idx = raid::index_v(&enc_stored, &an.raid.done, an.raid.cur.as_ref());
                let live = an.raid.cur.as_ref().map(|e| value::to_json(&raid::encounter_v(e, true), false)).unwrap_or_default();
                if let Ok(mut r) = raid_api.lock() {
                    r.index = value::to_json(&idx, false);
                    r.live = live;
                    for e in an.raid.done.iter().rev().take(60) {
                        if !r.mem.contains_key(&e.id) {
                            r.mem.insert(e.id.clone(), value::to_json(&raid::encounter_v(e, true), false));
                        }
                    }
                    if r.mem.len() > 120 {
                        r.mem.clear();
                    }
                }
                let _ = &mut enc_stored;
            }
        }
        if dirty && (o.once || last_write.elapsed() >= Duration::from_secs(2)) {
            let files = log_files(&o);
            let out = render(&o, &an, &stands, &procs, &files);
            if out.json != last_json {
                if let Err(e) = write_atomic(&data_dir.join("auswertung.json"), &out.json) {
                    eprintln!("auswertung.json: {}", e);
                }
                if o.sync && addons.join("BiSAnalytics").exists() {
                    if let Err(e) = write_atomic(&sync_path, &out.lua) {
                        eprintln!("Sync-Datei: {}", e);
                    }
                }
                if o.sync && sync_alt.exists() {
                    let _ = write_atomic(&sync_alt, &out.lua.replacen("BiSAnalyticsSync = ", "WieDollHautSync = ", 1));
                }
                if let Ok(mut s) = shared.lock() {
                    *s = out.json.clone();
                }
                let n = an.fights();
                println!(
                    "{} Kämpfe ausgewertet ({} Zeilen){}",
                    n,
                    an.lines,
                    if an.active().map(|a| a.cur.is_some()).unwrap_or(false) { " – Kampf läuft" } else { "" }
                );
                if up.is_some() {
                    up_pending = Some(out.json.clone());
                }
                last_json = out.json;
            }
            last_write = Instant::now();
            dirty = false;
        }
        if let Some((url, token)) = &up {
            use std::sync::atomic::Ordering;
            if o.once {
                if let Some(j) = up_pending.take() {
                    match upload(url, token, &snapshot, &j) {
                        Ok(r) => println!("Hochgeladen: {}", r),
                        Err(e) => eprintln!("Upload fehlgeschlagen: {}", e),
                    }
                }
            } else if up_pending.is_some() && up_last.elapsed() >= UPLOAD_EVERY && !up_busy.load(Ordering::SeqCst) {
                let j = up_pending.take().unwrap_or_default();
                let (url, token, snap, busy) = (url.clone(), token.clone(), snapshot.clone(), up_busy.clone());
                busy.store(true, Ordering::SeqCst);
                up_last = Instant::now();
                std::thread::spawn(move || {
                    if let Err(e) = upload(&url, &token, &snap, &j) {
                        eprintln!("Upload fehlgeschlagen: {}", e);
                    }
                    busy.store(false, Ordering::SeqCst);
                });
            }
        }
        if o.once {
            println!("Fertig: {}", data_dir.join("auswertung.json").display());
            break;
        }
        std::thread::sleep(Duration::from_millis(1000));
    }
}
