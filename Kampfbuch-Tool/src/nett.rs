//! Open-World-Ranking „Die nettesten Spieler“: was Fremde (nicht in Gruppe/Schlachtzug) für dich und
//! deine Gruppe tun – Buffs, Heilung, Wiederbelebung, Entfernen von Schwächungen, Mithelfen an deinem Gegner.
//!
//! Erkannt an den Einheiten-Flags: Quelle = Spieler mit Zugehörigkeit „fremd“ (0x8), nicht feindlich;
//! Ziel = ich (0x1) oder Gruppe/Schlachtzug (0x2/0x4).
//! Gespeichert je Stunde und Spieler in `daten/nett.json`. Wird ein Log erneut eingelesen, ersetzt das die
//! gleichen Stunden – es wird also nichts doppelt gezählt.
use crate::parse::{fmt_time, hex, Line};
use crate::value::{parse_json, to_json, V};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

const TYPE_PLAYER: u64 = 0x400;
const TYPE_NPC: u64 = 0x800;
const AFFIL_OUTSIDER: u64 = 0x8;
const AFFIL_GROUP: u64 = 0x1 | 0x2 | 0x4;
const REACT_HOSTILE: u64 = 0x40;
/// derselbe Buff vom selben Spieler aufs selbe Ziel zählt höchstens alle 10 Minuten einmal
const BUFF_REPEAT: f64 = 600.0;

#[derive(Default, Clone)]
pub struct Stat {
    pub guid: String,
    pub name: String,
    pub buffs: u32,
    pub buff_names: BTreeSet<String>,
    pub heal: f64,
    pub res: u32,
    pub dispel: u32,
    pub assist: f64,
    /// Gegner meiner Gruppe, die mit seiner Hilfe gestorben sind
    pub kills: u32,
    pub zones: BTreeSet<String>,
    pub last: f64,
}

impl Stat {
    /// Punkte: Buff 3, Heilung 1 je 50 (max. 30 je Stunde), Wiederbelebung 15, Entfernen 3, Mithelfen 1 je 100 Schaden (max. 10),
    /// mit erledigter Gegner 2 (max. 20 je Stunde)
    pub fn score(&self) -> f64 {
        self.buffs as f64 * 3.0
            + (self.heal / 50.0).min(30.0)
            + self.res as f64 * 15.0
            + self.dispel as f64 * 3.0
            + (self.assist / 100.0).min(10.0)
            + (self.kills as f64 * 2.0).min(20.0)
    }
}

#[derive(Default)]
pub struct Nett {
    zone: String,
    /// (Stunde "YYYY-MM-DD HH", Spieler-GUID) -> Werte
    pub buckets: BTreeMap<(String, String), Stat>,
    last_buff: HashMap<(String, String, String), f64>,
    /// Gegner, die meine Gruppe gerade bekämpft (für „hat mitgeholfen“)
    my_npc: HashMap<String, f64>,
    /// Fremde, die an einem Gegner meiner Gruppe mitgeholfen haben (bis er stirbt)
    helpers: HashMap<String, HashSet<(String, String)>>,
    pub changed: bool,
}

impl Nett {
    fn stat(&mut self, t: f64, guid: &str, name: &str) -> &mut Stat {
        let hour = fmt_time(t)[..13].to_string();
        let zone = self.zone.clone();
        self.changed = true;
        let s = self.buckets.entry((hour, guid.to_string())).or_insert_with(|| Stat { guid: guid.to_string(), name: name.to_string(), ..Default::default() });
        s.last = s.last.max(t);
        if !zone.is_empty() {
            s.zones.insert(zone);
        }
        s
    }

    pub fn feed(&mut self, l: &Line) {
        let f = &l.f;
        let ev = f[0].as_str();
        if ev == "ZONE_CHANGE" {
            self.zone = f.get(2).cloned().filter(|z| !z.is_empty() && z != "UNKNOWN AREA").unwrap_or_default();
            return;
        }
        if f.len() < 9 {
            return;
        }
        let (src, sname, sflags) = (f[1].as_str(), f[2].as_str(), hex(&f[3]));
        let (dst, dflags) = (f[5].as_str(), hex(&f[7]));
        // Gegner gestorben: jeder Fremde, der mitgeholfen hat, bekommt einen erledigten Gegner gutgeschrieben
        if ev == "UNIT_DIED" {
            if let Some(hs) = self.helpers.remove(dst) {
                let mine = self.my_npc.get(dst).map(|t| l.t - t <= 30.0).unwrap_or(false);
                if mine {
                    for (g, n) in hs {
                        self.stat(l.t, &g, &n).kills += 1;
                    }
                }
            }
            return;
        }
        // meine Gruppe greift einen Gegner an -> merken
        if sflags & AFFIL_GROUP != 0 && dflags & TYPE_NPC != 0 && dflags & REACT_HOSTILE != 0 && (ev.ends_with("_DAMAGE") || ev == "SWING_DAMAGE_LANDED") {
            self.my_npc.insert(dst.to_string(), l.t);
            if self.my_npc.len() > 400 {
                let t = l.t;
                self.my_npc.retain(|_, v| t - *v < 30.0);
            }
        }
        let stranger = sflags & TYPE_PLAYER != 0 && sflags & AFFIL_OUTSIDER != 0 && sflags & REACT_HOSTILE == 0;
        if !stranger || src == dst {
            return;
        }
        let to_us = dflags & TYPE_PLAYER != 0 && dflags & AFFIL_GROUP != 0;
        let spell = f.get(10).cloned().unwrap_or_default();
        match ev {
            "SPELL_AURA_APPLIED" | "SPELL_AURA_REFRESH" if to_us && f.last().map(|x| x == "BUFF").unwrap_or(false) => {
                let key = (src.to_string(), dst.to_string(), spell.clone());
                let fresh = self.last_buff.get(&key).map(|t| l.t - t > BUFF_REPEAT).unwrap_or(true);
                if fresh {
                    self.last_buff.insert(key, l.t);
                    let s = self.stat(l.t, src, sname);
                    s.buffs += 1;
                    s.buff_names.insert(spell);
                }
            }
            "SPELL_HEAL" | "SPELL_PERIODIC_HEAL" if to_us => {
                // Betrag minus Überheilung, nach dem Einheiteninfo-Block (19 Felder) – Ende der Zeile: Betrag, Grund, Überheilung, Absorb, Krit
                let n = f.len();
                if n >= 5 {
                    let amount: f64 = f[n - 5].parse().unwrap_or(0.0);
                    let over: f64 = f[n - 3].parse().unwrap_or(0.0);
                    let eff = (amount - over.max(0.0)).max(0.0);
                    if eff > 0.0 {
                        self.stat(l.t, src, sname).heal += eff;
                    }
                }
            }
            "SPELL_RESURRECT" if to_us => self.stat(l.t, src, sname).res += 1,
            "SPELL_DISPEL" if to_us => self.stat(l.t, src, sname).dispel += 1,
            _ if (ev.ends_with("_DAMAGE") || ev == "SWING_DAMAGE_LANDED") && dflags & TYPE_NPC != 0 => {
                if let Some(t0) = self.my_npc.get(dst) {
                    if l.t - t0 <= 15.0 {
                        // Betrag steht nach dem Einheiteninfo-Block; grob: erstes ganzzahliges Feld nach Feld 12+19
                        let start = if ev.starts_with("SWING") { 9 } else { 12 };
                        let amount: f64 = f.get(start + 19).and_then(|x| x.parse().ok()).unwrap_or(0.0);
                        if amount > 0.0 {
                            self.stat(l.t, src, sname).assist += amount;
                            self.helpers.entry(dst.to_string()).or_default().insert((src.to_string(), sname.to_string()));
                            if self.helpers.len() > 400 {
                                let live: HashSet<String> = self.my_npc.keys().cloned().collect();
                                self.helpers.retain(|k, _| live.contains(k));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn stat_v(h: &str, s: &Stat) -> V {
    let mut o = V::obj();
    o.set("stunde", h.into())
        .set("guid", s.guid.as_str().into())
        .set("name", s.name.as_str().into())
        .set("buffs", (s.buffs as u64).into())
        .set("buffNamen", V::Arr(s.buff_names.iter().map(|x| V::Str(x.clone())).collect()))
        .set("heilung", ((s.heal * 10.0).round() / 10.0).into())
        .set("wiederbelebt", (s.res as u64).into())
        .set("entfernt", (s.dispel as u64).into())
        .set("mitgeholfen", ((s.assist * 10.0).round() / 10.0).into())
        .set("mobs", (s.kills as u64).into())
        .set("zonen", V::Arr(s.zones.iter().map(|x| V::Str(x.clone())).collect()))
        .set("punkte", ((s.score() * 10.0).round() / 10.0).into())
        .set("zuletzt", fmt_time(s.last).into());
    o
}

/// Gespeicherte Stunden laden (Schlüssel Stunde|GUID -> JSON)
pub fn load(p: &Path) -> BTreeMap<String, V> {
    let mut m = BTreeMap::new();
    if let Ok(t) = std::fs::read_to_string(p) {
        if let Ok(V::Obj(o)) = parse_json(&t) {
            if let Some((_, V::Arr(list))) = o.iter().find(|(k, _)| k == "stunden") {
                for e in list {
                    if let (Some(h), Some(g)) = (e.get("stunde").and_then(|x| x.as_str()), e.get("guid").and_then(|x| x.as_str())) {
                        m.insert(format!("{}|{}", h, g), e.clone());
                    }
                }
            }
        }
    }
    m
}

/// Gespeichertes und Aktuelles zusammenführen (aktuelle Stunden ersetzen gespeicherte), JSON für Datei und Web
pub fn merged_json(stored: &BTreeMap<String, V>, cur: &Nett) -> String {
    let mut m = stored.clone();
    for ((h, g), s) in &cur.buckets {
        m.insert(format!("{}|{}", h, g), stat_v(h, s));
    }
    let mut o = V::obj();
    o.set("stunden", V::Arr(m.into_values().collect()));
    to_json(&o, false)
}
