//! Auswertung des Kampflogs: eigene Treffer je Fähigkeit, Kämpfe, Procs.
use crate::parse::{hex, is_float, is_int, Line};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

/// Schlüssel für den automatischen Nahkampf (wie das Spiel: Zauber 6603 "Angreifen")
pub const SWING_ID: u64 = 6603;
/// Begleiter-Fähigkeiten bekommen diesen Aufschlag auf die Zauber-ID
pub const PET_FLAG: u64 = 1 << 40;
/// Sekunden ohne eigenen Schaden, nach denen ein Kampf als beendet gilt
pub const GAP: f64 = 8.0;
/// so lange vor dem ersten Treffer zählen Zauber/Auren noch zum Kampf (Eröffner, Vorab-Buffs)
const PRE: f64 = 3.0;

#[derive(Clone, Debug, Default)]
pub struct Ab {
    pub id: u64,
    pub name: String,
    pub school: u32,
    pub casts: u64,
    pub hits: u64,  // gelandet, nicht kritisch
    pub crits: u64, // gelandet, kritisch
    pub glancing: u64,
    pub crushing: u64,
    pub ticks: u64, // davon periodisch (DoT)
    pub offhand: u64,
    pub total: f64,
    pub normal_total: f64,
    pub crit_total: f64,
    pub nmin: f64,
    pub nmax: f64,
    pub cmin: f64,
    pub cmax: f64,
    pub misses: BTreeMap<String, u64>,
    pub resisted: f64,
    pub blocked: f64,
    pub absorbed: f64,
    pub overkill: f64,
    /// Schaden über ein Schadensschild (z. B. Dornen), kein eigener Angriff
    pub shield: bool,
    /// Rohschaden (vor Rüstung) und tatsächlicher Schaden der Treffer, die einen Rohbetrag haben
    pub base_total: f64,
    pub base_amount: f64,
    /// Rohschaden normaler Direkttreffer gegen die Angriffskraft, je Machttyp/Gestalt (3 = Energie/Katze, 1 = Wut/Bär, 0 = Mana)
    pub reg: BTreeMap<String, Reg>,
    /// Machttyp der Kosten (3 Energie, 1 Wut, 0 Mana)
    pub ptype: Option<String>,
    /// Energie-/Wut-/Manakosten der Wirkungen (aus dem erweiterten Log)
    pub energy_sum: f64,
    pub energy_n: u64,
    /// Wirkungen ohne Kosten (z. B. nach Freizaubern)
    pub free: u64,
    /// Finisher: je Anzahl verbrauchter Combo-Punkte
    pub cp: BTreeMap<u32, CpStat>,
}

/// Lineare Regression y = a + b·x (Summen, zusammenführbar)
#[derive(Clone, Debug, Default)]
pub struct Reg {
    pub n: f64,
    pub sx: f64,
    pub sy: f64,
    pub sxx: f64,
    pub sxy: f64,
}

impl Reg {
    pub fn add(&mut self, x: f64, y: f64) {
        self.n += 1.0;
        self.sx += x;
        self.sy += y;
        self.sxx += x * x;
        self.sxy += x * y;
    }
    pub fn merge(&mut self, o: &Reg) {
        self.n += o.n;
        self.sx += o.sx;
        self.sy += o.sy;
        self.sxx += o.sxx;
        self.sxy += o.sxy;
    }
    /// Varianz von x
    pub fn var_x(&self) -> f64 {
        if self.n < 2.0 {
            return 0.0;
        }
        (self.sxx - self.sx * self.sx / self.n) / self.n
    }
    /// Steigung b, wenn x genug streut
    pub fn slope(&self) -> Option<f64> {
        let v = self.var_x();
        if self.n < 30.0 || v < 100.0 {
            return None;
        }
        Some((self.sxy - self.sx * self.sy / self.n) / self.n / v)
    }
}

#[derive(Clone, Debug, Default)]
pub struct CpStat {
    pub casts: u64,
    pub dmg: f64,
    pub hits: u64,
}

/// Ein Buff auf mir während eines Kampfes
#[derive(Clone, Debug, Default)]
pub struct BuffUp {
    pub name: String,
    /// Name des Wirkers (leer = unbekannt, z. B. schon vor dem Log aktiv)
    pub src: String,
    pub uptime: f64,
    pub at_start: bool,
}

/// Schaden eines Gruppenmitglieds (während meiner Kämpfe)
#[derive(Clone, Debug, Default)]
pub struct Grp {
    pub dmg: f64,
    pub hits: u64,
    pub crits: u64,
    pub pet: bool,
    pub spells: BTreeMap<u64, (String, f64)>,
}

impl Grp {
    pub fn merge(&mut self, o: &Grp) {
        self.dmg += o.dmg;
        self.hits += o.hits;
        self.crits += o.crits;
        self.pet |= o.pet;
        for (k, (n, d)) in &o.spells {
            self.spells.entry(*k).or_insert_with(|| (n.clone(), 0.0)).1 += d;
        }
    }
}

/// Ein Schadensereignis (Suffix) zerlegt
pub struct Dmg {
    pub amount: f64,
    pub base: Option<f64>,
    pub crit: bool,
    pub glancing: bool,
    pub crushing: bool,
    pub offhand: bool,
    pub absorbed: f64,
    pub blocked: f64,
    pub resisted: f64,
    pub school: u32,
    pub overkill: f64,
}

/// Feldpositionen: alt  Betrag,Overkill,Schule,Widerst.,Geblockt,Absorb.,Krit,Streif,Schmett.,Nebenhand
///                 neu  Betrag,Rohbetrag,Overkill,Schule,Widerst.,Geblockt,Absorb.,Krit,Streif,Schmett.[,ST/AOE]
pub fn parse_dmg(r: &[String], base: bool) -> Option<Dmg> {
    let o = if base { 1 } else { 0 };
    if r.len() < 9 + o {
        return None;
    }
    let ci = 6 + o;
    Some(Dmg {
        amount: num(r.first()),
        base: if base { r.get(1).and_then(|x| x.parse::<f64>().ok()).filter(|x| *x > 0.0) } else { None },
        crit: r[ci] == "1",
        glancing: r.get(ci + 1).map(|x| x == "1").unwrap_or(false),
        crushing: r.get(ci + 2).map(|x| x == "1").unwrap_or(false),
        offhand: !base && r.get(ci + 3).map(|x| x == "1").unwrap_or(false),
        absorbed: num(r.get(ci - 1)),
        blocked: num(r.get(ci - 2)),
        resisted: num(r.get(ci - 3)),
        school: school_of(&r[ci - 4]),
        overkill: num(r.get(ci - 5 - o)),
    })
}

/// Kosten, Combo-Punkte und Machttyp aus "Machttyp" und "Kosten" (mehrere durch | getrennt, z. B. "3|4" / "30|1")
fn power(types: &str, costs: &str) -> (Option<f64>, u32, Option<String>) {
    let mut cost = None;
    let mut cp = 0;
    let mut ty = None;
    for (t, c) in types.split('|').zip(costs.split('|')) {
        let c: f64 = c.trim().parse().unwrap_or(0.0);
        match t.trim() {
            "4" => cp = c.max(0.0) as u32,
            x @ ("0" | "1" | "2" | "3" | "6") if cost.is_none() => {
                cost = Some(c.max(0.0));
                ty = Some(x.to_string());
            }
            _ => {}
        }
    }
    (cost, cp, ty)
}

impl Ab {
    /// AP-Steigung aus der Gestalt mit den meisten Messungen
    pub fn ap_slope(&self) -> Option<f64> {
        self.reg.values().max_by(|a, b| a.n.partial_cmp(&b.n).unwrap()).and_then(|r| r.slope())
    }
}

impl Ab {
    pub fn new(id: u64, name: &str, school: u32) -> Ab {
        Ab { id, name: name.to_string(), school, nmin: f64::MAX, cmin: f64::MAX, ..Default::default() }
    }
    pub fn landed(&self) -> u64 {
        self.hits + self.crits
    }
    pub fn missed(&self) -> u64 {
        self.misses.values().sum()
    }
    pub fn merge(&mut self, o: &Ab) {
        if self.name.is_empty() {
            self.name = o.name.clone();
        }
        if self.school == 0 {
            self.school = o.school;
        }
        self.casts += o.casts;
        self.hits += o.hits;
        self.crits += o.crits;
        self.glancing += o.glancing;
        self.crushing += o.crushing;
        self.ticks += o.ticks;
        self.offhand += o.offhand;
        self.total += o.total;
        self.normal_total += o.normal_total;
        self.crit_total += o.crit_total;
        self.nmin = self.nmin.min(o.nmin);
        self.nmax = self.nmax.max(o.nmax);
        self.cmin = self.cmin.min(o.cmin);
        self.cmax = self.cmax.max(o.cmax);
        for (k, v) in &o.misses {
            *self.misses.entry(k.clone()).or_insert(0) += v;
        }
        self.resisted += o.resisted;
        self.blocked += o.blocked;
        self.absorbed += o.absorbed;
        self.overkill += o.overkill;
        self.shield |= o.shield;
        self.base_total += o.base_total;
        self.base_amount += o.base_amount;
        for (k, r) in &o.reg {
            self.reg.entry(k.clone()).or_default().merge(r);
        }
        if self.ptype.is_none() {
            self.ptype = o.ptype.clone();
        }
        self.energy_sum += o.energy_sum;
        self.energy_n += o.energy_n;
        self.free += o.free;
        for (k, c) in &o.cp {
            let e = self.cp.entry(*k).or_default();
            e.casts += c.casts;
            e.dmg += c.dmg;
            e.hits += c.hits;
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Counted {
    pub name: String,
    pub n: u64,
}

/// Eigene Heilung je Zauber: effektiv, Überheilung, Treffer, Krits, HoT-Ticks
#[derive(Clone, Debug, Default)]
pub struct HealAb {
    pub name: String,
    pub eff: f64,
    pub over: f64,
    pub hits: u64,
    pub crits: u64,
    pub ticks: u64,
    /// effektive Heilung nur aus direkten (nicht periodischen) Treffern
    pub direct_eff: f64,
}

impl HealAb {
    pub fn merge(&mut self, o: &HealAb) {
        if self.name.is_empty() {
            self.name = o.name.clone();
        }
        self.eff += o.eff;
        self.over += o.over;
        self.hits += o.hits;
        self.crits += o.crits;
        self.ticks += o.ticks;
        self.direct_eff += o.direct_eff;
    }
}

#[derive(Clone, Debug, Default)]
pub struct Fight {
    pub id: u64,
    pub start: f64,
    pub end: f64,
    /// Gegenstandsstufe aus der Einheiteninfo des erweiterten Kampflogs (NICHT die Charakterstufe)
    pub ilvl: Option<u32>,
    pub ap: Option<f64>,
    pub abilities: BTreeMap<u64, Ab>,
    /// eigene Heilung (auf mich und andere) je Zauber
    pub heals: BTreeMap<u64, HealAb>,
    pub auras: BTreeMap<u64, Counted>, // Auren von mir auf mir (Proc-Kandidaten)
    pub extra: BTreeMap<u64, Counted>, // Extra-Angriffe (z. B. Hand der Gerechtigkeit)
    pub energize: BTreeMap<u64, Counted>, // Energie/Wut/Mana von mir an mich (Proc-Kandidaten, z. B. Blutraserei)
    pub debuffs: BTreeMap<u64, Counted>, // Auren von mir auf Gegnern (Auftragungen + Auffrischungen, z. B. Waffen-DoT-Procs)
    pub refresh: BTreeMap<u64, Counted>, // davon Auffrischungen einer noch laufenden Aura
    pub group: BTreeMap<String, Grp>,    // Gruppenmitglieder (Name -> Schaden), nur während meiner Kämpfe
    pub buffs: BTreeMap<u64, BuffUp>,    // Buffs auf mir (Laufzeit im Kampf, aktiv bei Kampfbeginn)
    pub targets: BTreeMap<String, f64>,
    pub total: f64,
    /// Zeitreihen in 1-s-Schritten ab `start`: mein Schaden, Gruppenschaden, erlittener Schaden
    pub series: Vec<f64>,
    pub grp_series: Vec<f64>,
    pub taken_series: Vec<f64>,
    /// eigene Heilung je Sekunde: wirksam und Überheilung
    pub heal_series: Vec<f64>,
    pub over_series: Vec<f64>,
    /// Leben der Gegner (GUID -> Name, Max-HP, Verlauf (Zeit, Anteil))
    pub foes: BTreeMap<String, Foe>,
    /// meine Max-HP (aus der Einheiteninfo)
    pub my_maxhp: f64,
    /// Ereignisse für den Verlauf (Buffs, Procs, Tode)
    pub marks: Vec<Mark>,
    /// größte Treffer des Kampfes
    pub top_hits: Vec<Mark>,
    /// Bossbegegnung (ENCOUNTER_START) und Zone
    pub encounter: Option<String>,
    pub zone: Option<String>,
    /// Boss eines Schlachtzugs (Gruppengröße laut ENCOUNTER_START über 5)
    pub raid: bool,
    /// Ausgang der Begegnung (None = läuft noch) und wievielter Versuch
    pub sieg: Option<bool>,
    pub versuch: u32,
    /// Name der Instanz (nicht der Unterzone)
    pub instanz: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Foe {
    pub name: String,
    pub maxhp: f64,
    pub hp: Vec<(f64, f64)>,
}

#[derive(Clone, Debug, Default)]
pub struct Mark {
    pub t: f64,
    /// "aura+", "aura-", "proc", "tod", "ichTot", "boss", "krit", "treffer"
    pub kind: &'static str,
    pub id: u64,
    pub name: String,
    pub src: String,
    pub amount: f64,
}

/// Grenze für Zeitreihen und Ereignisse je Kampf
const MAX_SERIES: usize = 3600;
const MAX_MARKS: usize = 400;
const MAX_TOP: usize = 8;

fn add_at(v: &mut Vec<f64>, i: usize, x: f64) {
    if i >= MAX_SERIES {
        return;
    }
    if v.len() <= i {
        v.resize(i + 1, 0.0);
    }
    v[i] += x;
}

impl Fight {
    pub fn duration(&self) -> f64 {
        (self.end - self.start).max(1.0)
    }
    fn slot(&self, t: f64) -> usize {
        (t - self.start).max(0.0) as usize
    }
    pub fn add_mark(&mut self, m: Mark) {
        if self.marks.len() < MAX_MARKS {
            self.marks.push(m);
        }
    }
    fn add_top(&mut self, m: Mark) {
        if self.top_hits.len() >= MAX_TOP && self.top_hits.last().map(|x| x.amount >= m.amount).unwrap_or(false) {
            return;
        }
        self.top_hits.push(m);
        self.top_hits.sort_by(|a, b| b.amount.partial_cmp(&a.amount).unwrap());
        self.top_hits.truncate(MAX_TOP);
    }
    /// Leben eines Gegners merken (höchstens ein Wert pro Sekunde)
    fn foe_hp(&mut self, guid: &str, name: &str, t: f64, cur: f64, max: f64) {
        if max <= 0.0 || (self.foes.len() >= 40 && !self.foes.contains_key(guid)) {
            return;
        }
        let rel = t - self.start;
        let fo = self.foes.entry(guid.to_string()).or_insert_with(|| Foe { name: name.to_string(), ..Default::default() });
        fo.maxhp = fo.maxhp.max(max);
        let p = (cur / max).clamp(0.0, 1.0);
        let full = fo.hp.len() >= MAX_SERIES;
        match fo.hp.last_mut() {
            Some(l) if rel - l.0 < 1.0 => l.1 = p,
            _ if !full => fo.hp.push((rel, p)),
            _ => {}
        }
    }
    /// Gegner mit den meisten Max-HP
    pub fn main_foe(&self) -> Option<&Foe> {
        // heißt ein Gegner wie die Begegnung, ist er der Boss – auch wenn ein anderer mehr Leben hat
        let is_boss = |f: &Foe| self.encounter.as_deref() == Some(f.name.as_str());
        self.foes.values().max_by(|a, b| is_boss(a).cmp(&is_boss(b)).then(a.maxhp.partial_cmp(&b.maxhp).unwrap()))
    }
    /// Elite/Boss: Bossbegegnung oder ein Gegner mit deutlich mehr Leben als ich
    pub fn is_elite(&self) -> bool {
        self.encounter.is_some() || (self.my_maxhp > 0.0 && self.main_foe().map(|f| f.maxhp >= ELITE_HP_RATIO * self.my_maxhp).unwrap_or(false))
    }
}

/// Ab diesem Verhältnis Gegner-Max-HP / eigene Max-HP gilt ein Gegner als Elite
pub const ELITE_HP_RATIO: f64 = 2.5;

pub struct Analyzer {
    pub me: Option<String>,
    pub me_name: Option<String>,
    pub advanced: Option<bool>,
    pub log_version: Option<String>,
    adv: HashMap<&'static str, usize>,
    pub fights: Vec<Fight>,
    pub cur: Option<Fight>,
    pre_casts: VecDeque<(f64, u64, String, u32, Option<f64>, u32, Option<String>)>,
    /// Machttyp meiner letzten Einheiteninfo (zeigt die Gestalt)
    last_ptype: Option<String>,
    /// Gruppenschaden mitzählen (abschaltbar)
    pub group_enabled: bool,
    last_ap: Option<f64>,
    /// letzte Finisher-Wirkung je Zauber: (Zeit, Combo-Punkte)
    pending_cp: HashMap<u64, (f64, u32)>,
    /// gerade aktive Buffs auf mir: id -> (Name, Wirker, seit)
    active_buffs: HashMap<u64, (String, String, f64)>,
    /// Zeitpunkte, an denen ein Buff laut Log endete (für den Abgleich mit dem Addon)
    pub buff_removed: HashMap<u64, Vec<f64>>,
    pre_auras: VecDeque<(f64, u64, String)>,
    pub ever_cast: HashSet<u64>,
    /// laufende Bossbegegnung und aktuelle Zone
    pub encounter: Option<String>,
    /// offene Bosse (id, besiegt?) – mehrere gleichzeitig zählen als eine Begegnung – und deren Instanz
    enc_open: Vec<(String, bool)>,
    enc_ok: bool,
    enc_inst: String,
    /// Instanz-ID -> zuerst gesehener Zonenname (Unterzonen melden sich später unter derselben ID)
    inst_names: HashMap<String, String>,
    /// Versuche je Boss: (Anzahl, Zeitpunkt)
    enc_try: HashMap<String, (u32, f64)>,
    pub zone: Option<String>,
    last_my_maxhp: f64,
    next_id: u64,
    pub lines: u64,
    #[allow(dead_code)]
    pub bad_lines: u64,
    pub last_t: f64,
}

impl Default for Analyzer {
    fn default() -> Self {
        Analyzer {
            me: None,
            me_name: None,
            advanced: None,
            log_version: None,
            adv: HashMap::new(),
            fights: Vec::new(),
            cur: None,
            pre_casts: VecDeque::new(),
            group_enabled: true,
            last_ap: None,
            last_ptype: None,
            pending_cp: HashMap::new(),
            active_buffs: HashMap::new(),
            buff_removed: HashMap::new(),
            pre_auras: VecDeque::new(),
            ever_cast: HashSet::new(),
            encounter: None,
            enc_open: Vec::new(),
            enc_ok: true,
            enc_inst: String::new(),
            inst_names: HashMap::new(),
            enc_try: HashMap::new(),
            zone: None,
            last_my_maxhp: 0.0,
            next_id: 1,
            lines: 0,
            bad_lines: 0,
            last_t: 0.0,
        }
    }
}

fn school_of(s: &str) -> u32 {
    let s = s.trim();
    if s.starts_with("0x") || s.starts_with("0X") {
        hex(s) as u32
    } else {
        s.parse().unwrap_or(0)
    }
}

fn num(s: Option<&String>) -> f64 {
    s.and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0).max(0.0)
}

const TYPE_PLAYER: u64 = 0x400;
const MINE: u64 = 0x1;
const PET_OR_GUARDIAN: u64 = 0x3000;

impl Analyzer {
    /// Länge des "erweiterten" Blocks (Einheiteninfo) ab `start`, 0 wenn keiner da ist.
    /// Erkannt am Ende des Blocks: posX, posY (Komma), uiMapID (ganz), Blickrichtung (Komma), Stufe (ganz).
    fn adv_len(&mut self, fam: &'static str, f: &[String], start: usize, src: &str) -> usize {
        let fits = |n: usize| -> bool {
            let p = start + n;
            if p > f.len() || n < 6 {
                return false;
            }
            let g = &f[start];
            let guid_ok = g == src || g.contains('-') || g.chars().all(|c| c == '0');
            guid_ok && is_float(&f[p - 5]) && is_float(&f[p - 4]) && is_int(&f[p - 3]) && is_float(&f[p - 2]) && is_int(&f[p - 1])
        };
        if let Some(&n) = self.adv.get(fam) {
            if fits(n) {
                return n;
            }
        }
        for n in [17usize, 16, 18, 19, 15, 20] {
            if fits(n) {
                self.adv.insert(fam, n);
                if self.advanced.is_none() {
                    self.advanced = Some(true);
                }
                return n;
            }
        }
        0
    }

    fn close_if_idle(&mut self, t: f64) {
        if let Some(c) = &self.cur {
            if t - c.end > self.gap() {
                let c = self.cur.take().unwrap();
                self.finish(c);
            }
        }
    }

    /// Kampf abschließen: Laufzeit der noch aktiven Buffs bis Kampfende gutschreiben
    fn finish(&mut self, mut c: Fight) {
        // Begegnung, an der ich nicht beteiligt war
        if c.encounter.is_some() && c.total <= 0.0 && c.heals.is_empty() {
            return;
        }
        for (id, (name, src, since)) in &self.active_buffs {
            let from = since.max(c.start);
            if c.end > from {
                let b = c.buffs.entry(*id).or_insert_with(|| BuffUp { name: name.clone(), src: src.clone(), ..Default::default() });
                b.uptime += c.end - from;
            }
        }
        self.fights.push(c);
    }

    fn end_encounter(&mut self, t: f64, ok: bool) {
        self.enc_open.clear();
        let n = self.encounter.take().unwrap_or_default();
        if let Some(mut c) = self.cur.take() {
            c.end = c.end.max(t);
            c.sieg = Some(ok);
            c.add_mark(Mark { t, kind: "bossEnde", name: n.clone(), amount: if ok { 1.0 } else { 0.0 }, ..Default::default() });
            self.finish(c);
        }
        if ok {
            self.enc_try.remove(&n);
        }
    }

    /// Laufenden Kampf abschließen (z. B. am Dateiende im Einmal-Modus)
    pub fn flush(&mut self) {
        if let Some(c) = self.cur.take() {
            self.finish(c);
        }
    }

    /// Buff-Ereignis auf mir (von wem auch immer)
    fn buff_event(&mut self, ev: &str, t: f64, id: u64, name: &str, src_name: &str) {
        let open = self.open_recent(t);
        if open && ev != "SPELL_AURA_REFRESH" {
            let kind = if ev == "SPELL_AURA_REMOVED" { "aura-" } else { "aura+" };
            let fi = self.cur.as_mut().unwrap();
            fi.add_mark(Mark { t, kind, id, name: name.to_string(), src: src_name.to_string(), amount: 0.0 });
        }
        match ev {
            "SPELL_AURA_APPLIED" => {
                self.active_buffs.entry(id).or_insert_with(|| (name.to_string(), src_name.to_string(), t));
                if open {
                    let fi = self.cur.as_mut().unwrap();
                    fi.buffs.entry(id).or_insert_with(|| BuffUp { name: name.to_string(), src: src_name.to_string(), ..Default::default() });
                }
            }
            "SPELL_AURA_REFRESH" => {
                if !self.active_buffs.contains_key(&id) {
                    // lief schon vorher (vor dem Log) -> ab Kampfbeginn als aktiv werten
                    let since = if open { self.cur.as_ref().unwrap().start } else { t };
                    self.active_buffs.insert(id, (name.to_string(), src_name.to_string(), since));
                    if open {
                        let fi = self.cur.as_mut().unwrap();
                        fi.buffs.entry(id).or_insert_with(|| BuffUp { name: name.to_string(), src: src_name.to_string(), at_start: true, ..Default::default() });
                    }
                }
            }
            "SPELL_AURA_REMOVED" => {
                self.buff_removed.entry(id).or_default().push(t);
                let since = self.active_buffs.remove(&id).map(|x| x.2);
                if open {
                    let fi = self.cur.as_mut().unwrap();
                    // unbekannter Beginn = lief schon vor dem Kampf
                    let from = since.unwrap_or(fi.start).max(fi.start);
                    let b = fi.buffs.entry(id).or_insert_with(|| BuffUp { name: name.to_string(), src: src_name.to_string(), at_start: since.is_none(), ..Default::default() });
                    if t > from {
                        b.uptime += t - from;
                    }
                }
            }
            _ => {}
        }
    }

    fn fight(&mut self, t: f64) -> &mut Fight {
        self.close_if_idle(t);
        if self.cur.is_none() {
            let mut fi = Fight {
                id: self.next_id,
                start: t,
                end: t,
                encounter: self.encounter.clone(),
                zone: self.zone.clone(),
                my_maxhp: self.last_my_maxhp,
                ..Default::default()
            };
            self.next_id += 1;
            while let Some((bt, id, name, school, cost, cp, ty)) = self.pre_casts.pop_front() {
                if t - bt <= PRE {
                    let ab = fi.abilities.entry(id).or_insert_with(|| Ab::new(id, &name, school));
                    add_cast(ab, cost, cp, ty);
                    fi.start = fi.start.min(bt);
                }
            }
            for (id, (name, src, _)) in &self.active_buffs {
                fi.buffs.insert(*id, BuffUp { name: name.clone(), src: src.clone(), uptime: 0.0, at_start: true });
            }
            while let Some((bt, id, name)) = self.pre_auras.pop_front() {
                if t - bt <= PRE {
                    fi.auras.entry(id).or_insert_with(|| Counted { name, n: 0 }).n += 1;
                }
            }
            self.cur = Some(fi);
        }
        self.cur.as_mut().unwrap()
    }

    fn open_recent(&self, t: f64) -> bool {
        matches!(&self.cur, Some(c) if t - c.end <= self.gap())
    }

    /// Während einer Bossbegegnung darf es längere Pausen geben (Phasen, Laufwege)
    fn gap(&self) -> f64 {
        if self.encounter.is_some() {
            900.0 // die Begegnung endet mit ENCOUNTER_END, nicht durch eine Pause
        } else {
            GAP
        }
    }

    /// Neueres Schadensformat (ab Kampflog-Version 20): Betrag, Rohbetrag, Overkill, Schule, ...
    fn base_layout(&self, r: &[String], school: u32) -> bool {
        if let Some(v) = self.log_version.as_ref().and_then(|v| v.parse::<u32>().ok()) {
            return v >= 20;
        }
        r.len() >= 10 && school_of(&r[3]) == school && school_of(&r[2]) != school
    }

    pub fn feed(&mut self, l: &Line) {
        self.lines += 1;
        let f = &l.f;
        let ev = f[0].as_str();
        if ev == "COMBAT_LOG_VERSION" {
            self.log_version = f.get(1).cloned();
            if let Some(i) = f.iter().position(|x| x == "ADVANCED_LOG_ENABLED") {
                self.advanced = Some(f.get(i + 1).map(|x| x == "1").unwrap_or(false));
            }
            return;
        }
        match ev {
            "ENCOUNTER_START" => {
                let (id, n) = (f.get(1).cloned().unwrap_or_default(), f.get(2).cloned().unwrap_or_default());
                let raid = num(f.get(4)) > 5.0;
                self.enc_open.push((id, false));
                if let (Some(old), Some(fi)) = (self.encounter.clone(), self.cur.as_mut()) {
                    // zweiter Boss derselben Begegnung
                    let both = format!("{} & {}", old, n);
                    fi.encounter = Some(both.clone());
                    fi.raid |= raid;
                    fi.add_mark(Mark { t: l.t, kind: "boss", name: n, ..Default::default() });
                    self.encounter = Some(both);
                    return;
                }
                // Trash davor ist ein eigener Kampf; nur der Pull selbst (wenige Sekunden) gehört schon zum Boss
                self.close_if_idle(l.t);
                if self.cur.as_ref().map(|c| l.t - c.start > 5.0).unwrap_or(false) {
                    let c = self.cur.take().unwrap();
                    self.finish(c);
                }
                self.enc_ok = true;
                self.enc_inst = f.get(5).cloned().unwrap_or_default();
                let e = self.enc_try.entry(n.clone()).or_insert((0, l.t));
                // nach 6 h Pause neu zählen (neue ID/Woche)
                *e = if l.t - e.1 > 21600.0 { (1, l.t) } else { (e.0 + 1, l.t) };
                let versuch = e.0;
                let instanz = self.inst_names.get(&self.enc_inst).cloned().or_else(|| self.zone.clone());
                self.encounter = Some(n.clone());
                // ab hier zählt die ganze Begegnung, auch wenn ich (als Heiler) keinen Schaden mache
                let fi = self.fight(l.t);
                fi.end = fi.end.max(l.t);
                fi.encounter = Some(n.clone());
                fi.raid = raid;
                fi.versuch = versuch;
                fi.instanz = instanz;
                fi.add_mark(Mark { t: l.t, kind: "boss", name: n, ..Default::default() });
                return;
            }
            "ENCOUNTER_END" => {
                let id = f.get(1).cloned().unwrap_or_default();
                let ok = f.get(5).map(|x| x == "1").unwrap_or(false);
                if !self.enc_open.iter().any(|x| x.0 == id) {
                    return; // Anfang nicht im Log
                }
                self.enc_open.retain(|x| x.0 != id);
                self.enc_ok &= ok;
                if self.enc_open.is_empty() {
                    let ok = self.enc_ok;
                    self.end_encounter(l.t, ok);
                }
                return;
            }
            "ZONE_CHANGE" => {
                // Instanz verlassen, ohne dass das Ende im Log steht
                if self.encounter.is_some() && !self.enc_inst.is_empty() && f.get(1) != Some(&self.enc_inst) {
                    self.end_encounter(l.t, false);
                }
                self.zone = f.get(2).cloned().filter(|z| !z.is_empty() && z != "UNKNOWN AREA");
                if let (Some(id), Some(z)) = (f.get(1), &self.zone) {
                    self.inst_names.entry(id.clone()).or_insert_with(|| z.clone());
                }
                return;
            }
            _ => {}
        }
        if f.len() < 9 {
            return;
        }
        self.last_t = l.t;
        let src = f[1].as_str();
        let sflags = hex(&f[3]);
        let dst = f[5].as_str();
        let dflags = hex(&f[7]);

        // Wer bin ich? Erste Quelle "meine" + "Spieler"
        if self.me.is_none() && src.starts_with("Player-") && sflags & MINE != 0 && sflags & TYPE_PLAYER != 0 && sflags & PET_OR_GUARDIAN == 0 {
            self.me = Some(src.to_string());
            self.me_name = Some(f[2].clone());
        }
        let me = match &self.me {
            Some(m) => m.clone(),
            None => return,
        };
        let is_me = src == me;
        let is_pet = !is_me && sflags & MINE != 0 && sflags & PET_OR_GUARDIAN != 0;

        // Tode im Kampf (Gegner und ich)
        if ev == "UNIT_DIED" {
            // Totstellen (letztes Feld 1) ist kein Tod
            if f.last().map(|x| x == "1").unwrap_or(false) && f.len() > 9 {
                return;
            }
            if self.open_recent(l.t) {
                let fi = self.cur.as_mut().unwrap();
                if dst == me {
                    fi.add_mark(Mark { t: l.t, kind: "ichTot", name: f[6].clone(), ..Default::default() });
                } else if fi.targets.contains_key(&f[6]) || fi.foes.contains_key(dst) {
                    fi.add_mark(Mark { t: l.t, kind: "tod", name: f[6].clone(), ..Default::default() });
                }
            }
            return;
        }

        // Präfix
        let (fam, start, id, name, school): (&'static str, usize, u64, String, u32) = if ev.starts_with("SWING_") {
            ("swing", 9, SWING_ID, "Nahkampf (automatisch)".to_string(), 1)
        } else if ev.starts_with("SPELL_") || ev.starts_with("RANGE_") || ev.starts_with("DAMAGE_") {
            if f.len() < 12 {
                return;
            }
            ("spell", 12, f[9].parse().unwrap_or(0), f[10].clone(), school_of(&f[11]))
        } else {
            return;
        };

        let is_damage = ev.ends_with("_DAMAGE") || ev == "DAMAGE_SHIELD" || ev == "DAMAGE_SPLIT";
        let is_missed = ev.ends_with("_MISSED");

        // Einheiteninfo: meine Max-HP und das Leben meiner Ziele (für Elite-Erkennung und Verlauf)
        if is_damage || ev == "SWING_DAMAGE_LANDED" || ev == "SPELL_CAST_SUCCESS" {
            let n = self.adv_len(fam, f, start, src);
            if n > 0 {
                let (cur, max) = (num(f.get(start + 2)), num(f.get(start + 3)));
                if f[start] == me {
                    if max > 0.0 {
                        self.last_my_maxhp = max;
                        if self.open_recent(l.t) {
                            let fi = self.cur.as_mut().unwrap();
                            fi.my_maxhp = fi.my_maxhp.max(max);
                        }
                    }
                } else if ev == "SWING_DAMAGE_LANDED" && (is_me || is_pet) && f[start] == dst && self.open_recent(l.t) {
                    let dn = f[6].clone();
                    self.cur.as_mut().unwrap().foe_hp(dst, &dn, l.t, cur, max);
                }
            }
        }

        // Buffs auf mir (auch von anderen, z. B. Rudelführer, Segen)
        if dst == me && (ev == "SPELL_AURA_APPLIED" || ev == "SPELL_AURA_REFRESH" || ev == "SPELL_AURA_REMOVED") && f.last().map(|x| x == "BUFF").unwrap_or(false) {
            let sname = f[2].clone();
            self.buff_event(ev, l.t, id, &name, &sname);
        }

        // Gruppe/Schlachtzug (Spieler und ihre Begleiter), nur während meiner Kämpfe
        let is_group = !is_me && !is_pet && sflags & (0x2 | 0x4) != 0 && sflags & (TYPE_PLAYER | PET_OR_GUARDIAN) != 0;
        if is_group {
            if !is_damage || !self.group_enabled || dflags & (MINE | 0x2 | 0x4) != 0 || !self.open_recent(l.t) {
                return;
            }
            let n = self.adv_len(fam, f, start, src);
            let s = (start + n).min(f.len());
            let base = self.base_layout(&f[s..], school);
            if let Some(d) = parse_dmg(&f[s..], base) {
                let fi = self.cur.as_mut().unwrap();
                // Bossleben auch aus Treffern der Gruppe (Heiler treffen den Boss selbst kaum)
                if n > 0 && fi.encounter.is_some() && f[start] == dst {
                    fi.foe_hp(dst, &f[6], l.t, num(f.get(start + 2)), num(f.get(start + 3)));
                }
                let i = fi.slot(l.t);
                add_at(&mut fi.grp_series, i, d.amount);
                let g = fi.group.entry(f[2].clone()).or_default();
                g.pet |= sflags & PET_OR_GUARDIAN != 0;
                g.dmg += d.amount;
                g.hits += 1;
                if d.crit {
                    g.crits += 1;
                }
                g.spells.entry(id).or_insert_with(|| (name.clone(), 0.0)).1 += d.amount;
            }
            return;
        }

        if (is_damage || is_missed) && (is_me || is_pet) {
            if dflags & MINE != 0 || dst == me {
                return; // eigener Begleiter/selbst getroffen
            }
            let n = self.adv_len(fam, f, start, src);
            let s = start + n;
            // Einheiteninfo: bei Zauberschaden beschreibt sie das Ziel -> nur nehmen, wenn sie mich beschreibt
            let unit = if n > 0 && is_me && f[start] == me { Some((num(f.get(start + 4)), f[start + n - 1].parse::<u32>().ok())) } else { None };
            let periodic = ev.starts_with("SPELL_PERIODIC");
            let shield = ev.starts_with("DAMAGE_SHIELD");
            let key = if is_pet { id | PET_FLAG } else { id };
            let nm = if is_pet { format!("{}: {}", f[2], name) } else { name };
            let dname = f[6].clone();
            let base = if is_damage { self.base_layout(&f[s.min(f.len())..], school) } else { false };
            if let Some((ap, _)) = unit {
                if ap > 0.0 {
                    self.last_ap = Some(ap);
                }
                if n >= 9 {
                    self.last_ptype = f[start + n - 9].split('|').next().map(|x| x.to_string());
                }
            }
            let ap_now = self.last_ap;
            let pt_now = self.last_ptype.clone().unwrap_or_else(|| "?".into());
            let cpk = if is_me {
                self.pending_cp.get(&id).filter(|(t0, _)| l.t - t0 <= if periodic { 40.0 } else { 1.5 }).map(|x| x.1)
            } else {
                None
            };
            let my_max = self.last_my_maxhp;
            let fi = self.fight(l.t);
            fi.end = fi.end.max(l.t);
            if fi.my_maxhp <= 0.0 {
                fi.my_maxhp = my_max;
            }
            if n > 0 && f[start] == dst {
                fi.foe_hp(dst, &dname, l.t, num(f.get(start + 2)), num(f.get(start + 3)));
            }
            if let Some((ap, lvl)) = unit {
                if ap > 0.0 {
                    fi.ap = Some(ap);
                }
                if let Some(v) = lvl {
                    if v > 0 {
                        fi.ilvl = Some(v);
                    }
                }
            }
            let ab = fi.abilities.entry(key).or_insert_with(|| Ab::new(key, &nm, school));
            ab.shield |= shield;
            if is_damage {
                let d = match parse_dmg(&f[s.min(f.len())..], base) {
                    Some(d) => d,
                    None => return,
                };
                let amount = d.amount;
                ab.absorbed += d.absorbed;
                ab.blocked += d.blocked;
                ab.resisted += d.resisted;
                if ab.school == 0 {
                    ab.school = d.school;
                }
                ab.overkill += d.overkill;
                ab.total += amount;
                if d.crit {
                    ab.crits += 1;
                    ab.crit_total += amount;
                    ab.cmin = ab.cmin.min(amount);
                    ab.cmax = ab.cmax.max(amount);
                } else {
                    ab.hits += 1;
                    ab.normal_total += amount;
                    ab.nmin = ab.nmin.min(amount);
                    ab.nmax = ab.nmax.max(amount);
                }
                if let Some(b) = d.base {
                    ab.base_total += b;
                    ab.base_amount += amount;
                }
                if !d.crit && !d.glancing && !d.crushing && !periodic {
                    if let Some(ap) = ap_now {
                        ab.reg.entry(pt_now.clone()).or_default().add(ap, d.base.unwrap_or(amount));
                    }
                }
                if let Some(cp) = cpk {
                    let c = ab.cp.entry(cp).or_default();
                    c.dmg += amount;
                    c.hits += 1;
                }
                if d.glancing {
                    ab.glancing += 1;
                }
                if d.crushing {
                    ab.crushing += 1;
                }
                if d.offhand {
                    ab.offhand += 1;
                }
                if periodic {
                    ab.ticks += 1;
                }
                fi.total += amount;
                let abname = ab.name.clone();
                let i = fi.slot(l.t);
                add_at(&mut fi.series, i, amount);
                if !periodic && amount > 0.0 {
                    fi.add_top(Mark { t: l.t, kind: if d.crit { "krit" } else { "treffer" }, id: key & !PET_FLAG, name: abname, src: String::new(), amount });
                }
                *fi.targets.entry(dname).or_insert(0.0) += amount;
            } else {
                let mt = f.get(s).cloned().unwrap_or_else(|| "?".into());
                *ab.misses.entry(mt).or_insert(0) += 1;
            }
            return;
        }

        // Schaden, den ich nehme (für den Verlauf)
        if is_damage && dst == me && !is_me && self.open_recent(l.t) {
            let n = self.adv_len(fam, f, start, src);
            let s = (start + n).min(f.len());
            let base = self.base_layout(&f[s..], school);
            if let Some(d) = parse_dmg(&f[s..], base) {
                let fi = self.cur.as_mut().unwrap();
                let i = fi.slot(l.t);
                add_at(&mut fi.taken_series, i, d.amount);
            }
            return;
        }

        if !is_me {
            return;
        }
        match ev {
            "SPELL_CAST_SUCCESS" => {
                self.ever_cast.insert(id);
                let n = self.adv_len(fam, f, start, src);
                // Kosten/Combo-Punkte: Machttyp und Kosten stehen 9 bzw. 6 Felder vor dem Blockende
                let (cost, cp, ty) = if n >= 9 && f[start] == me { power(&f[start + n - 9], &f[start + n - 6]) } else { (None, 0, None) };
                if n >= 9 && f[start] == me {
                    self.last_ptype = f[start + n - 9].split('|').next().map(|x| x.to_string());
                }
                if cp > 0 {
                    self.pending_cp.insert(id, (l.t, cp));
                }
                if self.open_recent(l.t) {
                    let fi = self.cur.as_mut().unwrap();
                    if n > 0 {
                        let ap = num(f.get(start + 4));
                        if ap > 0.0 {
                            fi.ap = Some(ap);
                        }
                    }
                    let ab = fi.abilities.entry(id).or_insert_with(|| Ab::new(id, &name, school));
                    add_cast(ab, cost, cp, ty);
                } else {
                    self.close_if_idle(l.t);
                    self.pre_casts.push_back((l.t, id, name, school, cost, cp, ty));
                    while self.pre_casts.len() > 20 {
                        self.pre_casts.pop_front();
                    }
                }
            }
            "SPELL_AURA_APPLIED" | "SPELL_AURA_REFRESH" | "SPELL_AURA_APPLIED_DOSE" if dst == me => {
                if self.open_recent(l.t) {
                    let fi = self.cur.as_mut().unwrap();
                    fi.auras.entry(id).or_insert_with(|| Counted { name, n: 0 }).n += 1;
                } else {
                    self.close_if_idle(l.t);
                    self.pre_auras.push_back((l.t, id, name));
                    while self.pre_auras.len() > 20 {
                        self.pre_auras.pop_front();
                    }
                }
            }
            "SPELL_ENERGIZE" | "SPELL_PERIODIC_ENERGIZE" if dst == me => {
                if self.open_recent(l.t) {
                    let fi = self.cur.as_mut().unwrap();
                    fi.energize.entry(id).or_insert_with(|| Counted { name, n: 0 }).n += 1;
                }
            }
            "SPELL_AURA_APPLIED" | "SPELL_AURA_REFRESH" if dst != me && dflags & MINE == 0 => {
                if self.open_recent(l.t) {
                    let fi = self.cur.as_mut().unwrap();
                    if ev == "SPELL_AURA_REFRESH" {
                        fi.refresh.entry(id).or_insert_with(|| Counted { name: name.clone(), n: 0 }).n += 1;
                    }
                    fi.debuffs.entry(id).or_insert_with(|| Counted { name, n: 0 }).n += 1;
                }
            }
            // eigene Heilung (nur während eines Kampfes): Betrag, Grundbetrag, Überheilung, Absorb, Krit
            "SPELL_HEAL" | "SPELL_PERIODIC_HEAL" => {
                if self.open_recent(l.t) {
                    let n = self.adv_len(fam, f, start, src);
                    let s = start + n;
                    let amount = num(f.get(s));
                    let over = num(f.get(s + 2));
                    let crit = f.get(s + 4).map(|x| x == "1").unwrap_or(false);
                    let periodic = ev == "SPELL_PERIODIC_HEAL";
                    let boss = self.encounter.is_some();
                    let fi = self.cur.as_mut().unwrap();
                    if boss {
                        fi.end = fi.end.max(l.t); // laufende Begegnung: Dauer wächst auch beim Heilen
                    }
                    let i = fi.slot(l.t);
                    add_at(&mut fi.heal_series, i, (amount - over).max(0.0));
                    add_at(&mut fi.over_series, i, over.max(0.0));
                    let h = fi.heals.entry(id).or_insert_with(|| HealAb { name: name.clone(), ..Default::default() });
                    let eff = (amount - over).max(0.0);
                    h.eff += eff;
                    h.over += over;
                    h.hits += 1;
                    if crit {
                        h.crits += 1;
                    }
                    if periodic {
                        h.ticks += 1;
                    } else {
                        h.direct_eff += eff;
                    }
                }
            }
            "SPELL_EXTRA_ATTACKS" => {
                let fi = self.fight(l.t);
                fi.add_mark(Mark { t: l.t, kind: "proc", id, name: name.clone(), ..Default::default() });
                fi.extra.entry(id).or_insert_with(|| Counted { name, n: 0 }).n += 1;
            }
            _ => {}
        }
    }
}

fn add_cast(ab: &mut Ab, cost: Option<f64>, cp: u32, ty: Option<String>) {
    ab.casts += 1;
    if ab.ptype.is_none() {
        ab.ptype = ty;
    }
    if let Some(c) = cost {
        ab.energy_sum += c;
        ab.energy_n += 1;
        if c == 0.0 {
            ab.free += 1;
        }
    }
    if cp > 0 {
        ab.cp.entry(cp).or_default().casts += 1;
    }
}

/// Mehrere Charaktere in einem Kampflog: jede Zeile geht an den Charakter, der gerade spielt.
/// Gewechselt wird, sobald eine "meine Spieler"-Quelle mit anderer GUID auftaucht (Umloggen auf einen Twink).
#[derive(Default)]
pub struct Multi {
    pub chars: Vec<Analyzer>,
    pub cur: Option<usize>,
    header: Option<Line>,
    zone: Option<Line>,
    /// Instanz-ID -> erster Zonenname, auch bevor ein Charakter erkannt ist
    inst_names: HashMap<String, String>,
    pub group_enabled: bool,
    /// Begegnungen und Open-World-Rangliste nicht mitrechnen (Standard des schlanken Tools)
    pub schlank: bool,
    pub lines: u64,
    pub bad_lines: u64,
    /// Begegnungen der ganzen Gruppe (Instanzen, Bosse, Trash)
    pub raid: crate::raid::RaidLog,
    /// Open-World: was fremde Spieler Nettes tun
    pub nett: crate::nett::Nett,
}

impl Multi {
    pub fn new(group: bool) -> Multi {
        Multi { group_enabled: group, ..Default::default() }
    }

    pub fn feed(&mut self, l: &Line) {
        self.lines += 1;
        if !self.schlank {
            self.raid.feed(l);
            self.nett.feed(l);
        }
        let ev = l.f.first().map(|x| x.as_str()).unwrap_or("");
        if let ("ZONE_CHANGE", Some(id), Some(z)) = (ev, l.f.get(1), l.f.get(2)) {
            if !z.is_empty() && z != "UNKNOWN AREA" {
                self.inst_names.entry(id.clone()).or_insert_with(|| z.clone());
            }
        }
        if ev == "COMBAT_LOG_VERSION" {
            self.header = Some(l.clone());
            for a in &mut self.chars {
                a.feed(l);
            }
            return;
        }
        if ev == "ZONE_CHANGE" {
            self.zone = Some(l.clone());
        }
        if l.f.len() >= 9 {
            let sflags = hex(&l.f[3]);
            // namenlose Effekte tragen manchmal meine Kennung (GUID 0000…): kein eigener Charakter
            if l.f[1].starts_with("Player-") && sflags & MINE != 0 && sflags & TYPE_PLAYER != 0 && sflags & PET_OR_GUARDIAN == 0 {
                let guid = l.f[1].as_str();
                let idx = match self.chars.iter().position(|a| a.me.as_deref() == Some(guid)) {
                    Some(i) => i,
                    None => {
                        let mut a = Analyzer::default();
                        a.group_enabled = self.group_enabled;
                        a.inst_names = self.inst_names.clone();
                        if let Some(h) = &self.header {
                            a.feed(h);
                        }
                        if let Some(z) = &self.zone {
                            a.feed(z);
                        }
                        self.chars.push(a);
                        self.chars.len() - 1
                    }
                };
                if self.cur != Some(idx) {
                    if let Some(old) = self.cur {
                        self.chars[old].flush();
                    }
                    self.cur = Some(idx);
                    self.chars[idx].inst_names = self.inst_names.clone();
                    // Zonenwechsel, die ein anderer Charakter gesehen hat, nachreichen
                    if let Some(z) = self.zone.clone() {
                        let zn = z.f.get(2).cloned().filter(|x| !x.is_empty() && x != "UNKNOWN AREA");
                        if self.chars[idx].zone != zn {
                            self.chars[idx].feed(&z);
                        }
                    }
                }
            }
        }
        if let Some(i) = self.cur {
            self.chars[i].feed(l);
        }
    }

    pub fn flush(&mut self) {
        for a in &mut self.chars {
            a.flush();
        }
        self.raid.flush();
    }

    /// Der zuletzt gespielte Charakter
    pub fn active(&self) -> Option<&Analyzer> {
        self.cur.map(|i| &self.chars[i])
    }

    pub fn fights(&self) -> usize {
        self.chars.iter().map(|a| a.fights.len() + a.cur.is_some() as usize).sum()
    }
}
