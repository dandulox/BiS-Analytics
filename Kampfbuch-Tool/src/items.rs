//! Stat-Priorität und Item-Vorschläge.
//! Die Gewichte kommen aus dem Berater (eigene Kampfdaten). Items werden NICHT aus Wowhead kopiert:
//! wir bauen nur gezielte Such-Links in die Forever-Datenbank von Wowhead, die mit deinen Gewichten sortieren.
use crate::report::Stands;
use crate::value::V;

pub struct Weights {
    pub ap: f64,
    pub str_: f64,
    pub agi: f64,
    /// DPS je +1 % Krit / Treffer
    pub crit_pct: f64,
    pub hit_pct: f64,
    pub wdps: f64,
    pub miss_rate: f64,
    pub ap_src: String,
    pub conv_src: String,
}

const WH: &str = "https://www.wowhead.com/forever/de/items/";

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}
fn de(x: f64, d: usize) -> String {
    format!("{:.*}", d, x).replace('.', ",")
}

#[allow(dead_code)]
/// Wertungspunkte je 1 % (TBC-Formel: Stufe 60 = 14 Krit / 10 Treffer, darunter linear)
fn rating_formula(base60: f64, lvl: u32) -> f64 {
    let l = lvl.max(1) as f64;
    let f = if l < 10.0 {
        2.0 / 52.0
    } else if l <= 60.0 {
        (l - 8.0) / 52.0
    } else {
        82.0 / (262.0 - 3.0 * l.min(70.0))
    };
    base60 * f
}

fn class_id(c: &str) -> Option<u32> {
    Some(match c {
        "WARRIOR" => 1,
        "PALADIN" => 2,
        "HUNTER" => 3,
        "ROGUE" => 4,
        "PRIEST" => 5,
        "SHAMAN" => 7,
        "MAGE" => 8,
        "WARLOCK" => 9,
        "DRUID" => 11,
        _ => return None,
    })
}

fn armor_type(c: &str, lvl: u32) -> (&'static str, &'static str) {
    match c {
        "DRUID" | "ROGUE" => ("leather", "Leder"),
        "HUNTER" | "SHAMAN" if lvl >= 40 => ("mail", "Kette"),
        "HUNTER" | "SHAMAN" => ("leather", "Leder"),
        "WARRIOR" | "PALADIN" if lvl >= 40 => ("plate", "Platte"),
        "WARRIOR" | "PALADIN" => ("mail", "Kette"),
        "PRIEST" | "MAGE" | "WARLOCK" => ("cloth", "Stoff"),
        _ => ("leather", "Leder"),
    }
}

fn current_info(stands: Option<&Stands>) -> Option<&V> {
    let s = stands?;
    let (_, id, _) = s.timeline.last()?;
    s.info.get(id)
}

/// Funde des Addons zusammenführen: je Platz und Skillung die 8 besten (Quest/Händler/Drop + Hergestelltes)
fn vorschlaege(stands: Option<&Stands>, lvl: Option<u32>) -> V {
    let mut o = V::obj();
    let s = match stands {
        Some(s) => s,
        None => return o,
    };
    let mut all: Vec<V> = Vec::new();
    if let Some(su) = &s.item_suche {
        if let Some(V::Arr(f)) = su.get("funde") {
            all.extend(f.iter().cloned());
        }
        let mut info = V::obj();
        for k in ["lt", "level", "geprueft", "eigeneGewichte", "skillungen", "klasse", "phase"] {
            if let Some(v) = su.get(k) {
                info.set(k, v.clone());
            }
        }
        let alt = match (su.get("level").and_then(|x| x.as_f64()), lvl) {
            (Some(a), Some(b)) => (a as u32) < b,
            _ => false,
        };
        info.set("veraltet", alt.into());
        o.set("suche", info);
    }
    let mut berufe = Vec::new();
    if let Some(V::Obj(b)) = &s.item_berufe {
        for (name, e) in b {
            berufe.push(V::Str(name.clone()));
            if let Some(V::Arr(f)) = e.get("funde") {
                all.extend(f.iter().cloned());
            }
        }
    }
    o.set("berufe", V::Arr(berufe));
    // je Platz die 8 besten für jede Skillung (Feld spez); alte Addon-Daten haben stattdessen plus/plusTank/…
    let mut keys: std::collections::BTreeSet<String> = Default::default();
    for v in &all {
        if let Some(V::Obj(p)) = v.get("spez") {
            keys.extend(p.iter().map(|x| x.0.clone()));
        }
    }
    keys.extend(["plus", "plusTank", "plusHeal", "plusEule"].iter().map(|x| x.to_string()));
    let mut seen = std::collections::HashSet::new();
    let mut list = Vec::new();
    for key in &keys {
        let val = |v: &V| v.get("spez").and_then(|p| p.get(key)).or_else(|| v.get(key)).and_then(|x| x.as_f64()).unwrap_or(0.0);
        all.sort_by(|a, b| val(b).partial_cmp(&val(a)).unwrap());
        let mut per: std::collections::HashMap<String, usize> = Default::default();
        let mut ids_here = std::collections::HashSet::new();
        for v in &all {
            if val(v) <= 0.05 {
                continue;
            }
            let platz = v.get("platz").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let id = v.get("id").and_then(|x| x.as_f64()).unwrap_or(0.0) as u64;
            // Waffen-Paar: erst beide Teile zusammen sind ein Eintrag
            let id2 = v.get("zweit").and_then(|z| z.get("id")).and_then(|x| x.as_f64()).unwrap_or(0.0) as u64;
            let id = (id, id2);
            if !ids_here.insert(id) {
                continue;
            }
            let n = per.entry(platz).or_default();
            if *n >= 8 {
                continue;
            }
            *n += 1;
            if seen.insert(id) {
                list.push(v.clone());
            }
        }
    }
    let plus = |v: &V| v.get("plus").and_then(|x| x.as_f64()).unwrap_or(0.0);
    list.sort_by(|a, b| plus(b).partial_cmp(&plus(a)).unwrap());
    o.set("liste", V::Arr(list));
    o
}

pub fn build(w: &Weights, stands: Option<&Stands>, lvl: Option<u32>, main_res: &str) -> V {
    let info = current_info(stands);
    let class = info.and_then(|i| i.get("class")).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let faction = info.and_then(|i| i.get("faction")).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let st = info.and_then(|i| i.get("stats"));
    let lvl_v = lvl.unwrap_or(1);
    let feral = class == "DRUID" && (main_res == "Energie" || main_res == "Wut");

    // Wertung -> Prozent
    // Forever-Items geben Treffer/Krit in Prozent an ("Verbessert Eure Trefferchance um 1%").
    // Wowhead speichert das als Wertung in 0,1-%-Schritten (5 = 0,5 %). Ein Punkt hier = +0,1 %.
    let _ = st;
    // (Wowhead-ID, Name, DPS je Punkt, Herkunft)
    let mut rows: Vec<(u32, &str, f64, String)> = vec![
        (21, "Beweglichkeit", w.agi, w.conv_src.clone()),
        (20, "Stärke", w.str_, w.conv_src.clone()),
        (77, "Angriffskraft", w.ap, w.ap_src.clone()),
        (96, "Krit (+0,1 %)", w.crit_pct / 10.0, format!("+1 % Krit = +{} DPS", de(w.crit_pct, 2))),
        (
            119,
            "Trefferchance (+0,1 %)",
            w.hit_pct / 10.0,
            format!("+1 % Treffer = +{} DPS; zählt nur solange du verfehlst (jetzt {} %)", de(w.hit_pct, 2), de(w.miss_rate * 100.0, 1)),
        ),
    ];
    if feral {
        rows.push((235, "Wildheitsangriffskraft", w.ap, "wirkt in Tiergestalt wie Angriffskraft".to_string()));
        rows.push((134, "Nahkampf-DPS (Waffe)", 0.0, "in Tiergestalt zählt der Waffenschaden nicht".to_string()));
    } else {
        rows.push((134, "Nahkampf-DPS (Waffe)", w.wdps, "nur automatische Schläge".to_string()));
    }
    rows.push((22, "Ausdauer", 0.0, "kein Schaden, nur mehr Leben".to_string()));
    rows.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());

    // Wowhead nimmt Gewichte je Punkt; Waffen-DPS ist pro 1 DPS, also auch je Punkt.
    let top = rows.iter().filter(|r| r.0 != 134).map(|r| r.2).fold(0.0, f64::max);
    let mut liste = Vec::new();
    let mut wt_ids = Vec::new();
    let mut wt_vals = Vec::new();
    for (id, name, dps, src) in &rows {
        let rel = if top > 0.0 { dps / top * 100.0 } else { 0.0 };
        let stufe = if *dps <= 0.0 {
            "bringt nichts"
        } else if *id == 134 {
            "nur bei Waffen"
        } else if rel >= 60.0 {
            "hoch"
        } else if rel >= 25.0 {
            "mittel"
        } else {
            "niedrig"
        };
        let mut e = V::obj();
        e.set("stat", (*name).into())
            .set("wowheadId", (*id as u64).into())
            .set("dpsJePunkt", (((dps * 1000.0).round()) / 1000.0).into())
            .set("relativ", r2(rel).into())
            .set("stufe", stufe.into())
            .set("quelle", src.as_str().into());
        liste.push(e);
        let wv = if *id == 134 && top > 0.0 { (dps / top * 100.0).round() } else { rel.round() };
        if wv >= 1.0 {
            wt_ids.push(id.to_string());
            wt_vals.push(format!("{}", wv as i64));
        }
    }
    let weights_path = if wt_ids.is_empty() { String::new() } else { format!("/weights:{}/weight-values:{}", wt_ids.join(":"), wt_vals.join(":")) };
    let order: Vec<String> = rows.iter().filter(|r| r.2 > 0.0 && r.0 != 134 && r.0 != 235).map(|r| r.1.to_string()).collect();

    let mut o = V::obj();
    o.set("level", lvl.map(|x| x as u64).into())
        .set("klasse", class.as_str().into())
        .set("fraktion", faction.as_str().into())
        .set("tiergestalt", feral.into())
        .set("reihenfolge", order.join(" > ").into())
        .set("liste", V::Arr(liste))
        .set("gewichteLink", weights_path.as_str().into());
    // DPS je Punkt fürs Addon (Item-Bewertung im Spiel); Krit/Treffer je 1 %
    let mut gw = V::obj();
    gw.set("str", w.str_.into())
        .set("agi", w.agi.into())
        .set("ap", w.ap.into())
        .set("feral", (if feral { w.ap } else { 0.0 }).into())
        .set("kritProzent", w.crit_pct.into())
        .set("trefferProzent", w.hit_pct.into())
        .set("waffenDps", (if feral { 0.0 } else { w.wdps }).into());
    o.set("gewichte", gw);

    // ---------------------------------------------------------------- Bär (Tank) für Druiden
    // Einheit: Ausdauer-Gegenwert (1 Ausdauer = 1). Überleben zuerst, etwas Bedrohung über AP/Treffer.
    if class == "DRUID" {
        let tank: [(&str, &str, f64, &str); 10] = [
            ("sta", "Ausdauer", 1.0, "mehr Leben"),
            ("armor", "Rüstung (Item)", 0.13, "wird in Bärengestalt vervielfacht; 100 Rüstung ≈ 13 Ausdauer"),
            ("dodge", "Ausweichen (+1 %)", 2.2, "weniger Treffer abbekommen"),
            ("def", "Verteidigung", 0.4, "weniger Treffer und Krits gegen dich"),
            ("agi", "Beweglichkeit", 0.3, "Ausweichen + Rüstung"),
            ("trefferProzent", "Trefferchance (+1 %)", 0.6, "Bedrohung: weniger Fehlschläge"),
            ("kritProzent", "Krit (+1 %)", 0.4, "Bedrohung"),
            ("str", "Stärke", 0.08, "Bedrohung (2 AP)"),
            ("ap", "Angriffskraft", 0.04, "Bedrohung"),
            ("feral", "Wildheitsangriffskraft", 0.04, "Bedrohung"),
        ];
        let mut gb = V::obj();
        let mut lb = Vec::new();
        for (k, name, val, src) in tank {
            gb.set(k, val.into());
            let rel = val * 100.0;
            let mut e = V::obj();
            e.set("stat", name.into())
                .set("dpsJePunkt", val.into())
                .set("einheit", "Tank je Punkt (1 = 1 Ausdauer)".into())
                .set("relativ", r2(rel.min(220.0)).into())
                // Rüstung: wenig je Punkt, aber ein Lederteil hat 50–150 davon -> zählt viel
                .set("stufe", (if val >= 0.9 || k == "armor" { "hoch" } else if val >= 0.25 { "mittel" } else { "niedrig" }).into())
                .set("quelle", src.into());
            lb.push(e);
        }
        gb.set("waffenDps", 0.0.into());
        o.set("gewichteBaer", gb)
            .set("listeBaer", V::Arr(lb))
            .set("reihenfolgeBaer", "Ausdauer > Rüstung > Ausweichen > Verteidigung > Beweglichkeit > Treffer".into());
    }

    // ---------------------------------------------------------------- Item-Vorschläge (Links)
    let (armor, armor_name) = armor_type(&class, lvl_v);
    let cid = class_id(&class);
    let side = match faction.as_str() {
        "Alliance" => "/side:1",
        "Horde" => "/side:2",
        _ => "",
    };
    let lo = lvl_v.saturating_sub(4).max(1);
    let gear = info.and_then(|i| i.get("gear"));
    let worn = |slots: &[u32]| -> Vec<V> {
        slots
            .iter()
            .filter_map(|s| gear.and_then(|g| g.get(&s.to_string())))
            .map(|e| {
                let mut x = V::obj();
                x.set("id", e.get("id").and_then(|v| v.as_f64()).map(|v| v as u64).into())
                    .set("name", e.get("name").and_then(|v| v.as_str()).unwrap_or("").into());
                x
            })
            .collect()
    };
    let link = |cat: &str, slot: &str, cls: bool, a: u32, b: u32, filter: &str| -> String {
        let mut u = format!("{}{}/min-req-level:{}/max-req-level:{}{}", WH, cat, a, b, slot);
        if cls {
            if let Some(c) = cid {
                u.push_str(&format!("/class:{}", c));
            }
        }
        u.push_str(side);
        u.push_str(&weights_path);
        if !filter.is_empty() {
            u.push_str("?filter=");
            u.push_str(filter);
        }
        u
    };
    let armor_cat = format!("armor/{}", armor);
    let mut plaetze: Vec<(&str, String, String, bool, Vec<u32>)> = vec![
        ("Kopf", armor_cat.clone(), "/slot:1".into(), false, vec![1]),
        ("Hals", "armor/amulets".into(), String::new(), false, vec![2]),
        ("Schulter", armor_cat.clone(), "/slot:3".into(), false, vec![3]),
        ("Rücken", "armor/cloaks".into(), String::new(), false, vec![15]),
        ("Brust", armor_cat.clone(), "/slot:5".into(), false, vec![5]),
        ("Handgelenke", armor_cat.clone(), "/slot:9".into(), false, vec![9]),
        ("Hände", armor_cat.clone(), "/slot:10".into(), false, vec![10]),
        ("Taille", armor_cat.clone(), "/slot:6".into(), false, vec![6]),
        ("Beine", armor_cat.clone(), "/slot:7".into(), false, vec![7]),
        ("Füße", armor_cat.clone(), "/slot:8".into(), false, vec![8]),
        ("Finger", "armor/rings".into(), String::new(), false, vec![11, 12]),
        ("Schmuck", "armor/trinkets".into(), String::new(), false, vec![13, 14]),
        ("Waffe", "weapons".into(), String::new(), true, vec![16, 17]),
    ];
    match class.as_str() {
        "DRUID" => plaetze.push(("Götze", "armor/idols".into(), String::new(), false, vec![18])),
        "PALADIN" | "SHAMAN" => plaetze.push(("Relikt", "armor/relics".into(), String::new(), false, vec![18])),
        "PRIEST" | "MAGE" | "WARLOCK" => plaetze.push(("Zauberstab", "weapons/wands".into(), String::new(), false, vec![18])),
        _ => plaetze.push(("Distanz", "weapons/ranged".into(), String::new(), true, vec![18])),
    }
    let mut slots_v = Vec::new();
    for (name, cat, slot, cls, ids) in &plaetze {
        let mut e = V::obj();
        e.set("platz", (*name).into())
            .set("angelegt", V::Arr(worn(ids)))
            .set("quest", link(cat, slot, *cls, lo, lvl_v, "128;6;0").into())
            .set("hergestellt", link(cat, slot, *cls, lo, lvl_v, "128;3;0").into())
            .set("alle", link(cat, slot, *cls, lo, lvl_v, "").into())
            .set("bald", link(cat, slot, *cls, lvl_v + 1, lvl_v + 3, "128;6;0").into());
        slots_v.push(e);
    }
    let mut it = V::obj();
    it.set("ruestung", armor_name.into())
        .set("levelVon", (lo as u64).into())
        .set("levelBis", (lvl_v as u64).into())
        .set("plaetze", V::Arr(slots_v))
        .set("alleQuest", link(&armor_cat, "", false, lo, lvl_v, "128;6;0").into())
        .set("alleHergestellt", link(&armor_cat, "", false, lo, lvl_v, "128;3;0").into());
    o.set("items", it);

    let mut hinweise = vec![
        "Die Links öffnen die Forever-Datenbank von Wowhead, schon nach deinen Gewichten sortiert (Spalte „Wertung“). Zuerst Quest-Belohnungen und Hergestelltes für deinen Level.".to_string(),
        "Die Gewichte kommen aus deinen Kämpfen. Wowhead zeigt nur Items, die mindestens einen der gewichteten Werte haben.".to_string(),
    ];
    if class.is_empty() {
        hinweise.push("Klasse noch unbekannt – nach /reload mit dem Addon kennt das Tool Klasse, Fraktion und Ausrüstung.".to_string());
    }
    if lvl.is_none() {
        hinweise.push("Level unbekannt – Addon-Daten fehlen, Links gelten für Level 1.".to_string());
    }
    if feral {
        hinweise.push("Du kämpfst in Tiergestalt: Waffen nach Werten und Wildheitsangriffskraft wählen, nicht nach Waffen-DPS.".to_string());
    }
    o.set("vorschlaege", vorschlaege(stands, lvl));
    // Angelegte Ausrüstung je Platz (Slot-Nummer wie im Spiel) für die Charakterfenster-Ansicht
    let mut eq = Vec::new();
    if let Some(V::Obj(g)) = gear {
        for (slot, e) in g {
            let mut x = V::obj();
            x.set("slot", slot.parse::<u64>().unwrap_or(0).into())
                .set("id", e.get("id").and_then(|v| v.as_f64()).map(|v| v as u64).into())
                .set("name", e.get("name").and_then(|v| v.as_str()).unwrap_or("").into())
                .set("icon", e.get("icon").and_then(|v| v.as_f64()).map(|v| v as u64).into());
            eq.push(x);
        }
    }
    o.set("ausruestung", V::Arr(eq));
    o.set("hinweise", V::Arr(hinweise.into_iter().map(V::Str).collect()));
    o
}
