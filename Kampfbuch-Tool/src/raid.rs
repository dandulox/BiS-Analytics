//! Begegnungen in Instanzen: Boss-Versuche und Trash-Pulls mit **allen** Spielern der Gruppe.
//!
//! Läuft parallel zum Einzel-Analyzer und wertet jede Kampflog-Zeile aus:
//! - Instanz aus `ZONE_CHANGE,<instanzID>,"Name",<Schwierigkeit>`
//! - Boss: `ENCOUNTER_START` … `ENCOUNTER_END` (Kill/Wipe, Dauer)
//! - Trash: Kämpfe der Gruppe in einer Instanz ohne Bossbegegnung (Ende nach `TRASH_GAP` s Ruhe)
//! - je Spieler: Schaden, Heilung (effektiv/Überheilung), erlittener Schaden je Quelle, Tode mit den
//!   letzten Treffern, Unterbrechungen, entfernte Effekte, Wiederbelebungen, Zauber, Leben/Mana je Sekunde
//! - Itemlevel aus `COMBATANT_INFO` (zweites Feld je Ausrüstungsteil)
//! Fertige Begegnungen werden nach `daten/begegnungen/` geschrieben (Verlauf und Rankings bleiben erhalten).
use crate::parse::{fmt_time, hex, is_float, is_int, Line};
use crate::value::{to_json, V};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};

const TRASH_GAP: f64 = 8.0;
const BOSS_GAP: f64 = 60.0;
const TYPE_PLAYER: u64 = 0x400;
const TYPE_PET: u64 = 0x1000 | 0x2000;
const AFFIL_GROUP: u64 = 0x1 | 0x2 | 0x4; // ich / Gruppe / Schlachtzug
const REACT_HOSTILE: u64 = 0x40;

fn r1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// Charakteristische Zauber je Klasse (deutsche Namen) – zum Erkennen der Klasse fremder Spieler
const CLASS_SPELLS: &[(&str, &str)] = &[
    ("Heldenhafter Stoß", "WARRIOR"), ("Blutdurst", "WARRIOR"), ("Tödlicher Stoß", "WARRIOR"), ("Spott", "WARRIOR"), ("Schildblock", "WARRIOR"),
    ("Rüstung zerreißen", "WARRIOR"), ("Wirbelwind", "WARRIOR"), ("Donnerknall", "WARRIOR"), ("Rachsucht", "WARRIOR"), ("Schildschlag", "WARRIOR"),
    ("Heiliges Licht", "PALADIN"), ("Lichtblitz", "PALADIN"), ("Richturteil", "PALADIN"), ("Weihe", "PALADIN"), ("Hammer der Gerechtigkeit", "PALADIN"),
    ("Siegel der Rechtschaffenheit", "PALADIN"), ("Siegel des Kreuzfahrers", "PALADIN"), ("Heiliger Schock", "PALADIN"),
    ("Arkaner Schuss", "HUNTER"), ("Mehrfachschuss", "HUNTER"), ("Automatischer Schuss", "HUNTER"), ("Zielschuss", "HUNTER"), ("Schlangenbiss", "HUNTER"),
    ("Mal des Jägers", "HUNTER"), ("Raptorstoß", "HUNTER"),
    ("Finsterer Stoß", "ROGUE"), ("Ausweiden", "ROGUE"), ("Meucheln", "ROGUE"), ("Solarplexus", "ROGUE"), ("Blutsturz", "ROGUE"), ("Erdrosseln", "ROGUE"),
    ("Tritt", "ROGUE"), ("Zerhäckseln", "ROGUE"), ("Riposte", "ROGUE"),
    ("Blitzheilung", "PRIEST"), ("Heilung", "PRIEST"), ("Geringes Heilen", "PRIEST"), ("Große Heilung", "PRIEST"), ("Erneuerung", "PRIEST"), ("Machtwort: Schild", "PRIEST"), ("Gedankenschlag", "PRIEST"),
    ("Schattenwort: Schmerz", "PRIEST"), ("Gebet der Heilung", "PRIEST"), ("Gedankenschinden", "PRIEST"), ("Heiliges Feuer", "PRIEST"),
    ("Welle der Heilung", "SHAMAN"), ("Geringe Welle der Heilung", "SHAMAN"), ("Kettenheilung", "SHAMAN"), ("Blitzschlag", "SHAMAN"),
    ("Kettenblitzschlag", "SHAMAN"), ("Erdschock", "SHAMAN"), ("Flammenschock", "SHAMAN"), ("Frostschock", "SHAMAN"), ("Sturmschlag", "SHAMAN"),
    ("Frostblitz", "MAGE"), ("Feuerball", "MAGE"), ("Arkane Geschosse", "MAGE"), ("Arkane Explosion", "MAGE"), ("Blizzard", "MAGE"),
    ("Feuerschlag", "MAGE"), ("Frostnova", "MAGE"), ("Pyroschlag", "MAGE"), ("Versengen", "MAGE"),
    ("Verderbnis", "WARLOCK"), ("Feuerbrand", "WARLOCK"), ("Fluch der Pein", "WARLOCK"), ("Lebensentzug", "WARLOCK"), ("Seelenfeuer", "WARLOCK"),
    ("Mondfeuer", "DRUID"), ("Heilende Berührung", "DRUID"), ("Nachwachsen", "DRUID"), ("Verjüngung", "DRUID"), ("Klaue", "DRUID"),
    ("Zerfleischen", "DRUID"), ("Prankenhieb", "DRUID"), ("Gelassenheit", "DRUID"), ("Wilder Biss", "DRUID"),
];
/// Zauber, die auf die Tank-Rolle hindeuten
const TANK_SPELLS: &[&str] = &["Spott", "Schildblock", "Rachsucht", "Schildschlag", "Knurren", "Zermalmen", "Terrorbärengestalt", "Bärengestalt", "Gerechter Zorn"];

/// Zauber mit Kontext (für Sonderaktionen): Zeitpunkt, Wirker, Art, Ziel, Leben/Mana in dem Moment
#[derive(Default, Clone)]
pub struct Ev {
    pub t: f64,
    pub src: String,
    pub kind: &'static str,
    pub spell: String,
    pub target: String,
    pub target_name: String,
    pub group_avg: f32,
    pub low: u32,
    pub target_hp: f32,
    pub target_mana: f32,
    pub own_hp: f32,
}

/// Gegnerischer Schaden auf Spieler je (Quelle, Zauber) – Grundlage für „vermeidbar“
#[derive(Default, Clone)]
pub struct EnemySpell {
    pub amount: f64,
    pub hits: u32,
    pub victims: BTreeSet<String>,
    /// Treffer-Bündel: mehrere Spieler innerhalb von 0,4 s (Flächenschaden)
    pub bursts: u32,
    pub burst_sum: u32,
    last_t: f64,
    cur: u32,
    pub periodic: bool,
    pub env: bool,
    /// Schadensschild (Dornen, Feuerschild …): trifft nur, wer selbst zuschlägt – nie „vermeidbar“
    pub shield: bool,
}

/// Bewertete Sonderaktion
#[derive(Default, Clone)]
pub struct Highlight {
    pub t: f64,
    pub gut: bool,
    pub titel: &'static str,
    pub text: String,
    pub spieler: String,
    pub name: String,
    pub punkte: i32,
}

/// Wichtige Zauber für Sonderaktionen
const GROUP_HEALS: &[&str] = &["Gelassenheit", "Gebet der Heilung", "Kettenheilung", "Heilender Hauch"];
const TAUNTS: &[&str] = &["Spott", "Knurren", "Herausforderungsruf", "Herausforderndes Gebrüll", "Spöttischer Schlag"];
const SAVES: &[&str] = &["Handauflegung", "Segen des Schutzes", "Machtwort: Schild", "Göttliches Eingreifen"];
const TANK_CDS: &[&str] = &["Schildwall", "Letztes Gefecht", "Baumrinde", "Rasende Regeneration", "Göttlicher Schutz", "Gottesschild"];

#[derive(Default, Clone)]
pub struct Death {
    pub t: f64,
    pub guid: String,
    pub name: String,
    /// letzte erlittene Treffer (Zeit, Quelle, Zauber, Betrag)
    pub hits: Vec<(f64, String, String, f64)>,
}

#[derive(Default, Clone)]
pub struct Player {
    pub name: String,
    pub class: Option<&'static str>,
    pub ilvl: Option<f64>,
    pub dmg: f64,
    pub dmg_spells: BTreeMap<String, (f64, u32)>,
    pub heal: f64,
    pub overheal: f64,
    pub heal_spells: BTreeMap<String, (f64, f64)>,
    pub taken: f64,
    /// erlitten je (Quelle, Zauber): Betrag, Treffer
    pub taken_from: BTreeMap<(String, String), (f64, u32)>,
    pub deaths: u32,
    pub casts: BTreeMap<String, u32>,
    pub interrupts: Vec<(f64, String, String)>,
    pub dispels: Vec<(f64, String, String)>,
    pub resurrects: Vec<(f64, String, String)>,
    pub tank_hint: u32,
    /// Leben/Mana in % je Sekunde seit Beginn (letzter bekannter Wert)
    pub hp: Vec<(u32, f32)>,
    pub mana: Vec<(u32, f32)>,
    pub first: f64,
    pub last: f64,
    /// je Sekunde: Schaden, Heilung (effektiv), erlitten
    /// Itemlevel aus der Einheiteninfo (letztes Feld; in Forever das Ø-Itemlevel, nicht die Stufe)
    pub level: u32,
    pub dmg_ts: Vec<f32>,
    pub heal_ts: Vec<f32>,
    pub taken_ts: Vec<f32>,
}

fn add_ts(v: &mut Vec<f32>, i: usize, x: f64) {
    if v.len() <= i {
        v.resize(i + 1, 0.0);
    }
    v[i] += x as f32;
}

#[derive(Default, Clone)]
pub struct Encounter {
    pub id: String,
    pub boss: bool,
    pub encounter_id: u64,
    pub name: String,
    pub instance: String,
    pub instance_id: u64,
    pub difficulty: u64,
    pub size: u64,
    pub start: f64,
    pub end: f64,
    pub kill: Option<bool>,
    pub attempt: u32,
    pub players: BTreeMap<String, Player>,
    /// Gegner: Name -> (Max-Leben, erlittener Schaden)
    pub foes: BTreeMap<String, (f64, f64)>,
    pub deaths: Vec<Death>,
    /// Gruppen-Schaden/-Heilung je Sekunde
    pub dps: Vec<f64>,
    pub hps: Vec<f64>,
    /// noch offene Bossbegegnungen (mehrere Bosse gleichzeitig, z. B. Nekrum & Sezz'ziz)
    pub open: Vec<u64>,
    pub events: Vec<Ev>,
    pub enemy: BTreeMap<(String, String), EnemySpell>,
    pub highlights: Vec<Highlight>,
    /// von der Gruppe getroffene Gegner (GUID) und davon gestorbene
    hit_npcs: BTreeSet<String>,
    pub mob_kills: u32,
    /// Bündel-Erkennung je einzelnem Gegner (GUID) und Zauber: (letzter Treffer, Anzahl im Bündel)
    burst: HashMap<(String, String), (f64, u32)>,
}

impl Encounter {
    pub fn duration(&self) -> f64 {
        (self.end - self.start).max(1.0)
    }
    fn slot(&self, t: f64) -> usize {
        ((t - self.start).max(0.0) as usize).min(3600)
    }
}

#[derive(Default)]
pub struct RaidLog {
    zone: (u64, String, u64),
    pub cur: Option<Encounter>,
    pub done: Vec<Encounter>,
    /// Spieler-GUID -> (Name, Klasse) aus allen Zeilen (Klasse merkt sich das Tool über Begegnungen hinweg)
    known: HashMap<String, (String, Option<&'static str>)>,
    ilvl: HashMap<String, f64>,
    pet_owner: HashMap<String, String>,
    /// letzte erlittene Treffer je Spieler (für Todesursachen)
    recent: HashMap<String, VecDeque<(f64, String, String, f64)>>,
    attempts: HashMap<(u64, u64), u32>,
    adv: HashMap<&'static str, usize>,
    pub out_dir: Option<PathBuf>,
    /// zuletzt bekanntes Leben/Mana in % je Spieler, letztes Opfer je Gegner (für Spott)
    hp_now: HashMap<String, f32>,
    mana_now: HashMap<String, f32>,
    npc_victim: HashMap<String, (f64, String)>,
    pub written: u32,
}

/// Länge des erweiterten Blocks (Einheiteninfo) ab `start`; erkannt am Ende: posX, posY, Karte, Blickrichtung, Stufe
fn adv_len(cache: &mut HashMap<&'static str, usize>, fam: &'static str, f: &[String], start: usize) -> usize {
    let fits = |n: usize| -> bool {
        let p = start + n;
        if p > f.len() || n < 6 {
            return false;
        }
        let g = &f[start];
        (g.contains('-') || g.chars().all(|c| c == '0')) && is_float(&f[p - 5]) && is_float(&f[p - 4]) && is_int(&f[p - 3]) && is_float(&f[p - 2]) && is_int(&f[p - 1])
    };
    if let Some(&n) = cache.get(fam) {
        if fits(n) {
            return n;
        }
    }
    for n in [19usize, 17, 18, 16, 20] {
        if fits(n) {
            cache.insert(fam, n);
            return n;
        }
    }
    0
}

fn num(s: Option<&String>) -> f64 {
    s.and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0)
}

/// Itemlevel aus COMBATANT_INFO: Mittel über die Ausrüstungsteile (ohne leere Plätze, Hemd/Wappenrock)
pub fn ilvl_from_combatant(f: &[String]) -> Option<f64> {
    let gear = f.iter().find(|x| x.starts_with("[(") && x.contains(",(") && x.contains("()"))?;
    let inner = gear.trim_start_matches('[').trim_end_matches(']');
    let mut vals = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for c in inner.chars() {
        match c {
            '(' => {
                depth += 1;
                if depth == 1 {
                    cur.clear();
                    continue;
                }
            }
            ')' => {
                depth -= 1;
                if depth == 0 {
                    let parts: Vec<&str> = cur.split(',').collect();
                    if parts.len() >= 2 {
                        let id: u64 = parts[0].trim().parse().unwrap_or(0);
                        let il: f64 = parts[1].trim().parse().unwrap_or(0.0);
                        if id > 0 && il > 1.0 {
                            vals.push(il);
                        }
                    }
                    continue;
                }
            }
            _ => {}
        }
        if depth >= 1 {
            cur.push(c);
        }
    }
    if vals.len() < 5 {
        return None;
    }
    Some(vals.iter().sum::<f64>() / vals.len() as f64)
}

impl RaidLog {
    pub fn new(out_dir: Option<PathBuf>) -> RaidLog {
        RaidLog { out_dir, ..Default::default() }
    }

    fn in_instance(&self) -> bool {
        self.zone.0 > 0 && self.zone.2 > 0
    }

    fn start_enc(&mut self, t: f64, boss: Option<(u64, String, u64, u64)>) {
        let (eid, name, diff, size) = boss.clone().unwrap_or((0, String::new(), self.zone.2, 0));
        let key = (self.zone.0, eid);
        let attempt = if boss.is_some() {
            let a = self.attempts.entry(key).or_insert(0);
            *a += 1;
            *a
        } else {
            0
        };
        self.cur = Some(Encounter {
            id: String::new(),
            boss: boss.is_some(),
            encounter_id: eid,
            name,
            instance: self.zone.1.clone(),
            instance_id: self.zone.0,
            difficulty: diff,
            size,
            start: t,
            end: t,
            attempt,
            ..Default::default()
        });
    }

    fn finish(&mut self) {
        let mut e = match self.cur.take() {
            Some(e) => e,
            None => return,
        };
        // zu kurze/leere Trash-Kämpfe verwerfen
        let total: f64 = e.players.values().map(|p| p.dmg + p.heal).sum();
        if !e.boss && (e.duration() < 3.0 || total <= 0.0 || e.foes.is_empty()) {
            return;
        }
        if !e.boss {
            // Trash: nach dem größten Gegner benennen
            e.name = e.foes.iter().max_by(|a, b| (a.1).0.partial_cmp(&(b.1).0).unwrap()).map(|x| x.0.clone()).unwrap_or_else(|| "Trash".into());
        }
        e.highlights = highlights(&e);
        for (g, p) in e.players.iter_mut() {
            if p.class.is_none() {
                p.class = self.known.get(g).and_then(|x| x.1);
            }
            if p.ilvl.is_none() {
                p.ilvl = self.ilvl.get(g).copied();
            }
            // ohne COMBATANT_INFO (Trash, Open World): Itemlevel aus der Einheiteninfo
            if p.ilvl.is_none() && p.level > 0 {
                p.ilvl = Some(p.level as f64);
            }
        }
        let ts = fmt_time(e.start).replace(['-', ':'], "").replace(' ', "-");
        e.id = format!("{}-{}-{}", ts, if e.boss { "b" } else { "t" }, if e.boss { e.encounter_id } else { e.instance_id });
        if let Some(dir) = &self.out_dir {
            let _ = std::fs::create_dir_all(dir);
            let p = dir.join(format!("{}.json", e.id));
            if std::fs::write(&p, to_json(&encounter_v(&e, true), false)).is_ok() {
                self.written += 1;
            }
        }
        self.done.push(e);
        if self.done.len() > 400 {
            self.done.remove(0);
        }
    }

    fn player<'a>(e: &'a mut Encounter, known: &HashMap<String, (String, Option<&'static str>)>, guid: &str, name: &str, t: f64) -> &'a mut Player {
        let p = e.players.entry(guid.to_string()).or_insert_with(|| Player {
            name: name.to_string(),
            class: known.get(guid).and_then(|x| x.1),
            first: t,
            ..Default::default()
        });
        p.last = t;
        p
    }

    pub fn feed(&mut self, l: &Line) {
        let f = &l.f;
        let ev = f[0].as_str();
        match ev {
            "ZONE_CHANGE" => {
                self.finish();
                self.zone = (f.get(1).and_then(|x| x.parse().ok()).unwrap_or(0), f.get(2).cloned().unwrap_or_default(), f.get(3).and_then(|x| x.parse().ok()).unwrap_or(0));
                return;
            }
            "ENCOUNTER_START" => {
                let eid = f.get(1).and_then(|x| x.parse().ok()).unwrap_or(0);
                let name = f.get(2).cloned().unwrap_or_default();
                // weiterer Boss in einer laufenden Bossbegegnung -> eine gemeinsame Begegnung
                if let Some(e) = self.cur.as_mut() {
                    if e.boss && !e.open.is_empty() && !e.open.contains(&eid) {
                        e.open.push(eid);
                        e.name = format!("{} & {}", e.name, name);
                        return;
                    }
                }
                // laufenden Trash beenden, Boss beginnt
                self.finish();
                let diff = f.get(3).and_then(|x| x.parse().ok()).unwrap_or(0);
                let size = f.get(4).and_then(|x| x.parse().ok()).unwrap_or(0);
                if let Some(iid) = f.get(5).and_then(|x| x.parse::<u64>().ok()) {
                    if iid > 0 {
                        self.zone.0 = iid;
                    }
                }
                self.start_enc(l.t, Some((eid, name, diff, size)));
                if let Some(e) = self.cur.as_mut() {
                    e.open.push(eid);
                }
                return;
            }
            "ENCOUNTER_END" => {
                let eid: u64 = f.get(1).and_then(|x| x.parse().ok()).unwrap_or(0);
                let ok = f.get(5).map(|x| x == "1").unwrap_or(false);
                if let Some(e) = self.cur.as_mut() {
                    if e.boss {
                        e.open.retain(|x| *x != eid);
                        e.kill = Some(e.kill.unwrap_or(true) && ok);
                        e.end = l.t;
                        if e.open.is_empty() {
                            self.finish();
                        }
                    }
                }
                return;
            }
            "COMBATANT_INFO" => {
                if let (Some(g), Some(il)) = (f.get(1), ilvl_from_combatant(f)) {
                    self.ilvl.insert(g.clone(), il);
                    if let Some(e) = self.cur.as_mut() {
                        if let Some(p) = e.players.get_mut(g) {
                            p.ilvl = Some(il);
                        }
                    }
                }
                return;
            }
            _ => {}
        }
        if f.len() < 9 {
            return;
        }
        let (src, sname, sflags) = (f[1].as_str(), f[2].as_str(), hex(&f[3]));
        let (dst, dname, dflags) = (f[5].as_str(), f[6].as_str(), hex(&f[7]));
        let s_grp = sflags & AFFIL_GROUP != 0 && sflags & (TYPE_PLAYER | TYPE_PET) != 0;
        let d_grp = dflags & AFFIL_GROUP != 0 && dflags & (TYPE_PLAYER | TYPE_PET) != 0;
        let s_player = s_grp && sflags & TYPE_PLAYER != 0;
        let d_player = d_grp && dflags & TYPE_PLAYER != 0;
        if s_player && !self.known.contains_key(src) {
            self.known.insert(src.to_string(), (sname.to_string(), None));
        }
        if ev == "SPELL_SUMMON" && s_player {
            self.pet_owner.insert(dst.to_string(), src.to_string());
        }

        // Laufenden Trash nach Ruhe beenden; Boss-Begegnung erst bei ENCOUNTER_END (oder sehr langer Ruhe)
        if let Some(e) = &self.cur {
            let gap = if e.boss { BOSS_GAP } else { TRASH_GAP };
            if l.t - e.end > gap {
                self.finish();
            }
        }

        let (fam, start): (&'static str, usize) = if ev.starts_with("SWING_") {
            ("swing", 9)
        } else if ev.starts_with("SPELL_") || ev.starts_with("RANGE_") || ev.starts_with("DAMAGE_") || ev.starts_with("ENVIRONMENTAL_") {
            if ev.starts_with("ENVIRONMENTAL_") {
                ("env", 9)
            } else {
                ("spell", 12)
            }
        } else if ev == "UNIT_DIED" {
            ("died", 9)
        } else {
            return;
        };
        let mut spell = if fam == "spell" { f.get(10).cloned().unwrap_or_default() } else if fam == "swing" { "Nahkampf".into() } else { String::new() };

        // Kampfbeginn (Trash) nur in Instanzen: Schaden zwischen Gruppe und feindlichem NPC
        let is_dmg = ev.ends_with("_DAMAGE") || ev == "DAMAGE_SHIELD" || ev == "DAMAGE_SPLIT" || ev == "SWING_DAMAGE_LANDED";
        let hostile_d = dflags & REACT_HOSTILE != 0 && dflags & TYPE_PLAYER == 0;
        let hostile_s = sflags & REACT_HOSTILE != 0 && sflags & TYPE_PLAYER == 0;
        if self.cur.is_none() {
            if is_dmg && self.in_instance() && ((s_grp && hostile_d) || (d_grp && hostile_s)) {
                self.start_enc(l.t, None);
            } else {
                return;
            }
        }
        let known = &self.known;
        let e = self.cur.as_mut().unwrap();
        // Begegnung lebt, solange die Gruppe kämpft
        if (s_grp && hostile_d) || (d_grp && hostile_s) || (e.boss && (s_grp || d_grp)) {
            e.end = e.end.max(l.t);
        }

        // Einheiteninfo: Leben/Mana des beschriebenen Spielers (bei Schaden/Heilung das Ziel, beim Wirken die Quelle)
        let n = if fam == "died" { 0 } else { adv_len(&mut self.adv, fam, f, start) };
        if n >= 13 {
            let ig = f[start].clone();
            if e.players.contains_key(&ig) || (ig == src && s_player) || (ig == dst && d_player) {
                let (cur, max) = (num(f.get(start + 2)), num(f.get(start + 3)));
                let ptype = num(f.get(start + 10)) as i64;
                let (pc, pm) = (num(f.get(start + 11)), num(f.get(start + 12)));
                let sl = e.slot(l.t) as u32;
                let nm = if ig == src { sname } else { dname };
                let lvl: u32 = f.get(start + n - 1).and_then(|x| x.parse().ok()).unwrap_or(0);
                let p = Self::player(e, known, &ig, nm, l.t);
                if lvl > 0 && lvl <= 80 {
                    p.level = p.level.max(lvl);
                }
                if max > 0.0 {
                    let v = (cur / max * 100.0) as f32;
                    self.hp_now.insert(ig.clone(), v);
                    match p.hp.last_mut() {
                        Some(x) if x.0 == sl => x.1 = v,
                        _ => p.hp.push((sl, v)),
                    }
                }
                if ptype == 0 && pm > 0.0 {
                    let v = (pc / pm * 100.0) as f32;
                    self.mana_now.insert(ig.clone(), v);
                    match p.mana.last_mut() {
                        Some(x) if x.0 == sl => x.1 = v,
                        _ => p.mana.push((sl, v)),
                    }
                }
            }
        }
        let s = (start + n).min(f.len());
        // Umgebungsschaden: Art (Fallen, Lava …) steht vor dem Betrag
        let r: &[String] = if fam == "env" {
            spell = f.get(s).cloned().unwrap_or_else(|| "Umgebung".into());
            &f[(s + 1).min(f.len())..]
        } else {
            &f[s..]
        };

        // Schaden der Gruppe (Begleiter zählen für den Besitzer)
        if is_dmg && s_grp && !d_grp {
            let owner = if sflags & TYPE_PLAYER != 0 { Some(src.to_string()) } else { self.pet_owner.get(src).cloned().or_else(|| if n > 1 && f[start] == src { Some(f[start + 1].clone()).filter(|x| x.contains('-')) } else { None }) };
            let amount = num(r.first());
            if let Some(og) = owner {
                if amount > 0.0 {
                    let oname = known.get(&og).map(|x| x.0.clone()).unwrap_or_else(|| sname.to_string());
                    let label = if sflags & TYPE_PLAYER != 0 { spell.clone() } else { format!("{}: {}", sname, spell) };
                    let i = e.slot(l.t);
                    if e.dps.len() <= i {
                        e.dps.resize(i + 1, 0.0);
                    }
                    e.dps[i] += amount;
                    let p = Self::player(e, known, &og, &oname, l.t);
                    p.dmg += amount;
                    add_ts(&mut p.dmg_ts, i, amount);
                    let x = p.dmg_spells.entry(label).or_insert((0.0, 0));
                    x.0 += amount;
                    x.1 += 1;
                    if dflags & 0x800 != 0 {
                        e.hit_npcs.insert(dst.to_string());
                    }
                    let fo = e.foes.entry(dname.to_string()).or_insert((0.0, 0.0));
                    fo.1 += amount;
                    if n >= 4 && f[start] == dst {
                        fo.0 = fo.0.max(num(f.get(start + 3)));
                    }
                }
            }
        }
        // erlittener Schaden (von Gegnern und Umgebung)
        if (is_dmg || fam == "env") && d_player && !s_grp {
            let amount = num(r.first());
            if amount > 0.0 {
                let i = e.slot(l.t);
                let p = Self::player(e, known, dst, dname, l.t);
                p.taken += amount;
                add_ts(&mut p.taken_ts, i, amount);
                let src_n = if fam == "env" { "Umgebung".to_string() } else { sname.to_string() };
                let x = p.taken_from.entry((src_n.clone(), spell.clone())).or_insert((0.0, 0));
                x.0 += amount;
                x.1 += 1;
                let es = e.enemy.entry((src_n.clone(), spell.clone())).or_default();
                es.amount += amount;
                es.hits += 1;
                es.victims.insert(dst.to_string());
                es.periodic |= ev.contains("PERIODIC");
                es.env |= fam == "env";
                es.shield |= ev.starts_with("DAMAGE_SHIELD");
                // Bündel nur vom selben Gegner (mehrere gleichnamige Gegner, die gleichzeitig schießen, sind keine Fläche)
                let bs = e.burst.entry((src.to_string(), spell.clone())).or_insert((-10.0, 0));
                if l.t - bs.0 <= 0.4 {
                    bs.1 += 1;
                    if bs.1 == 2 {
                        es.bursts += 1;
                        es.burst_sum += 2;
                    } else {
                        es.burst_sum += 1;
                    }
                } else {
                    bs.1 = 1;
                }
                bs.0 = l.t;
                es.last_t = l.t;
                es.cur = bs.1;
                if fam != "env" {
                    self.npc_victim.insert(src.to_string(), (l.t, dst.to_string()));
                }
                let q = self.recent.entry(dst.to_string()).or_default();
                q.push_back((l.t, src_n, spell.clone(), amount));
                while q.len() > 5 {
                    q.pop_front();
                }
            }
        }
        // Heilung der Gruppe (an Gruppenmitglieder)
        if (ev == "SPELL_HEAL" || ev == "SPELL_PERIODIC_HEAL") && s_grp && d_grp {
            let (amount, over) = (num(r.first()), num(r.get(2)).max(0.0));
            let og = if sflags & TYPE_PLAYER != 0 { Some(src.to_string()) } else { self.pet_owner.get(src).cloned() };
            if let Some(og) = og {
                let eff = (amount - over).max(0.0);
                let i = e.slot(l.t);
                if e.hps.len() <= i {
                    e.hps.resize(i + 1, 0.0);
                }
                e.hps[i] += eff;
                let oname = known.get(&og).map(|x| x.0.clone()).unwrap_or_else(|| sname.to_string());
                let p = Self::player(e, known, &og, &oname, l.t);
                p.heal += eff;
                add_ts(&mut p.heal_ts, i, eff);
                p.overheal += over;
                let x = p.heal_spells.entry(spell.clone()).or_insert((0.0, 0.0));
                x.0 += eff;
                x.1 += over;
            }
        }
        // Zauber, Unterbrechungen, Entfernen, Wiederbelebung
        if s_player {
            match ev {
                "SPELL_CAST_SUCCESS" => {
                    let p = Self::player(e, known, src, sname, l.t);
                    *p.casts.entry(spell.clone()).or_default() += 1;
                    if TANK_SPELLS.iter().any(|x| spell == *x) {
                        p.tank_hint += 1;
                    }
                    let kind = if GROUP_HEALS.contains(&spell.as_str()) {
                        "gruppenheilung"
                    } else if spell == "Anregen" {
                        "anregen"
                    } else if TAUNTS.contains(&spell.as_str()) {
                        "spott"
                    } else if SAVES.contains(&spell.as_str()) {
                        "retten"
                    } else if TANK_CDS.contains(&spell.as_str()) {
                        "notfall"
                    } else {
                        ""
                    };
                    if !kind.is_empty() {
                        // Gruppenleben jetzt: Durchschnitt und Anzahl unter 35 %
                        let hs: Vec<f32> = e.players.keys().filter_map(|g| self.hp_now.get(g).copied()).collect();
                        let avg = if hs.is_empty() { 100.0 } else { hs.iter().sum::<f32>() / hs.len() as f32 };
                        let low = hs.iter().filter(|h| **h < 35.0).count() as u32;
                        // Spott: Ziel ist der Gegner – wen hat er zuletzt getroffen?
                        let (target, tname) = if kind == "spott" {
                            match self.npc_victim.get(dst) {
                                Some((tt, v)) if l.t - tt <= 3.0 => (v.clone(), known.get(v).map(|x| x.0.clone()).unwrap_or_default()),
                                _ => (String::new(), String::new()),
                            }
                        } else {
                            (dst.to_string(), dname.to_string())
                        };
                        e.events.push(Ev {
                            t: l.t,
                            src: src.to_string(),
                            kind,
                            spell: spell.clone(),
                            target_hp: self.hp_now.get(&target).copied().unwrap_or(100.0),
                            target_mana: self.mana_now.get(&target).copied().unwrap_or(100.0),
                            own_hp: self.hp_now.get(src).copied().unwrap_or(100.0),
                            target,
                            target_name: tname,
                            group_avg: avg,
                            low,
                        });
                    }
                }
                "SPELL_INTERRUPT" => {
                    let what = f.get(13).cloned().unwrap_or_default();
                    Self::player(e, known, src, sname, l.t).interrupts.push((l.t, dname.to_string(), what));
                }
                "SPELL_DISPEL" if d_grp => {
                    let what = f.get(13).cloned().unwrap_or_default();
                    Self::player(e, known, src, sname, l.t).dispels.push((l.t, dname.to_string(), what));
                }
                "SPELL_RESURRECT" => {
                    Self::player(e, known, src, sname, l.t).resurrects.push((l.t, dname.to_string(), spell.clone()));
                    e.events.push(Ev { t: l.t, src: src.to_string(), kind: "wiederbelebt", spell: spell.clone(), target: dst.to_string(), target_name: dname.to_string(), ..Default::default() });
                }
                "SPELL_AURA_APPLIED" if TANK_SPELLS.iter().any(|x| spell == *x) && src == dst => {
                    Self::player(e, known, src, sname, l.t).tank_hint += 3;
                }
                _ => {}
            }
            // Klasse aus charakteristischen Zaubern
            if ev == "SPELL_CAST_SUCCESS" || ev == "SPELL_DAMAGE" || ev == "SPELL_HEAL" {
                if let Some((_, cl)) = CLASS_SPELLS.iter().find(|(n, _)| spell == *n) {
                    if let Some(k) = self.known.get_mut(src) {
                        k.1 = Some(cl);
                    }
                    if let Some(p) = self.cur.as_mut().and_then(|e| e.players.get_mut(src)) {
                        p.class = Some(cl);
                    }
                }
            }
        }
        // Tode
        // getöteter Gegner, den die Gruppe getroffen hat
        if ev == "UNIT_DIED" && dflags & 0x800 != 0 {
            if let Some(e) = self.cur.as_mut() {
                if e.hit_npcs.remove(dst) {
                    e.mob_kills += 1;
                }
            }
        }
        // letztes Feld 1 = bewusstlos statt tot (Totstellen des Jägers) -> kein Tod
        if ev == "UNIT_DIED" && d_player && f.last().map(|x| x != "1").unwrap_or(true) {
            let e = self.cur.as_mut().unwrap();
            let hits: Vec<(f64, String, String, f64)> = self.recent.get(dst).map(|q| q.iter().filter(|h| l.t - h.0 <= 10.0).cloned().collect()).unwrap_or_default();
            let p = Self::player(e, &self.known, dst, dname, l.t);
            p.deaths += 1;
            e.deaths.push(Death { t: l.t, guid: dst.to_string(), name: dname.to_string(), hits });
        }
    }

    /// Laufende Begegnung abschließen (z. B. Dateiende im Einmal-Modus)
    pub fn flush(&mut self) {
        self.finish();
    }
}

/// Sonderaktionen bewerten (Regeln mit Kontext). Rollen aus der fertigen Begegnung.
pub fn highlights(e: &Encounter) -> Vec<Highlight> {
    let role = |g: &str| e.players.get(g).map(|p| role_of(p, e)).unwrap_or("schaden");
    let nm = |g: &str| e.players.get(g).map(|p| p.name.split('-').next().unwrap_or(&p.name).to_string()).unwrap_or_default();
    let short = |n: &str| n.split('-').next().unwrap_or(n).to_string();
    let mut out = Vec::new();
    for ev in &e.events {
        let hl = |gut: bool, titel: &'static str, text: String, punkte: i32| Highlight { t: ev.t - e.start, gut, titel, text, spieler: ev.src.clone(), name: nm(&ev.src), punkte };
        let h = match ev.kind {
            "gruppenheilung" if ev.group_avg < 50.0 || ev.low >= 2 => Some(hl(
                true,
                "Gruppe gerettet",
                format!("{} bei Ø {:.0} % Gruppenleben ({} unter 35 %)", ev.spell, ev.group_avg, ev.low),
                if ev.spell == "Gelassenheit" { 15 } else { 6 },
            )),
            "anregen" if ev.target_mana < 30.0 && role(&ev.target) == "heiler" => Some(hl(true, "Heiler versorgt", format!("Anregen auf {} bei {:.0} % Mana", short(&ev.target_name), ev.target_mana), 10)),
            "anregen" if role(&ev.target) == "heiler" => Some(hl(true, "Anregen", format!("auf {} ({:.0} % Mana)", short(&ev.target_name), ev.target_mana), 4)),
            "anregen" => Some(hl(false, "Anregen verschenkt", format!("auf {} – kein Heiler", short(&ev.target_name)), -2)),
            "wiederbelebt" => Some(hl(true, "Wiederbelebt im Kampf", format!("{} auf {}", ev.spell, short(&ev.target_name)), 12)),
            "retten" if ev.target_hp < 25.0 => Some(hl(true, "Leben gerettet", format!("{} auf {} bei {:.0} % Leben", ev.spell, short(&ev.target_name), ev.target_hp), 10)),
            "notfall" if ev.own_hp < 35.0 && role(&ev.src) == "tank" => Some(hl(true, "Rechtzeitig gesichert", format!("{} bei {:.0} % Leben", ev.spell, ev.own_hp), 6)),
            // Spotten ist Aufgabe des Tanks – nur zählen, wenn ein Nicht-Tank einspringt
            "spott" if !ev.target.is_empty() && ev.target != ev.src && role(&ev.target) != "tank" && role(&ev.src) != "tank" => {
                Some(hl(true, "Aggro zurückgeholt", format!("{} – Gegner griff {} an", ev.spell, short(&ev.target_name)), 5))
            }
            _ => None,
        };
        if let Some(h) = h {
            out.push(h);
        }
    }
    for (g, p) in &e.players {
        let n = nm(g);
        for (t, who, what) in &p.interrupts {
            out.push(Highlight { t: t - e.start, gut: true, titel: "Unterbrochen", text: format!("{} von {}", what, short(who)), spieler: g.clone(), name: n.clone(), punkte: 3 });
        }
        for (t, who, what) in &p.dispels {
            out.push(Highlight { t: t - e.start, gut: true, titel: "Entfernt", text: format!("{} von {}", what, short(who)), spieler: g.clone(), name: n.clone(), punkte: 2 });
        }
    }
    out.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap());
    out
}

/// Faustregel „vermutlich vermeidbar“: Umgebungsschaden (Lava, Fallen …) oder Flächenschaden,
/// der in Bündeln nur einen Teil der Gruppe traf (die anderen sind ausgewichen). Nahkampf nie.
pub fn avoidable_auto(es: &EnemySpell, spell: &str, present: usize) -> bool {
    if es.env {
        return true;
    }
    if spell == "Nahkampf" || es.shield || es.bursts == 0 || present < 2 {
        return false;
    }
    let avg = es.burst_sum as f64 / es.bursts as f64;
    avg < 0.75 * present as f64 && es.victims.len() < present
}

/// Rolle aus den Zahlen: Heiler (Heilung > Schaden und nennenswert), Tank (Tank-Zauber/Gestalt + viel erlitten), sonst Schaden
pub fn role_of(p: &Player, e: &Encounter) -> &'static str {
    let heal_total: f64 = e.players.values().map(|x| x.heal).sum();
    let taken_max = e.players.values().map(|x| x.taken).fold(0.0, f64::max);
    // In Gruppen (ab 3 Spielern): wer am meisten heilt, ist Heiler; wer (außer ihm) am meisten abbekommt, ist Tank
    let active: Vec<&Player> = e.players.values().filter(|x| x.dmg + x.heal + x.taken > 0.0).collect();
    if active.len() >= 3 {
        let healer = active.iter().copied().filter(|x| x.heal > 0.0).max_by(|a, b| a.heal.partial_cmp(&b.heal).unwrap());
        let tank = active
            .iter()
            .copied()
            .filter(|x| healer.map(|h| !std::ptr::eq(*x, h)).unwrap_or(true) && x.taken > 0.0)
            .max_by(|a, b| a.taken.partial_cmp(&b.taken).unwrap());
        if healer.map(|h| std::ptr::eq(h, p)).unwrap_or(false) && p.heal >= p.dmg * 0.5 {
            return "heiler";
        }
        if tank.map(|t| std::ptr::eq(t, p)).unwrap_or(false) {
            return "tank";
        }
        // weitere Heiler im Schlachtzug: deutlich mehr Heilung als Schaden
        if p.heal > p.dmg * 1.2 && p.heal > 0.2 * heal_total {
            return "heiler";
        }
        return "schaden";
    }
    if p.heal > p.dmg * 1.2 && p.heal > 0.2 * heal_total {
        "heiler"
    } else if p.tank_hint >= 2 && p.taken >= 0.5 * taken_max {
        "tank"
    } else {
        "schaden"
    }
}

fn top_map<K: Clone, F: Fn(&K) -> String>(m: &BTreeMap<K, (f64, u32)>, n: usize, label: F) -> V {
    let mut v: Vec<(&K, &(f64, u32))> = m.iter().collect();
    v.sort_by(|a, b| (b.1).0.partial_cmp(&(a.1).0).unwrap());
    V::Arr(
        v.into_iter()
            .take(n)
            .map(|(k, (a, h))| {
                let mut o = V::obj();
                o.set("name", label(k).into()).set("betrag", r1(*a).into()).set("treffer", (*h as u64).into());
                o
            })
            .collect(),
    )
}

/// JSON einer Begegnung; `full` = mit Fähigkeiten, Verläufen und Todesursachen
pub fn encounter_v(e: &Encounter, full: bool) -> V {
    let d = e.duration();
    let mut o = V::obj();
    o.set("id", e.id.as_str().into())
        .set("art", (if e.boss { "boss" } else { "trash" }).into())
        .set("name", e.name.as_str().into())
        .set("encounterId", e.encounter_id.into())
        .set("instanz", e.instance.as_str().into())
        .set("instanzId", e.instance_id.into())
        .set("schwierigkeit", e.difficulty.into())
        .set("groesse", e.size.into())
        .set("start", fmt_time(e.start).into())
        .set("dauer", r1(d).into())
        .set("kill", e.kill.map(V::Bool).unwrap_or(V::Null))
        .set("versuch", (e.attempt as u64).into());
    let dmg: f64 = e.players.values().map(|p| p.dmg).sum();
    let heal: f64 = e.players.values().map(|p| p.heal).sum();
    o.set("schaden", r1(dmg).into())
        .set("dps", r1(dmg / d).into())
        .set("heilung", r1(heal).into())
        .set("hps", r1(heal / d).into())
        .set("tode", (e.deaths.len() as u64).into())
        .set("mobs", (e.mob_kills as u64).into());
    let mut ps: Vec<(&String, &Player)> = e.players.iter().filter(|(_, p)| p.dmg + p.heal + p.taken > 0.0).collect();
    ps.sort_by(|a, b| (b.1.dmg).partial_cmp(&a.1.dmg).unwrap());
    let pl: Vec<V> = ps
        .iter()
        .map(|(g, p)| {
            let mut x = V::obj();
            x.set("guid", g.as_str().into())
                .set("name", p.name.split('-').next().unwrap_or(&p.name).into())
                .set("vollName", p.name.as_str().into())
                .set("klasse", p.class.map(|c| V::Str(c.into())).unwrap_or(V::Null))
                .set("rolle", role_of(p, e).into())
                .set("ilvl", p.ilvl.map(|v| V::Num(r1(v))).unwrap_or(V::Null))
                .set("schaden", r1(p.dmg).into())
                .set("dps", r1(p.dmg / d).into())
                .set("heilung", r1(p.heal).into())
                .set("hps", r1(p.heal / d).into())
                .set("ueberheilung", r1(p.overheal).into())
                .set("erlitten", r1(p.taken).into())
                .set("tode", (p.deaths as u64).into())
                .set("unterbrechungen", (p.interrupts.len() as u64).into())
                .set("entfernt", (p.dispels.len() as u64).into())
                .set("wiederbelebt", (p.resurrects.len() as u64).into());
            if full {
                x.set("faehigkeiten", top_map(&p.dmg_spells, 15, |k: &String| k.clone()))
                    .set("heilFaehigkeiten", {
                        let m: BTreeMap<String, (f64, u32)> = p.heal_spells.iter().map(|(k, v)| (k.clone(), (v.0, v.1 as u32))).collect();
                        top_map(&m, 10, |k: &String| k.clone())
                    })
                    .set("erlittenVon", top_map(&p.taken_from, 12, |k: &(String, String)| format!("{} – {}", k.0, k.1)))
                    .set("zauber", {
                        let mut c: Vec<(&String, &u32)> = p.casts.iter().collect();
                        c.sort_by(|a, b| b.1.cmp(a.1));
                        let mut ob = V::obj();
                        for (k, v) in c.into_iter().take(20) {
                            ob.set(k, (*v as u64).into());
                        }
                        ob
                    })
                    .set("schadenVerlauf", V::Arr(p.dmg_ts.iter().map(|x| V::Num((*x as f64).round())).collect()))
                    .set("heilVerlauf", V::Arr(p.heal_ts.iter().map(|x| V::Num((*x as f64).round())).collect()))
                    .set("erlittenVerlauf", V::Arr(p.taken_ts.iter().map(|x| V::Num((*x as f64).round())).collect()))
                    .set("leben", V::Arr(p.hp.iter().map(|(t, v)| V::Arr(vec![V::Num(*t as f64), V::Num((*v as f64).round())])).collect()))
                    .set("mana", V::Arr(p.mana.iter().map(|(t, v)| V::Arr(vec![V::Num(*t as f64), V::Num((*v as f64).round())])).collect()))
                    .set(
                        "aktionen",
                        V::Arr(
                            p.interrupts
                                .iter()
                                .map(|x| ("unterbrochen", x))
                                .chain(p.dispels.iter().map(|x| ("entfernt", x)))
                                .chain(p.resurrects.iter().map(|x| ("wiederbelebt", x)))
                                .map(|(k, (t, who, what))| {
                                    let mut a = V::obj();
                                    a.set("art", k.into()).set("t", r1(t - e.start).into()).set("ziel", who.split('-').next().unwrap_or(who).into()).set("was", what.as_str().into());
                                    a
                                })
                                .collect(),
                        ),
                    );
            }
            x
        })
        .collect();
    // Gruppen-Durchschnitt Itemlevel (COMBATANT_INFO, sonst Einheiteninfo)
    let il: Vec<f64> = ps.iter().filter_map(|(_, p)| p.ilvl.or(if p.level > 0 { Some(p.level as f64) } else { None })).collect();
    o.set("oIlvl", if il.is_empty() { V::Null } else { V::Num(r1(il.iter().sum::<f64>() / il.len() as f64)) });
    o.set("spieler", V::Arr(pl));
    let present = e.players.values().filter(|p| p.dmg + p.heal + p.taken > 0.0).count();
    if full {
        let mut ez: Vec<(&(String, String), &EnemySpell)> = e.enemy.iter().collect();
        ez.sort_by(|a, b| b.1.amount.partial_cmp(&a.1.amount).unwrap());
        o.set(
            "gegnerZauber",
            V::Arr(
                ez.into_iter()
                    .take(40)
                    .map(|((q, z), es)| {
                        let mut x = V::obj();
                        x.set("quelle", q.as_str().into())
                            .set("zauber", z.as_str().into())
                            .set("betrag", r1(es.amount).into())
                            .set("treffer", (es.hits as u64).into())
                            .set("opfer", (es.victims.len() as u64).into())
                            .set("flaeche", (es.bursts > 0).into())
                            .set("auto", avoidable_auto(es, z, present).into());
                        x
                    })
                    .collect(),
            ),
        );
    }
    o.set(
        "highlights",
        V::Arr(
            e.highlights
                .iter()
                .map(|h| {
                    let mut x = V::obj();
                    x.set("t", r1(h.t).into())
                        .set("gut", h.gut.into())
                        .set("titel", h.titel.into())
                        .set("text", h.text.as_str().into())
                        .set("guid", h.spieler.as_str().into())
                        .set("name", h.name.as_str().into())
                        .set("punkte", (h.punkte as i64).into());
                    x
                })
                .collect(),
        ),
    );
    let mut foes: Vec<(&String, &(f64, f64))> = e.foes.iter().collect();
    foes.sort_by(|a, b| (b.1).1.partial_cmp(&(a.1).1).unwrap());
    o.set(
        "gegner",
        V::Arr(
            foes.into_iter()
                .take(if full { 20 } else { 3 })
                .map(|(n, (mx, dm))| {
                    let mut g = V::obj();
                    g.set("name", n.as_str().into()).set("maxLeben", r1(*mx).into()).set("schaden", r1(*dm).into());
                    g
                })
                .collect(),
        ),
    );
    if full {
        o.set("dpsVerlauf", V::Arr(e.dps.iter().map(|x| V::Num(r1(*x))).collect()))
            .set("hpsVerlauf", V::Arr(e.hps.iter().map(|x| V::Num(r1(*x))).collect()))
            .set(
                "todesListe",
                V::Arr(
                    e.deaths
                        .iter()
                        .map(|dd| {
                            let mut x = V::obj();
                            x.set("t", r1(dd.t - e.start).into())
                                .set("name", dd.name.split('-').next().unwrap_or(&dd.name).into())
                                .set(
                                    "treffer",
                                    V::Arr(
                                        dd.hits
                                            .iter()
                                            .map(|(t, s, sp, a)| {
                                                let mut h = V::obj();
                                                h.set("t", r1(t - e.start).into()).set("quelle", s.as_str().into()).set("zauber", sp.as_str().into()).set("betrag", r1(*a).into());
                                                h
                                            })
                                            .collect(),
                                    ),
                                );
                            x
                        })
                        .collect(),
                ),
            );
    }
    o
}

/// Gespeicherte Begegnungen einlesen (Kurzform je ID) – einmal beim Start
pub fn scan_dir(dir: &Path) -> BTreeMap<String, V> {
    let mut map: BTreeMap<String, V> = BTreeMap::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for en in rd.flatten() {
            let p = en.path();
            if p.extension().map(|x| x == "json").unwrap_or(false) {
                if let Some(stem) = p.file_stem().and_then(|x| x.to_str()) {
                    if stem == "index" {
                        continue;
                    }
                    if let Ok(t) = std::fs::read_to_string(&p) {
                        if let Ok(v) = crate::value::parse_json(&t) {
                            map.insert(stem.to_string(), short_of(&v));
                        }
                    }
                }
            }
        }
    }
    map
}

/// Liste aller Begegnungen (Kurzform, neueste zuerst): gespeicherte + die im Speicher
pub fn index_v(stored: &BTreeMap<String, V>, mem: &[Encounter], live: Option<&Encounter>) -> V {
    let mut map = stored.clone();
    for e in mem {
        map.insert(e.id.clone(), short_of(&encounter_v(e, false)));
    }
    let mut list: Vec<V> = map.into_values().rev().collect();
    list.truncate(1000);
    let mut o = V::obj();
    o.set("begegnungen", V::Arr(list)).set("live", live.map(|e| short_of(&encounter_v(e, false))).unwrap_or(V::Null));
    o
}

/// Kurzform für die Liste (ohne Fähigkeiten/Verläufe), Spieler nur mit Kernwerten
fn short_of(v: &V) -> V {
    let mut o = V::obj();
    for k in ["id", "art", "name", "encounterId", "instanz", "instanzId", "schwierigkeit", "start", "dauer", "kill", "versuch", "dps", "hps", "tode", "oIlvl", "mobs"] {
        if let Some(x) = v.get(k) {
            o.set(k, x.clone());
        }
    }
    if let Some(V::Arr(ps)) = v.get("spieler") {
        o.set("spielerAnzahl", (ps.len() as u64).into());
        // Kernwerte je Spieler für Rankings und Vergleiche (ohne Fähigkeiten/Verläufe)
        o.set(
            "spieler",
            V::Arr(
                ps.iter()
                    .map(|p| {
                        let mut x = V::obj();
                        for k in ["guid", "name", "klasse", "rolle", "ilvl", "dps", "hps", "erlitten", "tode", "unterbrechungen", "entfernt"] {
                            if let Some(val) = p.get(k) {
                                x.set(k, val.clone());
                            }
                        }
                        x
                    })
                    .collect(),
            ),
        );
    }
    o
}
