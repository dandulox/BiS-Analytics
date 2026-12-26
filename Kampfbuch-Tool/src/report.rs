//! Aus Kämpfen die Auswertung bauen: gesamt, je Kampf, je Stufe, je Stat-Stand, Procs.
use crate::analyze::{Ab, Analyzer, BuffUp, Counted, Fight, Grp, PET_FLAG, SWING_ID};
use std::collections::HashMap;
use crate::berater;
use crate::parse::{fmt_time, parse_compact};
use crate::value::V;
use std::collections::{BTreeMap, HashSet};

/// Stat-Stände aus den SavedVariables des Addons
#[derive(Default, Clone)]
pub struct Stands {
    pub char_key: String,
    pub info: BTreeMap<String, V>,
    /// (naive Ortszeit, Stand-ID, Charakterstufe), zeitlich sortiert
    pub timeline: Vec<(f64, String, Option<u32>)>,
    /// Buff-Momentaufnahmen des Addons: (naive Ortszeit, [(Zauber-ID, Name)])
    pub buffs: Vec<(f64, Vec<(u64, String)>)>,
    /// Gesamtdauer je Buff laut Addon (0 = dauerhaft)
    pub buff_dur: HashMap<u64, f64>,
    /// Item-Suche des Addons (QuestieDB) und Berufsfenster-Funde
    pub item_suche: Option<V>,
    pub item_berufe: Option<V>,
    /// Skillung laut Addon: (Schlüssel, Rolle)
    pub spez: Option<(String, String)>,
    /// BiS-Listen des Addons (alle Klassen), unverändert fürs Fenster
    pub bis_listen: Option<V>,
    /// Werte der angelegten Teile je Platz (für den Vergleich im Tooltip)
    pub angelegt: Option<V>,
    /// Setboni mit Stückzahl, Text und festen Werten
    pub set_boni: Option<V>,
    /// dauerhafte Verzauberungen je Platz (Verzauberungs-ID, 0 = keine)
    pub verzauberungen: Option<V>,
    /// Buff-Beschreibungen aus dem Spiel (Tooltip), je Spell-ID
    pub buff_text: HashMap<u64, String>,
    /// alle gesehenen Text-Varianten je Spell-ID (z. B. Lagervorteile mit verschiedenen Lagerobjekten)
    pub buff_text_hist: HashMap<u64, Vec<String>>,
    /// AH-Preise (Kupfer je Stück) aus „Was letzte Preis?“, nur gelesen
    pub preise: std::collections::HashMap<u64, f64>,
}

impl Stands {
    pub fn at(&self, t: f64) -> Option<&String> {
        let mut best = None;
        for (lt, id, _) in &self.timeline {
            if *lt <= t + 1.0 {
                best = Some(id);
            } else {
                break;
            }
        }
        best
    }
    /// Charakterstufe zum Zeitpunkt t (aus der Zeitleiste des Addons)
    pub fn level_at(&self, t: f64) -> Option<u32> {
        let mut best = None;
        for (lt, id, lvl) in &self.timeline {
            if *lt <= t + 1.0 {
                best = lvl.or_else(|| self.info.get(id).and_then(|i| i.get("stats")).and_then(|s| s.get("level")).and_then(|x| x.as_f64()).map(|x| x as u32));
            } else {
                break;
            }
        }
        best
    }
}

/// Stat-Stände für den Charakter `name` aus BiSAnalyticsDB (früher WieDollHautDB) lesen
/// `class` (z. B. "DRUID"): bei gemeinsam genutzten Einträgen ohne GUID nur die Stände dieser Klasse nehmen
pub fn stands_from_sv(db: &V, name: Option<&str>, guid: Option<&str>, class: Option<&str>) -> Option<Stands> {
    let chars = db.get("chars")?;
    let list = match chars {
        V::Obj(l) => l,
        _ => return None,
    };
    let short = name.map(|n| n.split('-').next().unwrap_or(n).to_string());
    let guid_of = |c: &V| c.get("guid").and_then(|x| x.as_str()).map(|x| x.to_string());
    // 1. eindeutig über die GUID; 2. über den Namen, aber nur Einträge ohne fremde GUID
    let (key, c) = list
        .iter()
        .find(|(_, c)| guid.is_some() && guid_of(c).as_deref() == guid)
        .or_else(|| {
            list.iter().find(|(k, c)| {
                short.as_ref().map(|s| k.split('-').next() == Some(s.as_str())).unwrap_or(false)
                    && (guid.is_none() || guid_of(c).is_none())
            })
        })
        .or_else(|| if list.len() == 1 && guid.is_none() { list.first() } else { None })?;
    let shared = guid_of(c).is_none();
    let mut st = Stands { char_key: key.clone(), ..Default::default() };
    st.item_suche = c.get("itemSuche").cloned();
    st.item_berufe = c.get("itemBerufe").cloned();
    st.bis_listen = c.get("bisListen").cloned();
    st.angelegt = c.get("angelegt").cloned();
    st.set_boni = c.get("setBoni").cloned();
    st.spez = c.get("spez").and_then(|x| Some((x.get("key")?.as_str()?.to_string(), x.get("rolle")?.as_str()?.to_string())));
    st.verzauberungen = c.get("verzauberungen").cloned();
    if let Some(V::Obj(bh)) = c.get("buffTextHist") {
        for (k, v) in bh {
            if let (Ok(id), V::Obj(list)) = (k.parse::<u64>(), v) {
                st.buff_text_hist.insert(id, list.iter().map(|(t, _)| t.clone()).collect());
            }
        }
    }
    if let Some(V::Obj(bt)) = c.get("buffText") {
        for (k, v) in bt {
            if let (Ok(id), Some(t)) = (k.parse::<u64>(), v.as_str()) {
                st.buff_text.insert(id, t.to_string());
            }
        }
    }
    if let Some(V::Obj(s)) = c.get("stands") {
        for (id, v) in s {
            st.info.insert(id.clone(), v.clone());
        }
    }
    if let Some(V::Arr(tl)) = c.get("timeline") {
        for e in tl {
            let lt = e.get("lt").and_then(|x| x.as_str()).and_then(parse_compact);
            let id = e.get("id").and_then(|x| x.as_str());
            let lvl = e.get("level").and_then(|x| x.as_f64()).map(|x| x as u32);
            if let (Some(lt), Some(id)) = (lt, id) {
                st.timeline.push((lt, id.to_string(), lvl));
            }
        }
    }
    st.timeline.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    // alter, von gleichnamigen Charakteren geteilter Eintrag: fremde Klassen herausfiltern
    if let (true, Some(cl)) = (shared, class) {
        st.info.retain(|_, v| v.get("class").and_then(|x| x.as_str()).map(|x| x == cl).unwrap_or(true));
        let keep: std::collections::HashSet<String> = st.info.keys().cloned().collect();
        st.timeline.retain(|(_, id, _)| keep.contains(id));
        if st.info.is_empty() {
            return None;
        }
    }
    if let Some(V::Arr(bl)) = c.get("buffTimeline") {
        for e in bl {
            let lt = match e.get("lt").and_then(|x| x.as_str()).and_then(parse_compact) {
                Some(x) => x,
                None => continue,
            };
            let mut ids = Vec::new();
            if let Some(V::Arr(list)) = e.get("buffs") {
                for b in list {
                    if let Some(id) = b.get("id").and_then(|x| x.as_f64()) {
                        ids.push((id as u64, b.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string()));
                        if let Some(d) = b.get("dauer").and_then(|x| x.as_f64()) {
                            st.buff_dur.insert(id as u64, d);
                        }
                    }
                }
            }
            st.buffs.push((lt, ids));
        }
        st.buffs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    }
    Some(st)
}

#[derive(Default, Clone)]
pub struct Agg {
    pub fights: u64,
    pub dur: f64,
    pub total: f64,
    pub abilities: BTreeMap<u64, Ab>,
    pub heals: BTreeMap<u64, crate::analyze::HealAb>,
    pub auras: BTreeMap<u64, Counted>,
    pub extra: BTreeMap<u64, Counted>,
    pub energize: BTreeMap<u64, Counted>,
    pub debuffs: BTreeMap<u64, Counted>,
    pub refresh: BTreeMap<u64, Counted>,
    pub group: BTreeMap<String, Grp>,
    pub first: f64,
    pub last: f64,
}

impl Agg {
    pub fn add(&mut self, f: &Fight) {
        if self.fights == 0 || f.start < self.first {
            self.first = f.start;
        }
        self.last = self.last.max(f.end);
        self.fights += 1;
        self.dur += f.duration();
        self.total += f.total;
        for (k, a) in &f.abilities {
            self.abilities.entry(*k).or_insert_with(|| Ab::new(*k, &a.name, a.school)).merge(a);
        }
        for (k, a) in &f.auras {
            self.auras.entry(*k).or_insert_with(|| Counted { name: a.name.clone(), n: 0 }).n += a.n;
        }
        for (k, h) in &f.heals {
            self.heals.entry(*k).or_default().merge(h);
        }
        for (k, a) in &f.extra {
            self.extra.entry(*k).or_insert_with(|| Counted { name: a.name.clone(), n: 0 }).n += a.n;
        }
        for (k, a) in &f.refresh {
            self.refresh.entry(*k).or_insert_with(|| Counted { name: a.name.clone(), n: 0 }).n += a.n;
        }
        for (k, g) in &f.group {
            self.group.entry(k.clone()).or_default().merge(g);
        }
        for (k, a) in &f.debuffs {
            self.debuffs.entry(*k).or_insert_with(|| Counted { name: a.name.clone(), n: 0 }).n += a.n;
        }
        for (k, a) in &f.energize {
            self.energize.entry(*k).or_insert_with(|| Counted { name: a.name.clone(), n: 0 }).n += a.n;
        }
    }
}

pub struct Ctx<'a> {
    pub ever_cast: &'a HashSet<u64>,
    pub proc_ids: &'a HashSet<u64>,
}

/// Art einer Fähigkeit
pub fn art(a: &Ab, cx: &Ctx) -> &'static str {
    if a.id & PET_FLAG != 0 {
        return "begleiter";
    }
    if a.id == SWING_ID {
        return "nahkampf";
    }
    if cx.proc_ids.contains(&a.id) {
        return "proc";
    }
    if a.shield {
        return "schild";
    }
    if a.casts > 0 || cx.ever_cast.contains(&a.id) {
        return if a.ticks > 0 && a.ticks == a.landed() { "dot" } else { "faehigkeit" };
    }
    // nie selbst gewirkt: Waffen-/Verzauberungs-/Schmuck-Proc (z. B. Feuerwaffe, auch als DoT).
    // Körperlicher Direktschaden ohne Zauber bleibt "passiv" (könnte ein Angriff ohne Wirk-Ereignis sein).
    if a.school != 1 || (a.ticks > 0 && a.ticks == a.landed()) {
        return "proc";
    }
    "passiv"
}

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}
fn r1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}
fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}
fn opt_min(x: f64) -> V {
    if x == f64::MAX {
        V::Null
    } else {
        x.into()
    }
}

/// Nahkampftreffer (Grundlage für Proc-Raten): automatische Schläge + gelandete körperliche Fähigkeiten
pub fn melee_hits(g: &Agg, cx: &Ctx) -> u64 {
    g.abilities
        .values()
        .filter(|a| a.id == SWING_ID || (art(a, cx) == "faehigkeit" && a.school == 1))
        .map(|a| a.landed() - a.ticks)
        .sum()
}

fn ability_v(a: &Ab, total: f64, dur: f64, cx: &Ctx) -> V {
    let landed = a.landed();
    let missed = a.missed();
    let mut o = V::obj();
    o.set("id", (a.id & !PET_FLAG).into())
        .set("name", a.name.as_str().into())
        .set("art", art(a, cx).into())
        .set("schule", (a.school as u64).into())
        .set("schaden", r1(a.total).into())
        .set("anteil", r3(if total > 0.0 { a.total / total } else { 0.0 }).into())
        .set("dps", r1(if dur > 0.0 { a.total / dur } else { 0.0 }).into())
        .set("anzahl", landed.into())
        .set("treffer", a.hits.into())
        .set("krits", a.crits.into())
        .set("kritQuote", r3(if landed > 0 { a.crits as f64 / landed as f64 } else { 0.0 }).into())
        .set("verfehlt", missed.into())
        .set("trefferQuote", r3(if landed + missed > 0 { landed as f64 / (landed + missed) as f64 } else { 0.0 }).into())
        .set("durchschnitt", r1(if landed > 0 { a.total / landed as f64 } else { 0.0 }).into())
        .set("min", opt_min(a.nmin.min(a.cmin)))
        .set("max", if landed > 0 { a.nmax.max(a.cmax).into() } else { V::Null })
        .set("normalDurchschnitt", r1(if a.hits > 0 { a.normal_total / a.hits as f64 } else { 0.0 }).into())
        .set("normalMin", opt_min(a.nmin))
        .set("normalMax", if a.hits > 0 { a.nmax.into() } else { V::Null })
        .set("kritDurchschnitt", r1(if a.crits > 0 { a.crit_total / a.crits as f64 } else { 0.0 }).into())
        .set("kritMin", opt_min(a.cmin))
        .set("kritMax", if a.crits > 0 { a.cmax.into() } else { V::Null })
        .set("zauber", a.casts.into())
        .set("proZauber", r1(if a.casts > 0 { a.total / a.casts as f64 } else { 0.0 }).into())
        .set("ticks", a.ticks.into())
        .set("streifschlaege", a.glancing.into())
        .set("schmetternd", a.crushing.into())
        .set("nebenhand", a.offhand.into())
        .set("widerstanden", r1(a.resisted).into())
        .set("geblockt", r1(a.blocked).into())
        .set("absorbiert", r1(a.absorbed).into())
        .set("overkill", r1(a.overkill).into());
    let mut m = V::obj();
    for (k, v) in &a.misses {
        m.set(k, (*v).into());
    }
    o.set("verfehltArten", m);
    o
}

pub fn agg_v(g: &Agg, cx: &Ctx, max_abilities: usize) -> V {
    let mut o = V::obj();
    let dps = if g.dur > 0.0 { g.total / g.dur } else { 0.0 };
    let melee = melee_hits(g, cx);
    o.set("kaempfe", g.fights.into())
        .set("dauer", r1(g.dur).into())
        .set("schaden", r1(g.total).into())
        .set("dps", r1(dps).into())
        .set("nahkampfTreffer", melee.into())
        .set("von", if g.fights > 0 { fmt_time(g.first).into() } else { V::Null })
        .set("bis", if g.fights > 0 { fmt_time(g.last).into() } else { V::Null });
    // nur Fähigkeiten mit Schadensereignissen (reine Buffs/Heilungen raus)
    let mut abs: Vec<&Ab> = g.abilities.values().filter(|a| a.landed() + a.missed() > 0).collect();
    abs.sort_by(|a, b| b.total.partial_cmp(&a.total).unwrap());
    o.set("faehigkeiten", V::Arr(abs.iter().take(max_abilities).map(|a| ability_v(a, g.total, g.dur, cx)).collect()));

    // Procs
    let mins = g.dur / 60.0;
    let mut procs = Vec::new();
    let mut proc_v = |id: u64, name: &str, kind: &str, n: u64, dmg: Option<f64>, hits: Option<u64>| {
        let mut p = V::obj();
        p.set("id", (id & !PET_FLAG).into())
            .set("name", name.into())
            .set("art", kind.into())
            .set("anzahl", n.into())
            .set("proTreffer", r3(if melee > 0 { n as f64 / melee as f64 } else { 0.0 }).into())
            .set("proMinute", r1(if mins > 0.0 { n as f64 / mins } else { 0.0 }).into());
        if let Some(d) = dmg {
            // durchschnitt = Schaden pro Auslösung (bei DoT-Procs alle Ticks einer Auftragung zusammen)
            p.set("schaden", r1(d).into()).set("durchschnitt", r1(if n > 0 { d / n as f64 } else { 0.0 }).into());
        }
        if let Some(h) = hits {
            p.set("treffer", h.into());
        }
        procs.push((n, p));
    };
    for a in g.abilities.values() {
        if art(a, cx) == "proc" {
            // DoT-Procs (z. B. Waffe "Größerer Stein ins Gesicht"): Auslösungen = Auftragungen der Aura, nicht Ticks
            let apps = g.debuffs.get(&a.id).map(|c| c.n).unwrap_or(0);
            let n = if a.ticks > 0 && apps > 0 { apps + (a.landed() - a.ticks) } else { a.landed() + a.missed() };
            proc_v(a.id, &a.name, "schaden", n, Some(a.total), Some(a.landed()));
        }
    }
    for (id, a) in &g.auras {
        if !cx.ever_cast.contains(id) || cx.proc_ids.contains(id) {
            proc_v(*id, &a.name, "aura", a.n, None, None);
        }
    }
    for (id, a) in &g.extra {
        proc_v(*id, &a.name, "extraAngriff", a.n, None, None);
    }
    for (id, a) in &g.energize {
        if !cx.ever_cast.contains(id) {
            proc_v(*id, &a.name, "energie", a.n, None, None);
        }
    }
    procs.sort_by(|a, b| b.0.cmp(&a.0));
    o.set("procs", V::Arr(procs.into_iter().map(|x| x.1).collect()));
    if !g.group.is_empty() {
        o.set("gruppe", group_v(g));
    }
    o
}

/// Gruppe: ich + Mitglieder während meiner Kämpfe, nach Schaden sortiert
fn group_v(g: &Agg) -> V {
    let dur = g.dur.max(1.0);
    let mine: f64 = g.abilities.values().map(|a| a.total).sum();
    let all = mine + g.group.values().map(|x| x.dmg).sum::<f64>();
    let my_crits: u64 = g.abilities.values().map(|a| a.crits).sum();
    let my_hits: u64 = g.abilities.values().map(|a| a.landed()).sum();
    let mut rows: Vec<(f64, V)> = Vec::new();
    let mut me = V::obj();
    let mut top: Vec<&Ab> = g.abilities.values().collect();
    top.sort_by(|a, b| b.total.partial_cmp(&a.total).unwrap());
    me.set("name", "Du".into())
        .set("ich", true.into())
        .set("schaden", r1(mine).into())
        .set("dps", r1(mine / dur).into())
        .set("anteil", r3(if all > 0.0 { mine / all } else { 0.0 }).into())
        .set("kritQuote", r3(if my_hits > 0 { my_crits as f64 / my_hits as f64 } else { 0.0 }).into())
        .set("top", V::Arr(top.iter().take(3).map(|a| top_v(a.id & !PET_FLAG, &a.name, a.total)).collect()));
    rows.push((mine, me));
    for (name, x) in &g.group {
        let mut sp: Vec<(&u64, &(String, f64))> = x.spells.iter().collect();
        sp.sort_by(|a, b| (b.1).1.partial_cmp(&(a.1).1).unwrap());
        let mut e = V::obj();
        e.set("name", name.as_str().into())
            .set("begleiter", x.pet.into())
            .set("schaden", r1(x.dmg).into())
            .set("dps", r1(x.dmg / dur).into())
            .set("anteil", r3(if all > 0.0 { x.dmg / all } else { 0.0 }).into())
            .set("kritQuote", r3(if x.hits > 0 { x.crits as f64 / x.hits as f64 } else { 0.0 }).into())
            .set("top", V::Arr(sp.iter().take(3).map(|(id, (n, d))| top_v(**id, n, *d)).collect()));
        rows.push((x.dmg, e));
    }
    rows.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    V::Arr(rows.into_iter().map(|x| x.1).collect())
}

fn top_v(id: u64, name: &str, dmg: f64) -> V {
    let mut t = V::obj();
    t.set("id", id.into()).set("name", name.into()).set("schaden", r1(dmg).into());
    t
}

/// Fähigkeiten zweier Zeiträume vergleichen (Ø pro Treffer, Krit, DPS)
fn compare_v(a: &Agg, b: &Agg) -> V {
    let mut ids: Vec<&Ab> = b.abilities.values().filter(|x| x.landed() > 0 && x.id & PET_FLAG == 0).collect();
    ids.sort_by(|x, y| y.total.partial_cmp(&x.total).unwrap());
    let avg = |x: &Ab| if x.landed() > 0 { Some(x.total / x.landed() as f64) } else { None };
    let cr = |x: &Ab| if x.landed() > 0 { Some(x.crits as f64 / x.landed() as f64) } else { None };
    V::Arr(
        ids.iter()
            .take(8)
            .map(|nb| {
                let na = a.abilities.get(&nb.id);
                let (va, vb) = (na.and_then(avg), avg(nb));
                let mut e = V::obj();
                e.set("id", nb.id.into())
                    .set("name", nb.name.as_str().into())
                    .set("vorher", va.map(r1).into())
                    .set("nachher", vb.map(r1).into())
                    .set("deltaProzent", match (va, vb) {
                        (Some(x), Some(y)) if x > 0.0 => r3(y / x - 1.0).into(),
                        _ => V::Null,
                    })
                    .set("kritVorher", na.and_then(cr).map(r3).into())
                    .set("kritNachher", cr(nb).map(r3).into())
                    .set("dpsVorher", na.map(|x| r1(x.total / a.dur.max(1.0))).into())
                    .set("dpsNachher", r1(nb.total / b.dur.max(1.0)).into());
                e
            })
            .collect(),
    )
}

/// Zahlenwerte zweier Stand-Infos vergleichen
fn stat_diff_v(a: Option<&V>, b: Option<&V>) -> V {
    const KEYS: [(&str, &str); 13] = [
        ("level", "Level"),
        ("strength", "Stärke"),
        ("agility", "Beweglichkeit"),
        ("stamina", "Ausdauer"),
        ("intellect", "Intelligenz"),
        ("spirit", "Willenskraft"),
        ("attackPower", "Angriffskraft"),
        ("crit", "Krit %"),
        ("hit", "Trefferwert"),
        ("armor", "Rüstung"),
        ("weaponMin", "Waffe min"),
        ("weaponMax", "Waffe max"),
        ("weaponDps", "Waffen-DPS"),
    ];
    let sa = a.and_then(|x| x.get("stats"));
    let sb = b.and_then(|x| x.get("stats"));
    let mut out = Vec::new();
    for (k, label) in KEYS {
        let va = sa.and_then(|s| s.get(k)).and_then(|x| x.as_f64());
        let vb = sb.and_then(|s| s.get(k)).and_then(|x| x.as_f64());
        if va.is_none() && vb.is_none() {
            continue;
        }
        let mut e = V::obj();
        e.set("stat", label.into()).set("vorher", va.into()).set("nachher", vb.into());
        if let (Some(x), Some(y)) = (va, vb) {
            e.set("delta", r2(y - x).into());
        }
        out.push(e);
    }
    V::Arr(out)
}

fn gear_sig(info: Option<&V>) -> Vec<(String, i64, String)> {
    let mut v = Vec::new();
    if let Some(V::Obj(list)) = info.and_then(|i| i.get("gear")) {
        for (slot, e) in list {
            let id = e.get("id").and_then(|x| x.as_f64()).unwrap_or(0.0) as i64;
            let name = e.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let label = e.get("slot").and_then(|x| x.as_str()).unwrap_or(slot).to_string();
            v.push((label, id, name));
        }
    }
    v.sort();
    v
}

fn fight_v(f: &Fight, stand: Option<&String>, level: Option<u32>, cx: &Ctx, full: bool) -> V {
    let mut o = V::obj();
    let mut tg: Vec<(&String, &f64)> = f.targets.iter().collect();
    tg.sort_by(|a, b| b.1.partial_cmp(a.1).unwrap());
    o.set("id", f.id.into())
        .set("start", fmt_time(f.start).into())
        .set("ende", fmt_time(f.end).into())
        .set("dauer", r1(f.duration()).into())
        .set("level", level.map(|x| x as u64).into())
        .set("gegenstandsstufe", f.ilvl.map(|x| x as u64).into())
        .set("angriffskraft", f.ap.into())
        .set("stand", stand.cloned().into())
        .set("schaden", r1(f.total).into())
        .set("dps", r1(f.total / f.duration()).into())
        .set("ziele", V::Arr(tg.iter().take(3).map(|x| V::Str(x.0.clone())).collect()))
        .set("elite", f.is_elite().into())
        .set("boss", f.encounter.clone().into())
        .set("raid", f.raid.into())
        .set("instanz", f.instanz.clone().into())
        .set("sieg", f.sieg.map(V::Bool).unwrap_or(V::Null))
        .set("versuch", if f.versuch > 0 { (f.versuch as u64).into() } else { V::Null })
        .set("zone", f.zone.clone().into());
    if let Some(fo) = f.main_foe() {
        let mut g = V::obj();
        g.set("name", fo.name.as_str().into()).set("maxHp", r1(fo.maxhp).into());
        if f.my_maxhp > 0.0 {
            g.set("hpVerhaeltnis", r2(fo.maxhp / f.my_maxhp).into());
        }
        o.set("gegner", g);
    }
    let heal: f64 = f.heals.values().map(|h| h.eff).sum();
    if heal > 0.0 {
        let mut hl: Vec<(&u64, &crate::analyze::HealAb)> = f.heals.iter().filter(|x| x.1.eff > 0.0).collect();
        hl.sort_by(|a, b| b.1.eff.partial_cmp(&a.1.eff).unwrap());
        o.set("heilung", r1(heal).into()).set("hps", r1(heal / f.duration().max(1.0)).into()).set(
            "heilungen",
            V::Arr(
                hl.iter()
                    .take(8)
                    .map(|(id, h)| {
                        let mut x = V::obj();
                        x.set("id", (**id).into())
                            .set("name", h.name.as_str().into())
                            .set("heilung", r1(h.eff).into())
                            .set("ueberheilung", r2(if h.eff + h.over > 0.0 { h.over / (h.eff + h.over) } else { 0.0 }).into());
                        x
                    })
                    .collect(),
            ),
        );
    }
    if full {
        let mut g = Agg::default();
        g.add(f);
        o.set("auswertung", agg_v(&g, cx, 40));
    } else {
        let mut abs: Vec<&Ab> = f.abilities.values().filter(|a| a.landed() + a.missed() > 0).collect();
        abs.sort_by(|a, b| b.total.partial_cmp(&a.total).unwrap());
        o.set(
            "faehigkeiten",
            V::Arr(
                abs.iter()
                    .take(12)
                    .map(|a| {
                        let mut x = V::obj();
                        x.set("id", (a.id & !PET_FLAG).into())
                            .set("name", a.name.as_str().into())
                            .set("schaden", r1(a.total).into())
                            .set("anzahl", a.landed().into())
                            .set("krits", a.crits.into())
                            .set("zauber", a.casts.into());
                        x
                    })
                    .collect(),
            ),
        );
    }
    o
}

/// Skillungen je Klasse mit Rolle – gleiche Schlüssel wie Core/Specs.lua im Addon (Reihenfolge = Vorgabe je Rolle)
const SPEZ: &[(&str, &[(&str, &str)])] = &[
    ("WARRIOR", &[("furor", "nah"), ("waffen", "nah"), ("schutz", "tank")]),
    ("PALADIN", &[("heilig", "heil"), ("schutz", "tank"), ("vergeltung", "nah")]),
    ("HUNTER", &[("treffsicherheit", "fern"), ("tierherrschaft", "fern"), ("ueberleben", "fern")]),
    ("ROGUE", &[("kampf", "nah"), ("meucheln", "nah"), ("taeuschung", "nah")]),
    ("PRIEST", &[("heilig", "heil"), ("disziplin", "heil"), ("schatten", "zauber")]),
    ("SHAMAN", &[("elementar", "zauber"), ("verstaerkung", "nah"), ("wiederherstellung", "heil")]),
    ("MAGE", &[("frost", "zauber"), ("feuer", "zauber"), ("arkan", "zauber")]),
    ("WARLOCK", &[("gebrechen", "zauber"), ("daemonologie", "zauber"), ("zerstoerung", "zauber")]),
    ("DRUID", &[("katze", "nah"), ("baer", "tank"), ("gleichgewicht", "zauber"), ("wiederherstellung", "heil")]),
];

/// Rolle und Skillung in diesem Kampf: Druiden nach Gestalt, sonst nach dem, was wirklich getan wurde
fn role_spec(f: &Fight, up: &dyn Fn(&[u64]) -> f64, class: &str, cur: Option<&(String, String)>) -> Option<(&'static str, String)> {
    let list = SPEZ.iter().find(|x| x.0 == class)?.1;
    let heal: f64 = f.heals.values().map(|h| h.eff).sum();
    let half = 0.5 * f.duration();
    let magic: f64 = f.abilities.values().filter(|a| a.id & PET_FLAG == 0 && a.school > 1).map(|a| a.total).sum();
    let can = |r: &str| list.iter().any(|x| x.1 == r);
    let mostly_magic = magic > 0.5 * f.total;
    let rolle = if class == "DRUID" && up(&[5487, 9634]) >= half {
        "tank"
    } else if class == "DRUID" && up(&[768]) >= half {
        "nah"
    } else if class == "DRUID" && up(&[24858]) >= half {
        "zauber"
    } else if heal > f.total && can("heil") {
        "heil"
    } else if class != "DRUID" && cur.map(|c| c.1 == "tank").unwrap_or(false) && can("tank") {
        "tank"
    } else if can("fern") {
        "fern"
    } else if can("zauber") && (mostly_magic || !can("nah")) {
        "zauber"
    } else {
        "nah"
    };
    let key = match cur {
        Some((k, r)) if r == rolle && list.iter().any(|x| x.0 == k) => k.clone(),
        _ => list.iter().find(|x| x.1 == rolle)?.0.to_string(),
    };
    Some((rolle, key))
}

/// Gemessene Stat-Gewichte einer Rolle fürs Addon. Nullen werden weggelassen: dort gilt der Richtwert des Addons.
fn role_weights(rolle: &str, g: &Agg, cx: &Ctx, stands: Option<&Stands>, lvl: Option<u32>) -> Option<V> {
    let src = match rolle {
        "nah" | "fern" => berater::build(g, cx, stands, &[], None).get("statPrio")?.get("gewichte")?.clone(),
        "zauber" => crate::rollen::owl_v(g, lvl, stands, "Kämpfe als Zauberer").get("gewichteWerte")?.clone(),
        "heil" => crate::rollen::heal_v(g, lvl, stands, "Kämpfe als Heiler").get("gewichteWerte")?.clone(),
        _ => return None,
    };
    let list = match &src {
        V::Obj(l) => l,
        _ => return None,
    };
    let mut o = V::obj();
    let mut n = 0;
    for (k, v) in list {
        let x = v.as_f64().unwrap_or(0.0);
        // Distanz: Stärke und Waffen-DPS der Nahkampfrechnung passen nicht
        if x <= 0.0 || (rolle == "fern" && (k == "str" || k == "waffenDps" || k == "feral")) {
            continue;
        }
        o.set(k, ((x * 1000.0).round() / 1000.0).into());
        if rolle == "fern" && k == "ap" {
            o.set("rap", ((x * 1000.0).round() / 1000.0).into());
        }
        n += 1;
    }
    let kern = match rolle {
        "zauber" => "sp",
        "heil" => "heal",
        _ => "ap",
    };
    if n == 0 || o.get(kern).is_none() {
        return None;
    }
    Some(o)
}

/// Stat-Gewichtung eines einzelnen Kampfs: Wert je Punkt und Anteil in % (alle Werte zusammen = 100 %).
/// `roh` hat die Schlüssel der BiS-Listen: damit rechnet das Fenster die Liste für diesen Kampf neu.
pub(crate) fn gewichtung(rolle: &str, w: &V) -> Option<V> {
    // Schulen stecken schon in „Zauberschaden“, Distanz-AP in „Angriffskraft“
    let namen: [(&str, &str); 13] = [
        ("heal", "Heilung"),
        ("sp", "Zauberschaden"),
        ("krit", "Zauberkrit (1 %)"),
        ("hit", "Zaubertreffer (1 %)"),
        ("int", "Intelligenz"),
        ("spi", "Willenskraft"),
        ("mp5", "Mana alle 5 s"),
        ("str", "Stärke"),
        ("agi", "Beweglichkeit"),
        ("ap", "Angriffskraft"),
        ("kritProzent", "Krit (1 %)"),
        ("trefferProzent", "Treffer (1 %)"),
        ("waffenDps", "Waffen-DPS"),
    ];
    let mut l: Vec<(&str, f64)> = namen.iter().filter_map(|(k, n)| w.get(k).and_then(|x| x.as_f64()).filter(|x| *x > 0.0).map(|x| (*n, x))).collect();
    let sum: f64 = l.iter().map(|x| x.1).sum();
    if l.len() < 2 || sum <= 0.0 {
        return None;
    }
    l.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    let mut o = V::obj();
    o.set("roh", w.clone()).set("einheit", if rolle == "heil" { "HPS" } else { "DPS" }.into()).set(
        "werte",
        V::Arr(
            l.iter()
                .map(|(n, x)| {
                    let mut e = V::obj();
                    e.set("stat", (*n).into()).set("wert", (*x).into()).set("anteil", r1(x / sum * 100.0).into());
                    e
                })
                .collect(),
        ),
    );
    Some(o)
}

pub struct Limits {
    pub fights: usize,
    pub abilities: usize,
    /// so viele Elite-/Bosskämpfe bekommen einen Kampfverlauf (0 = keiner, auch nicht beim letzten Kampf)
    pub verlauf: usize,
}

fn nums(v: &[f64]) -> V {
    V::Arr(v.iter().map(|x| V::Num(r1(*x))).collect())
}

/// Kampfverlauf: Schaden je Sekunde (ich, Gruppe, erlitten), Leben des Hauptgegners, Ereignisse
fn verlauf_v(f: &Fight, cx: &Ctx, me_name: Option<&str>) -> V {
    let mut o = V::obj();
    let n = (f.duration().ceil() as usize + 1).min(3600);
    let pad = |v: &[f64]| -> Vec<f64> {
        let mut x = v.to_vec();
        x.resize(n, 0.0);
        x
    };
    o.set("schritt", 1u64.into()).set("ich", nums(&pad(&f.series)));
    if f.heal_series.iter().chain(&f.over_series).any(|x| *x > 0.0) {
        o.set("heilung", nums(&pad(&f.heal_series))).set("zuviel", nums(&pad(&f.over_series)));
    }
    if f.grp_series.iter().any(|x| *x > 0.0) {
        o.set("gruppe", nums(&pad(&f.grp_series)));
    }
    if f.taken_series.iter().any(|x| *x > 0.0) {
        o.set("erlitten", nums(&pad(&f.taken_series)));
    }
    if let Some(fo) = f.main_foe() {
        let mut g = V::obj();
        g.set("name", fo.name.as_str().into())
            .set("maxHp", r1(fo.maxhp).into())
            .set("hp", V::Arr(fo.hp.iter().map(|(t, p)| V::Arr(vec![V::Num(r1(*t)), V::Num(r3(*p))])).collect()));
        o.set("gegner", g);
    }
    let mut m: Vec<V> = Vec::new();
    let me = me_name.unwrap_or("");
    for k in f.marks.iter().chain(f.top_hits.iter()) {
        let own = !k.src.is_empty() && k.src == me;
        let art = match k.kind {
            "aura+" if own && !cx.ever_cast.contains(&k.id) || cx.proc_ids.contains(&k.id) => "proc",
            "aura-" if own && !cx.ever_cast.contains(&k.id) || cx.proc_ids.contains(&k.id) => "procEnde",
            "aura+" => "buff",
            "aura-" => "buffEnde",
            x => x,
        };
        let mut e = V::obj();
        e.set("t", r1(k.t - f.start).into()).set("art", art.into()).set("name", k.name.as_str().into());
        if k.id > 0 {
            e.set("id", k.id.into());
        }
        if !k.src.is_empty() && !own {
            e.set("von", k.src.as_str().into());
        }
        if k.amount > 0.0 {
            e.set("wert", r1(k.amount).into());
        }
        m.push(e);
    }
    o.set("marken", V::Arr(m));
    o
}

/// Synthetischer Stand aus dem Kampflog, wenn das Addon (noch) keine Stände geliefert hat
fn log_stand(f: &Fight) -> String {
    format!(
        "iL{}-AP{}",
        f.ilvl.map(|x| x.to_string()).unwrap_or_else(|| "?".into()),
        f.ap.map(|x| format!("{}", x as i64)).unwrap_or_else(|| "?".into())
    )
}

pub fn build(an: &Analyzer, stands: Option<&Stands>, proc_ids: &HashSet<u64>, lim: &Limits, meta: V) -> V {
    let cx = Ctx { ever_cast: &an.ever_cast, proc_ids };
    let mut all: Vec<&Fight> = an.fights.iter().collect();
    if let Some(c) = &an.cur {
        all.push(c);
    }
    // Charakterstufe kommt aus der Zeitleiste des Addons (das Kampflog kennt nur die Gegenstandsstufe)
    let level_of = |f: &Fight| -> Option<u32> { stands.and_then(|s| s.level_at(f.start)) };
    let stand_of = |f: &Fight| -> String {
        stands.and_then(|s| s.at(f.start)).cloned().unwrap_or_else(|| log_stand(f))
    };

    let mut total = Agg::default();
    let mut by_level: BTreeMap<u32, Agg> = BTreeMap::new();
    let mut by_stand: BTreeMap<String, Agg> = BTreeMap::new();
    let mut stand_order: Vec<String> = Vec::new();
    for f in &all {
        total.add(f);
        if let Some(l) = level_of(f) {
            by_level.entry(l).or_default().add(f);
        }
        let s = stand_of(f);
        if !stand_order.contains(&s) {
            stand_order.push(s.clone());
        }
        by_stand.entry(s).or_default().add(f);
    }

    // Zonen-Besuche (z. B. ein Dungeonlauf): aufeinanderfolgende Kämpfe in derselben Zone,
    // neuer Besuch bei Zonenwechsel oder mehr als 45 min Pause
    struct Visit<'a> {
        zone: String,
        fights: Vec<&'a Fight>,
    }
    let mut visits: Vec<Visit> = Vec::new();
    for f in &all {
        let z = f.zone.clone().unwrap_or_default();
        let new = match visits.last() {
            Some(v) => v.zone != z || f.start - v.fights.last().map(|x| x.end).unwrap_or(f.start) > 2700.0,
            None => true,
        };
        if new {
            visits.push(Visit { zone: z, fights: Vec::new() });
        }
        visits.last_mut().unwrap().fights.push(f);
    }
    let cur_zone = an.zone.clone().unwrap_or_default();
    let n_vis = visits.len();
    let mut besuche = Vec::new();
    let mut je_besuch = V::obj();
    let mut aktuell: Option<String> = None;
    for (i, v) in visits.iter().enumerate().rev().take(40) {
        let id = format!("Z{}", i + 1);
        let mut g = Agg::default();
        for f in &v.fights {
            g.add(f);
        }
        let is_cur = i + 1 == n_vis && !cur_zone.is_empty() && v.zone == cur_zone;
        if is_cur {
            aktuell = Some(id.clone());
        }
        let mut e = V::obj();
        e.set("id", id.as_str().into())
            .set("zone", (if v.zone.is_empty() { "Unbekannte Zone" } else { v.zone.as_str() }).into())
            .set("von", fmt_time(v.fights[0].start).into())
            .set("bis", fmt_time(v.fights.last().unwrap().end).into())
            .set("kaempfe", g.fights.into())
            .set("dauer", r1(g.dur).into())
            .set("schaden", r1(g.total).into())
            .set("dps", r1(g.total / g.dur.max(1.0)).into())
            .set("bosse", (v.fights.iter().filter(|f| f.encounter.is_some()).count() as u64).into())
            .set("elite", (v.fights.iter().filter(|f| f.is_elite()).count() as u64).into())
            .set("aktuell", is_cur.into());
        // Detailauswertung nur für die letzten 12 Besuche (Dateigröße)
        if besuche.len() < 12 {
            je_besuch.set(&id, agg_v(&g, &cx, lim.abilities));
        }
        besuche.push(e);
    }

    let mut o = meta;
    let mut sp = V::obj();
    sp.set("name", an.me_name.clone().into()).set("guid", an.me.clone().into());
    if let Some(s) = stands {
        sp.set("addonCharakter", s.char_key.as_str().into());
    }
    o.set("spieler", sp);
    let mut q = V::obj();
    q.set("zeilen", an.lines.into())
        .set("erweitertesLog", an.advanced.into())
        .set("logVersion", an.log_version.clone().into())
        .set("standsAusAddon", stands.map(|s| !s.timeline.is_empty()).unwrap_or(false).into());
    o.set("einlesen", q);
    o.set("gesamt", agg_v(&total, &cx, lim.abilities));
    // Buffs je Kampf (Log + Momentaufnahmen des Addons)
    let fight_buffs: Vec<BTreeMap<u64, BuffUp>> = all.iter().map(|f| buffs_of(f, stands, &an.buff_removed)).collect();
    let (buffs_v, seen_buffs) = buffs_report(&all, &fight_buffs, &cx, an.me_name.as_deref(), stands);
    let klassen_log = classes_from_buffs(&buffs_v);
    // Verbrauchsgüter je Kampf (Elixier, Essen, Feuerwasser, Wetz-/Gewichtsstein …), mind. halbe Kampfzeit aktiv
    let consum: Vec<Vec<String>> = all
        .iter()
        .zip(fight_buffs.iter())
        .map(|(f, m)| {
            let d = f.duration();
            m.iter()
                .filter(|(id, b)| (is_consumable(**id, &b.name) || camp_combat(&b.name, buff_text_of(stands, **id))) && b.uptime >= 0.5 * d)
                .map(|(_, b)| b.name.clone())
                .collect()
        })
        .collect();
    let clean_of = |f: &Fight| -> bool { all.iter().position(|x| std::ptr::eq(*x, f)).map(|i| consum[i].is_empty()).unwrap_or(true) };
    let mut clean = Agg::default();
    for (i, f) in all.iter().enumerate() {
        if consum[i].is_empty() {
            clean.add(f);
        }
    }
    let n_consum = consum.iter().filter(|c| !c.is_empty()).count();
    o.set("buffs", buffs_v);
    let mut bv = berater::build(&total, &cx, stands, &seen_buffs, if clean.fights >= 5 && n_consum > 0 { Some(&clean) } else { None });
    let mut vb = V::obj();
    vb.set("kaempfeMit", (n_consum as u64).into())
        .set("kaempfeOhne", clean.fights.into())
        .set("dpsOhne", if clean.fights > 0 { r1(clean.total / clean.dur.max(1.0)).into() } else { V::Null })
        .set("hinweis", "Kämpfe mit Elixier, Essen, Feuerwasser oder Wetz-/Gewichtsstein (mind. halbe Kampfzeit aktiv) zählen bei der AP-Steigung und den Vorher/Nachher-Vergleichen nicht mit, sobald es genug Kämpfe ohne gibt.".into());
    bv.set("verbrauch", vb);
    bv.set("klassenAusLog", klassen_log);
    // Rolle/Gestalt je Kampf: Eule, Katze, Bär (Gestalt mind. halbe Kampfzeit), sonst Heiler (mehr Heilung als Schaden)
    let mut by_prof: BTreeMap<&'static str, Agg> = BTreeMap::new();
    for (i, f) in all.iter().enumerate() {
        let d = f.duration();
        let up = |ids: &[u64]| fight_buffs[i].iter().filter(|(id, _)| ids.contains(id)).map(|(_, b)| b.uptime).sum::<f64>();
        let heal: f64 = f.heals.values().map(|h| h.eff).sum();
        let p = if up(&[24858]) >= 0.5 * d {
            "eule"
        } else if up(&[768]) >= 0.5 * d {
            "katze"
        } else if up(&[5487, 9634]) >= 0.5 * d {
            "baer"
        } else if heal > f.total {
            "heiler"
        } else {
            "sonst"
        };
        by_prof.entry(p).or_default().add(f);
    }
    // Rolle/Skillung je Kampf (alle Klassen) und daraus gemessene Gewichte
    let klasse = stands
        .and_then(|s| s.timeline.last().and_then(|(_, id, _)| s.info.get(id)))
        .and_then(|i| i.get("class"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let cur_spez = stands.and_then(|s| s.spez.as_ref());
    let mut rollen: HashMap<u64, (&'static str, String)> = HashMap::new();
    let mut by_role: BTreeMap<&'static str, Agg> = BTreeMap::new();
    let mut n_role: BTreeMap<String, u64> = BTreeMap::new();
    let mut zuletzt: Option<(&'static str, String)> = None;
    for (i, f) in all.iter().enumerate() {
        // gerade begonnener Boss, noch nichts getan: Rolle aus dem Kampf davor
        if let (true, true, Some(z)) = (f.total <= 0.0, f.heals.is_empty(), &zuletzt) {
            rollen.insert(f.id, z.clone());
            continue;
        }
        let up = |ids: &[u64]| fight_buffs[i].iter().filter(|(id, _)| ids.contains(id)).map(|(_, b)| b.uptime).sum::<f64>();
        if let Some((r, k)) = role_spec(f, &up, &klasse, cur_spez) {
            by_role.entry(r).or_default().add(f);
            *n_role.entry(k.clone()).or_default() += 1;
            zuletzt = Some((r, k.clone()));
            rollen.insert(f.id, (r, k));
        }
    }
    let lvl_role = all.last().and_then(|f| level_of(f));
    let mut sg = V::obj();
    for (r, g) in &by_role {
        // unter 5 Kämpfen oder 60 s schwanken die Werte zu stark
        if g.fights < 5 || g.dur < 60.0 {
            continue;
        }
        if let Some(w) = role_weights(r, g, &cx, stands, lvl_role) {
            let mut e = V::obj();
            e.set("kaempfe", g.fights.into()).set("dauer", r1(g.dur).into()).set("werte", w);
            sg.set(r, e);
        }
    }
    bv.set("spezGewichte", sg);
    let mut nv = V::obj();
    for (k, n) in &n_role {
        nv.set(k, (*n).into());
    }
    bv.set("spezKaempfe", nv).set("klasse", klasse.as_str().into());
    // je Kampf eigene Gewichtung (nicht für die kleine Sync-Datei; unter 20 s ist zu wenig gemessen)
    let mut boss_gew: HashMap<u64, V> = HashMap::new();
    if lim.verlauf > 0 {
        for f in all.iter().rev().filter(|f| f.duration() >= 20.0).take(300) {
            if let Some((r, _)) = rollen.get(&f.id) {
                let mut g = Agg::default();
                g.add(f);
                if let Some(x) = role_weights(r, &g, &cx, stands, level_of(f)).and_then(|w| gewichtung(r, &w)) {
                    boss_gew.insert(f.id, x);
                }
            }
        }
    }
    let mark = |v: &mut V, f: &Fight| {
        if let Some(x) = boss_gew.get(&f.id) {
            v.set("gewichtung", x.clone());
        }
        if let Some((r, k)) = rollen.get(&f.id) {
            v.set("rolle", (*r).into()).set("spez", k.as_str().into());
        }
    };
    let mut pv = V::obj();
    for (k, g) in &by_prof {
        let heal: f64 = g.heals.values().map(|h| h.eff).sum();
        let mut e = V::obj();
        e.set("kaempfe", g.fights.into())
            .set("dauer", r1(g.dur).into())
            .set("dps", r1(g.total / g.dur.max(1.0)).into())
            .set("hps", r1(heal / g.dur.max(1.0)).into());
        pv.set(k, e);
    }
    bv.set("profile", pv);
    let lvl_now = all.last().and_then(|f| level_of(f));
    let heal_src = by_prof.get("heiler").filter(|g| g.fights > 0);
    bv.set(
        "heilung",
        match heal_src {
            Some(g) => crate::rollen::heal_v(g, lvl_now, stands, "Kämpfe als Heiler"),
            None => crate::rollen::heal_v(&total, lvl_now, stands, "alle Kämpfe (Heilung nebenbei)"),
        },
    );
    let owl_src = by_prof.get("eule").filter(|g| g.fights > 0);
    bv.set(
        "eule",
        match owl_src {
            Some(g) => crate::rollen::owl_v(g, lvl_now, stands, "Kämpfe in Mondkingestalt"),
            None => crate::rollen::owl_v(&total, lvl_now, stands, "alle Kämpfe (Zauberschaden)"),
        },
    );
    o.set("berater", bv);

    let last = an.cur.as_ref().or(an.fights.last());
    let me_name = an.me_name.as_deref();
    o.set(
        "letzterKampf",
        last.map(|f| {
            let mut v = fight_v(f, Some(&stand_of(f)), level_of(f), &cx, true);
            mark(&mut v, f);
            if lim.verlauf > 0 {
                v.set("verlauf", verlauf_v(f, &cx, me_name));
            }
            v
        })
        .into(),
    );
    // Elite- und Bosskämpfe mit Kampfverlauf (neueste zuerst)
    if lim.verlauf > 0 {
        o.set(
            "eliteKaempfe",
            V::Arr(
                all.iter()
                    .rev()
                    .filter(|f| f.is_elite())
                    .take(lim.verlauf)
                    .map(|f| {
                        let mut v = fight_v(f, Some(&stand_of(f)), level_of(f), &cx, false);
                        mark(&mut v, f);
                        v.set("verlauf", verlauf_v(f, &cx, me_name));
                        v
                    })
                    .collect(),
            ),
        );
    }
    // Nur Raidbosse, ohne Trash (neueste zuerst) – unabhängig davon, wie viele andere Kämpfe es gab
    if lim.verlauf > 0 {
        o.set(
            "raidBosse",
            V::Arr(
                all.iter()
                    .rev()
                    .filter(|f| f.raid)
                    .take(150)
                    .enumerate()
                    .map(|(i, f)| {
                        let mut v = fight_v(f, Some(&stand_of(f)), level_of(f), &cx, false);
                        mark(&mut v, f);
                        if i < 60 {
                            v.set("verlauf", verlauf_v(f, &cx, me_name));
                        }
                        v
                    })
                    .collect(),
            ),
        );
    }
    o.set("laeuft", an.cur.is_some().into());
    o.set("besuche", V::Arr(besuche));
    o.set("jeBesuch", je_besuch);
    o.set("zoneAktuell", if cur_zone.is_empty() { V::Null } else { cur_zone.as_str().into() });
    o.set("besuchAktuell", aktuell.into());

    let mut lv = V::obj();
    let mut lv_list = Vec::new();
    for (l, g) in &by_level {
        lv.set(&l.to_string(), agg_v(g, &cx, lim.abilities));
        let mut e = V::obj();
        e.set("level", (*l as u64).into())
            .set("dps", r1(g.total / g.dur.max(1.0)).into())
            .set("kaempfe", g.fights.into())
            .set("schaden", r1(g.total).into())
            .set("dauer", r1(g.dur).into());
        lv_list.push(e);
    }
    o.set("jeLevel", lv);
    o.set("levelVerlauf", V::Arr(lv_list));

    // Veränderung von Level zu Level
    let levels: Vec<(&u32, &Agg)> = by_level.iter().collect();
    let latest_stand_at_level = |lvl: u32| -> Option<&V> {
        let s = stands?;
        let id = s.timeline.iter().rev().find(|(_, _, l)| *l == Some(lvl)).map(|x| &x.1)?;
        s.info.get(id)
    };
    // bereinigte Aggregate je Level (ohne Verbrauchsgüter)
    let mut by_level_clean: BTreeMap<u32, Agg> = BTreeMap::new();
    for f in &all {
        if let (Some(l), true) = (level_of(f), clean_of(f)) {
            by_level_clean.entry(l).or_default().add(f);
        }
    }
    let mut lvc = Vec::new();
    for w in levels.windows(2) {
        let ((la, ga), (lb, gb)) = (w[0], w[1]);
        let (da, db) = (ga.total / ga.dur.max(1.0), gb.total / gb.dur.max(1.0));
        let mut e = V::obj();
        e.set("von", (*la as u64).into())
            .set("nach", (*lb as u64).into())
            .set("dpsVorher", r1(da).into())
            .set("dpsNachher", r1(db).into())
            .set("deltaProzent", r3(if da > 0.0 { db / da - 1.0 } else { 0.0 }).into())
            .set("kaempfeVorher", ga.fights.into())
            .set("kaempfeNachher", gb.fights.into())
            .set("faehigkeiten", compare_v(ga, gb))
            .set("werte", stat_diff_v(latest_stand_at_level(*la), latest_stand_at_level(*lb)));
        set_clean(&mut e, by_level_clean.get(la), by_level_clean.get(lb), ga.fights, gb.fights);
        lvc.push(e);
    }
    o.set("levelVergleich", V::Arr(lvc));

    // Ausrüstungswechsel: Zeitabschnitte mit gleicher Ausrüstung, Vergleich davor/danach
    let mut wechsel = Vec::new();
    if let Some(s) = stands {
        // (Beginn, Stand-ID, Ausrüstung)
        let mut epochs: Vec<(f64, String, Vec<(String, i64, String)>)> = Vec::new();
        for (lt, id, _) in &s.timeline {
            let sig = gear_sig(s.info.get(id));
            if sig.is_empty() {
                continue;
            }
            if epochs.last().map(|e| e.2 != sig).unwrap_or(true) {
                epochs.push((*lt, id.clone(), sig));
            }
        }
        for k in 1..epochs.len() {
            let (t0, t1) = (epochs[k - 1].0, epochs[k].0);
            let t2 = epochs.get(k + 1).map(|e| e.0).unwrap_or(f64::MAX);
            let mut before = Agg::default();
            let mut after = Agg::default();
            let mut before_c = Agg::default();
            let mut after_c = Agg::default();
            for f in &all {
                let c = clean_of(f);
                if f.start >= t0 && f.start < t1 {
                    before.add(f);
                    if c {
                        before_c.add(f);
                    }
                } else if f.start >= t1 && f.start < t2 {
                    after.add(f);
                    if c {
                        after_c.add(f);
                    }
                }
            }
            let (ga, gb) = (&epochs[k - 1].2, &epochs[k].2);
            let mut changes = Vec::new();
            for (slot, id, name) in gb {
                match ga.iter().find(|x| &x.0 == slot) {
                    Some(old) if old.1 == *id => {}
                    Some(old) => changes.push(format!("{}: {} → {}", slot, old.2, name)),
                    None => changes.push(format!("{}: – → {}", slot, name)),
                }
            }
            for (slot, _, name) in ga {
                if !gb.iter().any(|x| &x.0 == slot) {
                    changes.push(format!("{}: {} → –", slot, name));
                }
            }
            // letzter Stand vor dem Wechsel
            let prev_id = s.timeline.iter().filter(|x| x.0 < t1).last().map(|x| x.1.clone());
            let (da, db) = (before.total / before.dur.max(1.0), after.total / after.dur.max(1.0));
            let mut e = V::obj();
            e.set("zeit", fmt_time(t1).into())
                .set("aenderungen", V::Arr(changes.into_iter().map(V::Str).collect()))
                .set("geaendert", V::Arr(gb.iter().filter(|x| !ga.contains(x)).map(|x| {
                    let mut it = V::obj();
                    it.set("platz", x.0.as_str().into()).set("id", x.1.into()).set("name", x.2.as_str().into());
                    it
                }).collect()))
                .set("kaempfeVorher", before.fights.into())
                .set("kaempfeNachher", after.fights.into())
                .set("dpsVorher", if before.fights > 0 { r1(da).into() } else { V::Null })
                .set("dpsNachher", if after.fights > 0 { r1(db).into() } else { V::Null })
                .set("deltaProzent", if before.fights > 0 && after.fights > 0 && da > 0.0 { r3(db / da - 1.0).into() } else { V::Null })
                .set("faehigkeiten", compare_v(&before, &after))
                .set("werte", stat_diff_v(prev_id.as_ref().and_then(|i| s.info.get(i)), s.info.get(&epochs[k].1)));
            set_clean(&mut e, Some(&before_c), Some(&after_c), before.fights, after.fights);
            wechsel.push(e);
        }
    }
    wechsel.reverse(); // neueste zuerst
    o.set("wechsel", V::Arr(wechsel));

    let mut sv = V::obj();
    let mut sv_list = Vec::new();
    for id in &stand_order {
        let g = &by_stand[id];
        let mut a = agg_v(g, &cx, lim.abilities);
        let info = stands.and_then(|s| s.info.get(id)).cloned();
        let label = info
            .as_ref()
            .and_then(|i| i.get("label"))
            .and_then(|x| x.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| id.clone());
        if let V::Obj(list) = &mut a {
            list.insert(0, ("stand".into(), info.unwrap_or(V::Null)));
            list.insert(0, ("label".into(), label.as_str().into()));
            list.insert(0, ("id".into(), id.as_str().into()));
        }
        sv.set(id, a);
        let mut e = V::obj();
        e.set("id", id.as_str().into())
            .set("label", label.into())
            .set("dps", r1(g.total / g.dur.max(1.0)).into())
            .set("kaempfe", g.fights.into())
            .set("von", fmt_time(g.first).into());
        sv_list.push(e);
    }
    o.set("jeStand", sv);
    o.set("standVerlauf", V::Arr(sv_list));

    let n = all.len();
    let from = n.saturating_sub(lim.fights);
    o.set(
        "kaempfe",
        V::Arr(
            all[from..]
                .iter()
                .rev()
                .enumerate()
                .map(|(i, f)| {
                    let mut v = fight_v(f, Some(&stand_of(f)), level_of(f), &cx, false);
                    mark(&mut v, f);
                    // die neuesten Kämpfe bekommen ihren Verlauf direkt mit (zum Aufklappen in der Liste)
                    if i < lim.verlauf {
                        v.set("verlauf", verlauf_v(f, &cx, me_name));
                    }
                    v
                })
                .collect(),
        ),
    );
    o
}


/// Gestalten sind keine Buffs im Sinne der Beratung
fn is_form(id: u64, name: &str) -> bool {
    matches!(id, 768 | 5487 | 9634 | 783 | 1066 | 24858 | 33891 | 3025 | 5419 | 9635)
        || name.contains("gestalt")
        || name.ends_with("form")
}

/// Buffs eines Kampfes: aus dem Log, ergänzt um die letzte Momentaufnahme des Addons vor Kampfbeginn
/// (ein Buff aus der Aufnahme gilt als aktiv, solange das Log danach kein Ende meldet)
fn buffs_of(f: &Fight, stands: Option<&Stands>, removed: &HashMap<u64, Vec<f64>>) -> BTreeMap<u64, BuffUp> {
    let mut b = f.buffs.clone();
    let snap = stands.and_then(|s| s.buffs.iter().rev().find(|(lt, _)| *lt <= f.start + 1.0));
    if let Some((lt, ids)) = snap {
        if f.start - lt <= 3.0 * 3600.0 {
            for (id, name) in ids {
                if b.contains_key(id) {
                    continue;
                }
                let rem = removed.get(id).map(|v| v.as_slice()).unwrap_or(&[]);
                if rem.iter().any(|t| *t > *lt && *t <= f.start) {
                    continue; // vor dem Kampf ausgelaufen
                }
                let end = rem.iter().copied().find(|t| *t > f.start && *t <= f.end).unwrap_or(f.end);
                b.insert(*id, BuffUp { name: name.clone(), src: String::new(), uptime: (end - f.start).max(0.0), at_start: true });
            }
        }
    }
    b
}

/// Lange Buffs (vor dem Kampf zu holen): laut Addon ≥ 5 min oder dauerhaft, sonst nach Namen
/// Pseudo-Buff des Addons für eine vorübergehende Waffenverzauberung (ID 9 000 000 000 + Verzauberung)
pub fn is_weapon_pseudo(id: u64, name: &str) -> bool {
    id >= 9_000_000_000 || name.starts_with("Waffe: ")
}

/// Klassen in der Gruppe aus fremden Buffs ableiten: {KLASSE: Anzahl verschiedener Wirker (max. 3)}
pub fn classes_from_buffs(b: &V) -> V {
    const M: [(&str, &str); 14] = [
        ("Segen der Könige", "PALADIN"), ("Segen der Macht", "PALADIN"), ("Segen der Weisheit", "PALADIN"), ("Aura der Hingabe", "PALADIN"),
        ("Schlachtruf", "WARRIOR"), ("Seelenstärke", "PRIEST"), ("Göttlicher Willen", "PRIEST"), ("Arkane Intelligenz", "MAGE"),
        ("Stärke der Erde", "SHAMAN"), ("Flammenzunge", "SHAMAN"), ("Anmut der Luft", "SHAMAN"), ("Windzorn", "SHAMAN"),
        ("Mal der Wildnis", "DRUID"), ("Aura des Volltreffers", "HUNTER"),
    ];
    let mut by: BTreeMap<&str, HashSet<String>> = BTreeMap::new();
    if let Some(V::Arr(list)) = b.get("liste") {
        for e in list {
            let name = e.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let von = e.get("von").and_then(|x| x.as_str()).unwrap_or("");
            let art = e.get("art").and_then(|x| x.as_str()).unwrap_or("");
            if art != "fremd" || von.is_empty() {
                continue;
            }
            if let Some((_, cl)) = M.iter().find(|(m, _)| name.contains(m)) {
                by.entry(cl).or_default().insert(von.to_string());
            }
        }
    }
    let mut o = V::obj();
    for (cl, set) in by {
        o.set(cl, ((set.len().min(3)) as u64).into());
    }
    o
}

/// Lagerfeuer-Buff (Forever)?
pub fn is_camp(name: &str) -> bool {
    name.contains("Lagervorteil") || name.contains("Lagerfeuer") || name.contains("Gut erholt")
}

/// Wirkt ein Buff laut Beschreibung auf den Schaden? (Werte, Angriffskraft, Krit, Tempo, Schaden …)
pub fn combat_text(t: &str) -> bool {
    const K: [&str; 11] = ["Angriffskraft", "Stärke", "Beweglichkeit", "kritisch", "Krit", "Schaden", "Tempo", "Angriffsgeschwindigkeit", "Trefferchance", "Waffenfertigkeit", "Rüstungsdurchschlag"];
    K.iter().any(|k| t.contains(k))
}

/// Lagerfeuer-Buff, der laut Spiel-Tooltip den Schaden beeinflusst (nur dann wird er herausgerechnet)
pub fn camp_combat(name: &str, text: Option<&str>) -> bool {
    is_camp(name) && text.map(combat_text).unwrap_or(false)
}

fn buff_text_of(stands: Option<&Stands>, id: u64) -> Option<&str> {
    stands.and_then(|s| s.buff_text.get(&id)).map(|x| x.as_str())
}

/// Verbrauchsgut-Buff? (Pseudo-Buff „Waffe: …“ vom Addon, Elixiere, Essen, Feuerwasser, Rollen)
pub fn is_consumable(id: u64, name: &str) -> bool {
    if is_weapon_pseudo(id, name) {
        return true;
    }
    const M: [&str; 11] = ["Elixier", "Satt", "Wohlgenährt", "Feuerwasser", "Saft", "Juju", "Trank", "Beschwert", "Geschärft", "Tintenfisch", "Wüstenknödel"];
    M.iter().any(|m| name.contains(m))
}

/// Vorher/Nachher ohne Kämpfe mit Verbrauchsgütern, wenn sich der Anteil unterscheidet und genug Kämpfe übrig sind
pub fn set_clean(e: &mut V, a: Option<&Agg>, b: Option<&Agg>, na_all: u64, nb_all: u64) {
    let (a, b) = match (a, b) {
        (Some(a), Some(b)) => (a, b),
        _ => return,
    };
    if a.fights == na_all && b.fights == nb_all {
        return; // keine Verbrauchsgüter im Spiel – nichts zu bereinigen
    }
    let (da, db) = (a.total / a.dur.max(1.0), b.total / b.dur.max(1.0));
    let ok = a.fights >= 3 && b.fights >= 3 && da > 0.0;
    e.set("bereinigt", ok.into())
        .set("kaempfeVorherOhne", a.fights.into())
        .set("kaempfeNachherOhne", b.fights.into())
        .set("dpsVorherOhne", if a.fights > 0 { r1(da).into() } else { V::Null })
        .set("dpsNachherOhne", if b.fights > 0 { r1(db).into() } else { V::Null })
        .set("deltaProzentOhne", if ok { r3(db / da - 1.0).into() } else { V::Null });
}

fn is_long(id: u64, name: &str, stands: Option<&Stands>) -> bool {
    if let Some(d) = stands.and_then(|s| s.buff_dur.get(&id)) {
        return *d == 0.0 || *d >= 300.0;
    }
    const LONG: [&str; 14] = [
        "Mal der Wildnis", "Gabe der Wildnis", "Dornen", "Segen", "Schlachtruf", "Satt", "Wohlgenährt", "Elixier",
        "Beschwert", "Geschärft", "Arkane Intelligenz", "Seelenstärke", "Rudelführer", "Aura",
    ];
    LONG.iter().any(|m| name.contains(m))
}

fn buffs_report(all: &[&Fight], fb: &[BTreeMap<u64, BuffUp>], cx: &Ctx, me: Option<&str>, stands: Option<&Stands>) -> (V, Vec<String>) {
    let snapshots = stands.map(|s| !s.buffs.is_empty()).unwrap_or(false);
    struct Acc {
        name: String,
        srcs: BTreeMap<String, u64>,
        uptime: f64,
        at_start: u64,
        with: Agg,
        without: Agg,
    }
    let mut acc: BTreeMap<u64, Acc> = BTreeMap::new();
    let mut seen: Vec<String> = Vec::new();
    let total_dur: f64 = all.iter().map(|f| f.duration()).sum();
    for m in fb {
        for (id, b) in m {
            if is_form(*id, &b.name) {
                continue;
            }
            acc.entry(*id).or_insert_with(|| Acc { name: b.name.clone(), srcs: BTreeMap::new(), uptime: 0.0, at_start: 0, with: Agg::default(), without: Agg::default() });
            if !seen.contains(&b.name) {
                seen.push(b.name.clone());
            }
        }
    }
    for (i, f) in all.iter().enumerate() {
        let d = f.duration();
        for (id, a) in acc.iter_mut() {
            match fb[i].get(id) {
                Some(b) => {
                    a.uptime += b.uptime.min(d);
                    if b.at_start {
                        a.at_start += 1;
                    }
                    if !b.src.is_empty() {
                        *a.srcs.entry(b.src.clone()).or_default() += 1;
                    }
                    if b.uptime >= 0.5 * d {
                        a.with.add(f);
                    } else if b.uptime < 0.1 * d {
                        a.without.add(f);
                    }
                }
                None => a.without.add(f),
            }
        }
    }
    let me_short = me.map(|m| m.split('-').next().unwrap_or(m).to_string());
    let mut rows: Vec<(f64, V)> = Vec::new();
    let mut tipps: Vec<String> = Vec::new();
    // gebündelt: erneuern (eigene / von anderen) und die größten Mit/Ohne-Effekte
    let mut renew_own: Vec<String> = Vec::new();
    let mut renew_other: Vec<String> = Vec::new();
    let mut effects: Vec<(f64, String)> = Vec::new();
    for (id, a) in &acc {
        let src = a.srcs.iter().max_by_key(|x| x.1).map(|x| x.0.clone()).unwrap_or_default();
        let mine = me_short.as_ref().map(|m| src.split('-').next() == Some(m.as_str())).unwrap_or(false);
        // vorübergehende Waffenverzauberung (Pseudo-Buff aus dem Addon) – selbst aufgetragen
        let kind = if is_weapon_pseudo(*id, &a.name) || cx.ever_cast.contains(id) {
            "eigen"
        } else if !src.is_empty() && !mine {
            "fremd"
        } else if mine {
            "proc"
        } else {
            "unbekannt"
        };
        let ratio = if total_dur > 0.0 { a.uptime / total_dur } else { 0.0 };
        let (dw, dn) = (a.with.total / a.with.dur.max(1.0), a.without.total / a.without.dur.max(1.0));
        let enough = a.with.fights >= 3 && a.without.fights >= 3;
        let mut e = V::obj();
        e.set("id", (*id).into())
            .set("name", a.name.as_str().into())
            .set("art", kind.into())
            .set("von", if src.is_empty() { V::Null } else { src.split('-').next().unwrap_or(&src).into() })
            .set("laufzeit", ((ratio * 1000.0).round() / 1000.0).into())
            .set("beiKampfbeginn", a.at_start.into())
            .set("kaempfeMit", a.with.fights.into())
            .set("kaempfeOhne", a.without.fights.into())
            .set("dpsMit", if a.with.fights > 0 { r1(dw).into() } else { V::Null })
            .set("dpsOhne", if a.without.fights > 0 { r1(dn).into() } else { V::Null })
            .set("effektProzent", if enough && dn > 0.0 { r3(dw / dn - 1.0).into() } else { V::Null })
            .set("sicher", enough.into());
        let long = is_long(*id, &a.name, stands);
        e.set("lang", long.into());
        let txt = buff_text_of(stands, *id);
        e.set("text", txt.map(|t| V::Str(t.to_string())).unwrap_or(V::Null))
            .set("lagerfeuer", is_camp(&a.name).into())
            .set("verbrauch", (is_consumable(*id, &a.name) || camp_combat(&a.name, txt)).into())
            .set("kampfwirksam", txt.map(|t| V::Bool(combat_text(t))).unwrap_or(V::Null));
        if is_camp(&a.name) && ratio >= 0.02 {
            tipps.push(match txt {
                Some(t) if combat_text(t) => format!("Lagerfeuer – {}: {} Lief in {:.0} % deiner Kampfzeit; Kämpfe damit zählen bei Stat-Gewichten und Vorher/Nachher nicht mit.", a.name, t.trim_end_matches('.').to_string() + ".", ratio * 100.0),
                Some(t) => format!("Lagerfeuer – {}: {} Kein Einfluss auf den Schaden.", a.name, t.trim_end_matches('.').to_string() + "."),
                None => format!("Lagerfeuer – {} lief in {:.0} % deiner Kampfzeit. Was der Buff gibt, liest das Addon nach /reload aus dem Tooltip.", a.name, ratio * 100.0),
            });
        }
        rows.push((a.uptime, e));
        // "erneuern" nur für lange Buffs und nur, wenn das Addon die Buffs vor dem Log kennt
        if snapshots && long && (kind == "eigen" || kind == "fremd") && ratio < 0.8 && a.with.fights + a.without.fights >= 5 {
            let item = format!("{} ({:.0} %)", a.name, ratio * 100.0);
            let list = if kind == "fremd" { &mut renew_other } else { &mut renew_own };
            if !list.iter().any(|x| x.starts_with(&format!("{} (", a.name))) {
                list.push(item);
            }
        }
        // Mit/ohne-Vergleich als Tipp nur bei Buffs von anderen mit genug Kämpfen (eigene Buffs hängen zu sehr an der Situation)
        if kind == "fremd" && a.with.fights >= 5 && a.without.fights >= 5 && dn > 0.0 && (dw / dn - 1.0).abs() >= 0.05 {
            effects.push(((dw / dn - 1.0).abs(), format!(
                "Mit {} (von {}) hast du {:+.0} % DPS gemacht ({} gegen {} Kämpfe; Level und Gegner sind nicht herausgerechnet).",
                a.name,
                src.split('-').next().unwrap_or(&src),
                (dw / dn - 1.0) * 100.0,
                a.with.fights,
                a.without.fights
            )));
        }
    }
    rows.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let mut bundled = Vec::new();
    if !renew_own.is_empty() {
        bundled.push(format!("Vor dem Kampf erneuern (Laufzeit in deiner Kampfzeit): {}.", renew_own.join(", ")));
    }
    if !renew_other.is_empty() {
        bundled.push(format!("Erneuern lassen: {}.", renew_other.join(", ")));
    }
    effects.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    bundled.extend(effects.into_iter().take(3).map(|x| x.1));
    bundled.extend(tipps);
    let tipps = bundled;
    let mut o = V::obj();
    o.set("liste", V::Arr(rows.into_iter().map(|x| x.1).collect()))
        .set("tipps", V::Arr(tipps.into_iter().map(V::Str).collect()))
        .set("addonMomentaufnahmen", snapshots.into())
        .set("hinweis", "Laufzeit = Anteil deiner Kampfzeit mit dem Buff. „mit“ = Buff mind. die halbe Kampfzeit aktiv, „ohne“ = unter 10 %. Buffs von vor dem Log-Start kennt nur das Addon (Momentaufnahmen nach /reload).".into());
    (o, seen)
}
