//! Durchlauf mit nachgebautem (erweitertem) Kampflog: rechnet die Auswertung richtig?
use crate::analyze::Analyzer;
use crate::luasv;
use crate::parse::parse_line;
use crate::report::{self, Limits};
use crate::value::{to_json, to_lua, V};
use std::collections::HashSet;

const ME: &str = "Player-1-0001,\"Heldin-Realm\",0x511,0x0";
const MOB: &str = "Creature-0-1-2-3-4-5,\"Eber\",0x10a48,0x0";
const MOB2: &str = "Creature-0-1-2-3-4-6,\"Wolf\",0x10a48,0x0";

fn adv(ap: u32, lvl: u32) -> String {
    format!("Player-1-0001,0000000000000000,1000,1000,{},0,500,0,3,50,100,0,-8913.23,-120.45,1429,1.5708,{}", ap, lvl)
}
fn dmg(a: u32, school: u32, crit: bool) -> String {
    format!("{},-1,{},0,0,0,{},nil,nil,nil", a, school, if crit { "1" } else { "nil" })
}

fn log() -> Vec<String> {
    let a1 = adv(350, 31);
    let a2 = adv(380, 32);
    let mut v = vec![
        "11/21 20:00:00.000  COMBAT_LOG_VERSION,9,ADVANCED_LOG_ENABLED,1,BUILD_VERSION,1.60.1,PROJECT_ID,11".to_string(),
        // Buff vorher gewirkt -> kein Proc
        format!("11/21 19:59:50.000  SPELL_CAST_SUCCESS,{},{},1126,\"Mal der Wildnis\",0x8,{}", ME, ME, a1),
        format!("11/21 19:59:50.100  SPELL_AURA_APPLIED,{},{},1126,\"Mal der Wildnis\",0x8,BUFF", ME, ME),
        // Kampf 1: Eröffner 1 s vor dem ersten Treffer
        format!("11/21 20:00:00.500  SPELL_CAST_SUCCESS,{},{},1082,\"Klaue\",0x1,{}", ME, MOB, a1),
        format!("11/21 20:00:01.000  SPELL_DAMAGE,{},{},1082,\"Klaue\",0x1,{},{}", ME, MOB, a1, dmg(150, 1, false)),
        format!("11/21 20:00:02.000  SWING_DAMAGE,{},{},{},{}", ME, MOB, a1, dmg(100, 1, false)),
        format!("11/21 20:00:03.000  SWING_DAMAGE,{},{},{},{}", ME, MOB, a1, dmg(120, 1, false)),
        format!("11/21 20:00:03.100  SPELL_DAMAGE,{},{},7712,\"Feuerwaffe\",0x4,{},{}", ME, MOB, a1, dmg(40, 4, false)),
        format!("11/21 20:00:04.000  SWING_MISSED,{},{},DODGE,nil", ME, MOB),
        format!("11/21 20:00:04.500  SPELL_AURA_APPLIED,{},{},20007,\"Heiliger Zorn\",0x2,BUFF", ME, ME),
        format!("11/21 20:00:05.000  SPELL_CAST_SUCCESS,{},{},1082,\"Klaue\",0x1,{}", ME, MOB, a1),
        format!("11/21 20:00:05.000  SPELL_DAMAGE,{},{},1082,\"Klaue\",0x1,{},{}", ME, MOB, a1, dmg(300, 1, true)),
        format!("11/21 20:00:06.000  SWING_DAMAGE,{},{},{},{}", ME, MOB, a1, dmg(200, 1, true)),
        // Waffen-Proc als DoT: 1x aufgetragen, 2 Ticks (körperlich, nie gewirkt)
        format!("11/21 20:00:02.050  SPELL_AURA_APPLIED,{},{},1306816,\"Größerer Stein ins Gesicht\",0x1,DEBUFF", ME, MOB),
        format!("11/21 20:00:04.050  SPELL_PERIODIC_DAMAGE,{},{},1306816,\"Größerer Stein ins Gesicht\",0x1,{},{}", ME, MOB, a1, dmg(14, 1, false)),
        format!("11/21 20:00:06.050  SPELL_PERIODIC_DAMAGE,{},{},1306816,\"Größerer Stein ins Gesicht\",0x1,{},{}", ME, MOB, a1, dmg(14, 1, false)),
        // Mob trifft mich: zählt nicht
        format!("11/21 20:00:06.500  SWING_DAMAGE,{},{},Creature-0-1-2-3-4-5,0000000000000000,500,600,0,0,0,0,1,0,0,0,-8913.23,-120.45,1429,1.5708,30,{}", MOB, ME, dmg(55, 1, false)),
        // Kampf 2 nach 20 s, Stufe 32
        format!("11/21 20:00:30.000  SWING_DAMAGE,{},{},{},{}", ME, MOB2, a2, dmg(130, 1, false)),
        format!("11/21 20:00:32.000  SWING_DAMAGE,{},{},{},{}", ME, MOB2, a2, dmg(130, 1, false)),
    ];
    v.push(String::new());
    v
}

fn run(stands: Option<&report::Stands>) -> V {
    let mut an = Analyzer::default();
    for l in log() {
        if let Some(line) = parse_line(&l, 2026) {
            an.feed(&line);
        }
    }
    an.flush();
    assert_eq!(an.advanced, Some(true));
    report::build(&an, stands, &HashSet::new(), &Limits { fights: 10, abilities: 20, verlauf: 5 }, V::obj())
}

fn num(v: &V, path: &[&str]) -> f64 {
    let mut c = v;
    for p in path {
        c = c.get(p).unwrap_or_else(|| panic!("fehlt: {}", p));
    }
    c.as_f64().unwrap_or_else(|| panic!("keine Zahl: {:?}", path))
}

fn find<'a>(list: &'a V, key: &str, val: &str) -> &'a V {
    match list {
        V::Arr(a) => a.iter().find(|x| x.get(key).and_then(|y| y.as_str()) == Some(val)).unwrap_or_else(|| panic!("{} fehlt", val)),
        _ => panic!("keine Liste"),
    }
}

#[test]
fn auswertung_rechnet() {
    let r = run(None);
    let g = r.get("gesamt").unwrap();
    assert_eq!(num(g, &["kaempfe"]), 2.0);
    // 150+100+120+40+300+200+14+14 + 260
    assert_eq!(num(g, &["schaden"]), 1198.0);
    let fa = g.get("faehigkeiten").unwrap();
    let sw = find(fa, "name", "Nahkampf (automatisch)");
    assert_eq!(num(sw, &["anzahl"]), 5.0);
    assert_eq!(num(sw, &["krits"]), 1.0);
    assert_eq!(num(sw, &["verfehlt"]), 1.0);
    assert_eq!(num(sw, &["min"]), 100.0);
    assert_eq!(num(sw, &["max"]), 200.0);
    assert_eq!(num(sw, &["normalDurchschnitt"]), 120.0); // (100+120+130+130)/4
    assert_eq!(num(sw, &["kritQuote"]), 0.2);
    assert_eq!(num(sw, &["trefferQuote"]), 0.833);
    let kl = find(fa, "name", "Klaue");
    assert_eq!(num(kl, &["zauber"]), 2.0);
    assert_eq!(num(kl, &["proZauber"]), 225.0);
    assert_eq!(kl.get("art").unwrap().as_str(), Some("faehigkeit"));
    let fw = find(fa, "name", "Feuerwaffe");
    assert_eq!(fw.get("art").unwrap().as_str(), Some("proc"));

    // Procs: Feuerwaffe 1x, Heiliger Zorn 1x, Mal der Wildnis nicht
    let pr = g.get("procs").unwrap();
    let p1 = find(pr, "name", "Feuerwaffe");
    assert_eq!(num(p1, &["anzahl"]), 1.0);
    // Nahkampftreffer: 5 Schläge + 2 Klauen
    assert_eq!(num(g, &["nahkampfTreffer"]), 7.0);
    assert_eq!(num(p1, &["proTreffer"]), 0.143);
    find(pr, "name", "Heiliger Zorn");
    let st = find(pr, "name", "Größerer Stein ins Gesicht");
    assert_eq!(num(st, &["anzahl"]), 1.0); // 1 Auslösung, nicht 2 Ticks
    assert_eq!(num(st, &["treffer"]), 2.0);
    assert_eq!(num(st, &["schaden"]), 28.0);
    assert_eq!(num(st, &["durchschnitt"]), 28.0);
    if let V::Arr(a) = pr {
        assert!(a.iter().all(|x| x.get("name").and_then(|y| y.as_str()) != Some("Mal der Wildnis")));
    }

    // Kampf 1: Eröffner zählt, Dauer 20:00:00.5 .. 20:00:06 = 5,5 s
    let k = r.get("kaempfe").unwrap();
    if let V::Arr(a) = k {
        assert_eq!(a.len(), 2);
        let k1 = &a[1];
        assert_eq!(num(k1, &["dauer"]), 5.5);
        assert_eq!(num(k1, &["schaden"]), 938.0);
        assert_eq!(num(k1, &["gegenstandsstufe"]), 31.0);
        assert!(matches!(k1.get("level"), Some(V::Null)));
        assert_eq!(num(k1, &["angriffskraft"]), 350.0);
        assert_eq!(k1.get("stand").unwrap().as_str(), Some("iL31-AP350"));
        assert_eq!(num(&a[0], &["gegenstandsstufe"]), 32.0);
    } else {
        panic!()
    }
    // ohne Addon-Daten keine Charakterstufe -> keine Gruppierung je Level
    assert!(matches!(r.get("jeLevel"), Some(V::Obj(l)) if l.is_empty()));
    // JSON und Lua lassen sich schreiben
    assert!(to_json(&r, true).contains("\"jeStand\""));
    assert!(to_lua(&r).starts_with('{'));
}

#[test]
fn staende_aus_addon() {
    let sv = r#"WieDollHautDB = {
["formatVersion"] = 1,
["chars"] = {
["Heldin-CAMWOW EU5 Realm 1 PvE"] = {
["stands"] = {
["S1"] = { ["id"] = "S1", ["label"] = "Lv31 vor Gewichtsstein", ["stats"] = { ["level"] = 42, ["strength"] = 50, ["agility"] = 80, ["attackPower"] = 1230, ["weaponDps"] = 54.1, }, ["gear"] = { ["16"] = { ["slot"] = "Waffenhand", ["id"] = 271766, ["name"] = "Wuchthammer", }, }, },
["S2"] = { ["id"] = "S2", ["class"] = "DRUID", ["label"] = "Lv31 mit Gewichtsstein", ["stats"] = { ["level"] = 43, ["strength"] = 50, ["agility"] = 90, ["attackPower"] = 1240, ["weaponDps"] = 56.1, }, ["gear"] = { ["16"] = { ["slot"] = "Waffenhand", ["id"] = 279480, ["name"] = "Größerer Stein auf größerem Stock", }, }, },
},
["timeline"] = {
{ ["lt"] = "20261121195900", ["id"] = "S1", ["level"] = 42, },
{ ["lt"] = "20261121200020", ["id"] = "S2", ["level"] = 43, },
},
["itemSuche"] = { ["lt"] = "20261121200500", ["level"] = 42, ["geprueft"] = 120, ["funde"] = {
{ ["id"] = 11193, ["name"] = "Lohenwindbrustplatte", ["platz"] = "Brust", ["plus"] = 3.2, ["quelle"] = "Quest", ["text"] = "Ein Auftrag", ["gebiet"] = "Ödland", },
{ ["id"] = 1, ["name"] = "A", ["platz"] = "Finger", ["plus"] = 1.0, ["quelle"] = "Drop", },
{ ["id"] = 2, ["name"] = "B", ["platz"] = "Finger", ["plus"] = 0.9, ["quelle"] = "Drop", },
{ ["id"] = 3, ["name"] = "C", ["platz"] = "Finger", ["plus"] = 0.8, ["quelle"] = "Drop", },
{ ["id"] = 4, ["name"] = "D", ["platz"] = "Finger", ["plus"] = 0.7, ["quelle"] = "Drop", },
{ ["id"] = 6, ["name"] = "Bärenkappe", ["platz"] = "Kopf", ["plus"] = -0.4, ["plusTank"] = 9.5, ["quelle"] = "Drop", },
}, },
["verzauberungen"] = { ["10"] = 0, ["16"] = 1900, },
["itemBerufe"] = { ["Lederverarbeitung"] = { ["funde"] = { { ["id"] = 5, ["name"] = "Wildlederhelm", ["platz"] = "Kopf", ["plus"] = 5.5, ["quelle"] = "Hergestellt", ["text"] = "Lederverarbeitung", }, }, }, },
["buffTimeline"] = {
{ ["lt"] = "20261121195800", ["buffs"] = { { ["id"] = 1126, ["name"] = "Mal der Wildnis", ["dauer"] = 1800, }, { ["id"] = 774, ["name"] = "Verjüngung", ["dauer"] = 12, }, }, },
},
},
},
}"#;
    let parsed = luasv::parse(sv).unwrap();
    let mut st = report::stands_from_sv(&parsed[0].1, Some("Heldin-Realm"), None, None).unwrap();
    st.preise.insert(9187, 4250.0);
    let r = run(Some(&st));
    // Verbrauchsgüter: Preis aus „Was letzte Preis?“, Quelle; Verzauberungen: unverzauberte Hände
    let b0 = r.get("berater").unwrap();
    let gb = find(b0.get("lagerfeuer").unwrap().get("optionen").unwrap(), "name", "Elixier der großen Beweglichkeit");
    assert_eq!(num(gb, &["preis"]), 4250.0);
    assert_eq!(gb.get("quelle").unwrap().as_str(), Some("Alchemie / AH"));
    let vz = b0.get("verzauberungen").unwrap();
    let vt = match vz.get("tipps").unwrap() { V::Arr(a) => a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect::<Vec<_>>(), _ => panic!() };
    assert!(vt.iter().any(|t| t.starts_with("Hände ist nicht verzaubert")), "{:?}", vt);
    assert!(!vt.iter().any(|t| t.starts_with("Waffe ist nicht")), "{:?}", vt);
    // Buff-Berater-Bausteine: Klassenbuffs mit DPS, Segen der Könige mit Marke „Werte %“
    let bb = b0.get("buffBerater").unwrap();
    let bo = match bb.get("optionen").unwrap() { V::Arr(a) => a.clone(), _ => panic!() };
    let kings = bo.iter().find(|x| x.get("name").and_then(|n| n.as_str()) == Some("Segen der Könige")).unwrap();
    assert_eq!(kings.get("tag").unwrap().as_str(), Some("Werte %"));
    assert!(num(kings, &["dps"]) > 0.0);
    assert!(bo.iter().any(|x| x.get("klasse").and_then(|k| k.as_str()) == Some("WARRIOR") && num(x, &["dps"]) > 0.0));
    assert!(bo.iter().any(|x| x.get("art").and_then(|k| k.as_str()) == Some("verbrauch")));
    assert!(matches!(b0.get("tippsInfo"), Some(V::Arr(_))));
    // Kombi: Maximum zuerst, je Gruppe höchstens ein Teil
    let kb = match b0.get("kombis").unwrap().get("liste").unwrap() { V::Arr(a) => a.clone(), _ => panic!() };
    assert_eq!(kb[0].get("art").unwrap().as_str(), Some("Maximum"));
    for k in &kb {
        let gs: Vec<String> = match k.get("teile").unwrap() { V::Arr(t) => t.iter().map(|x| x.get("gruppe").unwrap().as_str().unwrap().to_string()).collect(), _ => panic!() };
        let mut u = gs.clone();
        u.sort();
        u.dedup();
        assert_eq!(u.len(), gs.len(), "{:?}", gs);
    }
    let js = r.get("jeStand").unwrap();
    assert_eq!(num(js, &["S1", "schaden"]), 938.0);
    // Zonen-Besuche: alle Kämpfe des Testlogs in einem Besuch, mit Detailauswertung
    let bs = match r.get("besuche").unwrap() { V::Arr(a) => a.clone(), _ => panic!() };
    assert_eq!(bs.len(), 1);
    let id = bs[0].get("id").unwrap().as_str().unwrap().to_string();
    assert_eq!(num(r.get("jeBesuch").unwrap(), &[id.as_str(), "kaempfe"]), num(r.get("gesamt").unwrap(), &["kaempfe"]));
    assert_eq!(num(js, &["S2", "schaden"]), 260.0);
    assert_eq!(js.get("S2").unwrap().get("label").unwrap().as_str(), Some("Lv31 mit Gewichtsstein"));
    assert_eq!(num(js, &["S2", "stand", "stats", "weaponDps"]), 56.1);
    // Charakterstufe aus der Addon-Zeitleiste
    assert_eq!(num(r.get("jeLevel").unwrap(), &["42", "schaden"]), 938.0);
    assert_eq!(num(r.get("jeLevel").unwrap(), &["43", "dps"]), 130.0); // 260 / 2 s

    // Level -> Level
    let lv = match r.get("levelVergleich").unwrap() {
        V::Arr(a) => a.clone(),
        _ => panic!(),
    };
    assert_eq!(lv.len(), 1);
    assert_eq!(num(&lv[0], &["von"]), 42.0);
    assert_eq!(num(&lv[0], &["nach"]), 43.0);
    let w = find(lv[0].get("werte").unwrap(), "stat", "Beweglichkeit");
    assert_eq!(num(w, &["delta"]), 10.0);

    // Ausrüstungswechsel
    let we = match r.get("wechsel").unwrap() {
        V::Arr(a) => a.clone(),
        _ => panic!(),
    };
    assert_eq!(we.len(), 1);
    match we[0].get("aenderungen").unwrap() {
        V::Arr(a) => assert_eq!(a[0].as_str(), Some("Waffenhand: Wuchthammer → Größerer Stein auf größerem Stock")),
        _ => panic!(),
    }
    // vorher: Kampf 1 (938 / 5,5 s), nachher: Kampf 2 (260 / 2 s)
    assert_eq!(num(&we[0], &["dpsVorher"]), 169.0); // 938 / 5,55 s
    assert_eq!(num(&we[0], &["dpsNachher"]), 130.0);
    // Umrechnung aus den Ständen: +10 Bew. -> +10 AP => 1 AP pro Bew. (gemessen)
    let b = r.get("berater").unwrap();
    let agi = find(b.get("statGewichte").unwrap(), "stat", "Beweglichkeit");
    assert!(agi.get("quelle").unwrap().as_str().unwrap().contains("aus deinen Stat-Ständen"));

    // Buffs: Mal der Wildnis aus der Addon-Aufnahme (im Log nur gewirkt, nie aufgetragen) -> in beiden Kämpfen aktiv
    let bl = r.get("buffs").unwrap().get("liste").unwrap();
    let motw = find(bl, "name", "Mal der Wildnis");
    assert_eq!(num(motw, &["laufzeit"]), 1.0);
    assert_eq!(num(motw, &["beiKampfbeginn"]), 2.0);
    assert!(matches!(motw.get("lang"), Some(V::Bool(true))));
    // Verjüngung (12 s) lief im Log nie: gilt als aktiv, weil kein Ende gemeldet wurde; aber kein langer Buff
    assert!(matches!(find(bl, "name", "Verjüngung").get("lang"), Some(V::Bool(false))));
    assert!(matches!(r.get("buffs").unwrap().get("addonMomentaufnahmen"), Some(V::Bool(true))));

    // Lagerfeuer: nach Level 43 gefiltert, aus Stat-Gewichten gerechnet
    let lf = b.get("lagerfeuer").unwrap();
    assert_eq!(num(lf, &["level"]), 43.0);
    let opts = lf.get("optionen").unwrap();
    assert!(matches!(find(opts, "name", "Elixier der Mungo").get("passtZumLevel"), Some(V::Bool(false))));
    assert!(matches!(find(opts, "name", "Gegrillter Tintenfisch").get("passtZumLevel"), Some(V::Bool(true))));
    assert!(num(find(opts, "name", "Elixier der großen Beweglichkeit"), &["dpsPlus"]) > 0.0);
    assert!(matches!(find(opts, "name", "Mal der Wildnis (eigen)").get("gesehen"), Some(V::Bool(true))));

    // Stat-Priorität und Item-Links
    let sp = b.get("statPrio").unwrap();
    assert_eq!(num(sp, &["level"]), 43.0);
    let l = sp.get("liste").unwrap();
    let ap = find(l, "stat", "Angriffskraft");
    assert!(num(ap, &["dpsJePunkt"]) > 0.0);
    // Krit je Punkt = 0,1 % (Wowhead-Einheit)
    let cr = find(l, "stat", "Krit (+0,1 %)");
    let crit_pct = num(find(b.get("statGewichte").unwrap(), "stat", "Krit"), &["dpsPlus"]);
    assert!((num(cr, &["dpsJePunkt"]) - crit_pct / 10.0).abs() < 0.002);
    assert!((num(sp, &["gewichte", "kritProzent"]) - crit_pct).abs() < 0.002);
    // Druide: Bär-Gewichte (Tank) zusätzlich
    assert_eq!(num(sp, &["gewichteBaer", "sta"]), 1.0);
    assert!(num(sp, &["gewichteBaer", "armor"]) > 0.0);
    assert!(sp.get("reihenfolgeBaer").and_then(|x| x.as_str()).unwrap().starts_with("Ausdauer"));
    let it = sp.get("items").unwrap();
    assert_eq!(num(it, &["levelVon"]), 39.0);
    let pl = it.get("plaetze").unwrap();
    let kopf = find(pl, "platz", "Kopf");
    let q = kopf.get("quest").unwrap().as_str().unwrap();
    assert!(q.starts_with("https://www.wowhead.com/forever/de/items/"), "{}", q);
    assert!(q.contains("/min-req-level:39/max-req-level:43/slot:1") && q.contains("/weights:") && q.ends_with("?filter=128;6;0"), "{}", q);
    assert!(kopf.get("hergestellt").unwrap().as_str().unwrap().ends_with("?filter=128;3;0"));
    // Item-Funde des Addons: sortiert, je Platz höchstens 8, Suche älter als aktueller Level
    let vs = sp.get("vorschlaege").unwrap();
    let vl = match vs.get("liste").unwrap() { V::Arr(a) => a.clone(), _ => panic!() };
    assert_eq!(vl.len(), 7); // inkl. reinem Tank-Upgrade
    assert!(vl.iter().any(|v| v.get("name").and_then(|x| x.as_str()) == Some("Bärenkappe")));
    let eq = match sp.get("ausruestung").unwrap() { V::Arr(a) => a.clone(), _ => panic!() };
    assert_eq!(num(&eq[0], &["slot"]), 16.0);
    assert_eq!(vl[0].get("name").unwrap().as_str(), Some("Wildlederhelm"));
    assert_eq!(vl[1].get("gebiet").unwrap().as_str(), Some("Ödland"));
    assert!(matches!(vs.get("suche").unwrap().get("veraltet"), Some(V::Bool(true))));
}

// ---------------------------------------------------------------- Berater + Gruppe im neuen Logformat (Version 22)
const ME22: &str = "Player-6855-0000AAA1,\"Heldin-Lox-Normal-EU\",0x511,0x80000000";
const MOB22: &str = "Creature-0-7084-1-68476-7856-0000018B6E,\"Seeräuber\",0x10a48,0x80000000";
const PARTY22: &str = "Player-6855-00AAAAAA,\"Freund-Lox-Normal-EU\",0x512,0x80000000";

fn adv22(guid: &str, ptype: &str, cost: &str) -> String {
    format!("{},0000000000000000,2198,2339,1230,0,1372,0,0,0,{},50,100,{},-7983.40,-5133.39,1446,5.5146,35", guid, ptype, cost)
}
fn mobadv() -> String {
    "Creature-0-7084-1-68476-7856-0000018B6E,0000000000000000,2623,2780,176,0,2179,0,0,0,1,0,0,0,-7982.76,-5133.95,1446,5.5165,44".into()
}
fn d22(a: u32, base: u32, crit: bool) -> String {
    format!("{},{},-1,1,0,0,0,{},nil,nil,ST", a, base, if crit { "1" } else { "nil" })
}

#[test]
fn berater_und_gruppe() {
    let me = "Player-6855-0000AAA1";
    let t = |s: &str| format!("11/21/2026 20:00:{}  ", s);
    let lines = vec![
        "11/21/2026 20:00:00.0000  COMBAT_LOG_VERSION,22,ADVANCED_LOG_ENABLED,1,BUILD_VERSION,1.60.1,PROJECT_ID,18".to_string(),
        // Klaue 45 Energie
        format!("{}SPELL_CAST_SUCCESS,{},{},5201,\"Klaue\",0x1,{}", t("01.0000"), ME22, MOB22, adv22(me, "3", "45")),
        format!("{}SPELL_DAMAGE,{},{},5201,\"Klaue\",0x1,{},{}", t("01.0000"), ME22, MOB22, mobadv(), d22(150, 200, false)),
        // Krallenhieb 40, DoT 2 Ticks
        format!("{}SPELL_CAST_SUCCESS,{},{},1823,\"Krallenhieb\",0x1,{}", t("02.0000"), ME22, MOB22, adv22(me, "3", "40")),
        format!("{}SPELL_DAMAGE,{},{},1823,\"Krallenhieb\",0x1,{},{}", t("02.0000"), ME22, MOB22, mobadv(), d22(100, 120, false)),
        format!("{}SPELL_AURA_APPLIED,{},{},1823,\"Krallenhieb\",0x1,DEBUFF", t("02.0000"), ME22, MOB22),
        format!("{}SPELL_PERIODIC_DAMAGE,{},{},1823,\"Krallenhieb\",0x1,{},{}", t("05.0000"), ME22, MOB22, mobadv(), d22(30, 30, false)),
        format!("{}SPELL_PERIODIC_DAMAGE,{},{},1823,\"Krallenhieb\",0x1,{},{}", t("08.0000"), ME22, MOB22, mobadv(), d22(30, 30, false)),
        // Gruppenmitglied haut mit
        format!("{}SWING_DAMAGE,{},{},{},{}", t("08.5000"), PARTY22, MOB22, adv22("Player-6855-00AAAAAA", "1", "0"), "77,90,-1,1,0,0,0,nil,nil,nil"),
        // Buff von einem Gruppenmitglied: 08.6 bis 12.6 (4 s)
        format!("{}SPELL_AURA_APPLIED,{},{},19740,\"Segen der Macht\",0x2,BUFF", t("08.6000"), PARTY22, ME22),
        format!("{}SPELL_AURA_REMOVED,{},{},19740,\"Segen der Macht\",0x2,BUFF", t("12.6000"), PARTY22, ME22),
        // Buff, der schon vor dem Log lief und im Kampf endet (Beginn unbekannt -> ab Kampfbeginn)
        format!("{}SPELL_AURA_REMOVED,{},{},8914,\"Dornen\",0x8,BUFF", t("06.0000"), ME22, ME22),
        // Krallenhieb erneut (Auffrischung), 1 Tick
        format!("{}SPELL_CAST_SUCCESS,{},{},1823,\"Krallenhieb\",0x1,{}", t("09.0000"), ME22, MOB22, adv22(me, "3", "40")),
        format!("{}SPELL_DAMAGE,{},{},1823,\"Krallenhieb\",0x1,{},{}", t("09.0000"), ME22, MOB22, mobadv(), d22(100, 120, false)),
        format!("{}SPELL_AURA_REFRESH,{},{},1823,\"Krallenhieb\",0x1,DEBUFF", t("09.0000"), ME22, MOB22),
        format!("{}SPELL_PERIODIC_DAMAGE,{},{},1823,\"Krallenhieb\",0x1,{},{}", t("12.0000"), ME22, MOB22, mobadv(), d22(30, 30, false)),
        // Klaue gratis (Freizaubern)
        format!("{}SPELL_CAST_SUCCESS,{},{},5201,\"Klaue\",0x1,{}", t("13.0000"), ME22, MOB22, adv22(me, "3", "0")),
        format!("{}SPELL_DAMAGE,{},{},5201,\"Klaue\",0x1,{},{}", t("13.0000"), ME22, MOB22, mobadv(), d22(300, 400, true)),
        // Zerfetzen mit 1 CP: 1 Tick 100
        format!("{}SPELL_CAST_SUCCESS,{},{},9493,\"Zerfetzen\",0x1,{}", t("14.0000"), ME22, MOB22, adv22(me, "3|4", "30|1")),
        format!("{}SPELL_PERIODIC_DAMAGE,{},{},9493,\"Zerfetzen\",0x1,{},{}", t("16.0000"), ME22, MOB22, mobadv(), d22(100, 100, false)),
        // Zerfetzen mit 5 CP: 2 Ticks je 100
        format!("{}SPELL_CAST_SUCCESS,{},{},9493,\"Zerfetzen\",0x1,{}", t("17.0000"), ME22, MOB22, adv22(me, "3|4", "30|5")),
        format!("{}SPELL_PERIODIC_DAMAGE,{},{},9493,\"Zerfetzen\",0x1,{},{}", t("19.0000"), ME22, MOB22, mobadv(), d22(100, 100, false)),
        format!("{}SPELL_PERIODIC_DAMAGE,{},{},9493,\"Zerfetzen\",0x1,{},{}", t("21.0000"), ME22, MOB22, mobadv(), d22(100, 100, false)),
    ];
    let mut an = Analyzer::default();
    for l in &lines {
        an.feed(&parse_line(l, 2026).expect(l));
    }
    an.flush();
    assert_eq!(an.fights.len(), 1);
    let r = report::build(&an, None, &HashSet::new(), &Limits { fights: 10, abilities: 20, verlauf: 5 }, V::obj());
    let b = r.get("berater").unwrap();
    assert_eq!(b.get("hauptRessource").unwrap().as_str(), Some("Energie"));
    let pr = b.get("prioritaet").unwrap();
    let kl = find(pr, "name", "Klaue");
    assert_eq!(num(kl, &["kosten"]), 45.0); // gratis-Wirkung nicht im Schnitt
    assert_eq!(num(kl, &["gratis"]), 1.0);
    assert_eq!(num(kl, &["schadenProZauber"]), 225.0); // (150 + 300) / 2
    let kh = find(pr, "name", "Krallenhieb");
    assert_eq!(num(kh, &["schadenProZauber"]), 145.0); // (100+30+30+100+30) / 2
    assert_eq!(num(kh, &["schadenProEnergie"]), 3.63);
    let dot = find(b.get("dots").unwrap(), "name", "Krallenhieb");
    assert_eq!(num(dot, &["auftragungen"]), 2.0);
    assert_eq!(num(dot, &["auffrischungen"]), 1.0);
    let fin = find(b.get("finisher").unwrap(), "name", "Zerfetzen");
    let rows = match fin.get("jePunkte").unwrap() {
        V::Arr(a) => a.clone(),
        _ => panic!(),
    };
    assert_eq!(num(&rows[0], &["comboPunkte"]), 1.0);
    assert_eq!(num(&rows[0], &["schadenProZauber"]), 100.0);
    assert_eq!(num(&rows[1], &["comboPunkte"]), 5.0);
    assert_eq!(num(&rows[1], &["schadenProPunkt"]), 40.0); // 200 / 5
    // Gruppe: ich + Freund
    let g = r.get("gesamt").unwrap().get("gruppe").unwrap();
    let fr = find(g, "name", "Freund-Lox-Normal-EU");
    assert_eq!(num(fr, &["schaden"]), 77.0);
    let du = find(g, "name", "Du");
    assert_eq!(num(du, &["schaden"]), 1040.0); // 450 + 290 + 300
    // Gruppe abschaltbar
    let mut an2 = Analyzer::default();
    an2.group_enabled = false;
    for l in &lines {
        an2.feed(&parse_line(l, 2026).unwrap());
    }
    an2.flush();
    let r2 = report::build(&an2, None, &HashSet::new(), &Limits { fights: 10, abilities: 20, verlauf: 5 }, V::obj());
    assert!(r2.get("gesamt").unwrap().get("gruppe").is_none());
    // Buffs aus dem Log
    let bl = r.get("buffs").unwrap().get("liste").unwrap();
    let sdm = find(bl, "name", "Segen der Macht");
    assert_eq!(sdm.get("art").unwrap().as_str(), Some("fremd"));
    assert_eq!(sdm.get("von").unwrap().as_str(), Some("Freund"));
    let dur = num(r.get("gesamt").unwrap(), &["dauer"]); // 01.0 .. 21.0 = 20 s
    assert_eq!(dur, 20.0);
    assert_eq!(num(sdm, &["laufzeit"]), 0.2); // 4 / 20
    let dn = find(bl, "name", "Dornen");
    assert_eq!(num(dn, &["laufzeit"]), 0.25); // 01.0 .. 06.0 = 5 / 20
    assert_eq!(num(dn, &["beiKampfbeginn"]), 1.0);
    // Tipps vorhanden
    match b.get("tipps").unwrap() {
        V::Arr(a) => assert!(!a.is_empty()),
        _ => panic!(),
    }
}

#[test]
fn elite_und_boss_verlauf() {
    let me = "Player-6855-0000AAA1";
    let t = |s: &str| format!("11/21/2026 21:00:{}  ", s);
    // Elite: Gegner hat 3x so viel Leben wie ich (2339)
    let elite = "Creature-0-7084-1-68476-7856-0000018B6E,0000000000000000,6000,7000,176,0,2179,0,0,0,1,0,0,0,-7982.76,-5133.95,1446,5.5165,44";
    let lines = vec![
        "11/21/2026 21:00:00.0000  COMBAT_LOG_VERSION,22,ADVANCED_LOG_ENABLED,1,BUILD_VERSION,1.60.1,PROJECT_ID,18".to_string(),
        "11/21/2026 21:00:00.5000  ZONE_CHANGE,36,\"Die Todesminen\",1".to_string(),
        // Kampf 1: normaler Gegner (mobadv: 2780 HP ~ wie ich)
        format!("{}SPELL_CAST_SUCCESS,{},{},5201,\"Klaue\",0x1,{}", t("01.0000"), ME22, MOB22, adv22(me, "3", "45")),
        format!("{}SPELL_DAMAGE,{},{},5201,\"Klaue\",0x1,{},{}", t("01.0000"), ME22, MOB22, mobadv(), d22(150, 200, false)),
        // Kampf 2: Bossbegegnung
        "11/21/2026 21:00:20.0000  ENCOUNTER_START,1144,\"Vanessa van Cleef\",1,5,36".to_string(),
        format!("{}SPELL_CAST_SUCCESS,{},{},5201,\"Klaue\",0x1,{}", t("21.0000"), ME22, MOB22, adv22(me, "3", "45")),
        format!("{}SPELL_DAMAGE,{},{},5201,\"Klaue\",0x1,{},{}", t("21.0000"), ME22, MOB22, elite, d22(150, 200, false)),
        format!("{}SPELL_AURA_APPLIED,{},{},16870,\"Freizaubern\",0x1,BUFF", t("22.0000"), ME22, ME22),
        format!("{}SPELL_DAMAGE,{},{},5201,\"Klaue\",0x1,{},{}", t("23.0000"), ME22, MOB22, elite, d22(400, 500, true)),
        // 15 s Pause (Phase) – während der Begegnung kein neuer Kampf
        format!("{}SPELL_DAMAGE,{},{},5201,\"Klaue\",0x1,{},{}", t("38.0000"), ME22, MOB22, elite, d22(100, 120, false)),
        format!("{}UNIT_DIED,0000000000000000,nil,0x80000000,0x80000000,Creature-0-7084-1-68476-7856-0000018B6E,\"Seeräuber\",0x10a48,0x80000000,0", t("38.5000")),
        "11/21/2026 21:00:39.0000  ENCOUNTER_END,1144,\"Vanessa van Cleef\",1,5,1,18000".to_string(),
    ];
    let mut an = Analyzer::default();
    for l in &lines {
        if let Some(line) = parse_line(l, 2026) {
            an.feed(&line);
        }
    }
    an.flush();
    assert_eq!(an.fights.len(), 2, "Bosskampf darf nicht durch die Pause zerfallen");
    let r = report::build(&an, None, &HashSet::new(), &Limits { fights: 10, abilities: 20, verlauf: 5 }, V::obj());
    let k = match r.get("kaempfe") {
        Some(V::Arr(a)) => a.clone(),
        _ => panic!("kaempfe fehlt"),
    };
    assert_eq!(k[1].get("elite"), Some(&V::Bool(false)));
    assert_eq!(k[0].get("elite"), Some(&V::Bool(true)));
    assert_eq!(k[0].get("boss").and_then(|x| x.as_str()), Some("Vanessa van Cleef"));
    assert_eq!(k[0].get("zone").and_then(|x| x.as_str()), Some("Die Todesminen"));
    let el = match r.get("eliteKaempfe") {
        Some(V::Arr(a)) => a.clone(),
        _ => panic!("eliteKaempfe fehlt"),
    };
    assert_eq!(el.len(), 1);
    let vl = el[0].get("verlauf").unwrap();
    let ich = match vl.get("ich") {
        Some(V::Arr(a)) => a.iter().map(|x| x.as_f64().unwrap()).collect::<Vec<_>>(),
        _ => panic!("ich fehlt"),
    };
    assert_eq!(ich.iter().sum::<f64>(), 650.0);
    // die Zeit läuft ab ENCOUNTER_START (1 s vor dem ersten Treffer) bis ENCOUNTER_END
    assert_eq!(ich[1], 150.0);
    assert_eq!(ich[3], 400.0);
    assert_eq!(ich[18], 100.0);
    assert_eq!(num(&k[0], &["dauer"]), 19.0);
    assert_eq!(k[0].get("raid"), Some(&V::Bool(false)), "5er-Dungeon ist kein Raid");
    assert_eq!(k[0].get("sieg"), Some(&V::Bool(true)));
    let hp = num(vl, &["gegner", "maxHp"]);
    assert_eq!(hp, 7000.0);
    let marken = vl.get("marken").unwrap();
    find(marken, "art", "proc");
    find(marken, "art", "krit");
    find(marken, "art", "tod");
    find(marken, "art", "bossEnde");
    // Sync-Version (ohne Verlauf) bleibt schlank
    let s = report::build(&an, None, &HashSet::new(), &Limits { fights: 10, abilities: 20, verlauf: 0 }, V::obj());
    assert!(s.get("eliteKaempfe").is_none());
    assert!(s.get("letzterKampf").unwrap().get("verlauf").is_none());
}

// ---------------------------------------------------------------- Mehrere Charaktere (Twinks) in einem Log
#[test]
fn twinks_getrennt() {
    use crate::analyze::Multi;
    let twink = "Player-6855-00BBBBBB,\"Twinki-Lox-Normal-EU\",0x511,0x80000000";
    let t = |s: &str| format!("11/21/2026 22:{}  ", s);
    let lines = vec![
        format!("{}COMBAT_LOG_VERSION,22,ADVANCED_LOG_ENABLED,1,BUILD_VERSION,1.16.0,PROJECT_ID,16", t("00:00.000")),
        format!("{}SPELL_DAMAGE,{},{},5201,\"Klaue\",0x1,{},{}", t("00:01.000"), ME22, MOB22, mobadv(), d22(100, 100, false)),
        format!("{}SPELL_DAMAGE,{},{},5201,\"Klaue\",0x1,{},{}", t("00:02.000"), ME22, MOB22, mobadv(), d22(100, 100, false)),
        // Umloggen auf den Twink
        format!("{}COMBAT_LOG_VERSION,22,ADVANCED_LOG_ENABLED,1,BUILD_VERSION,1.16.0,PROJECT_ID,16", t("05:00.000")),
        format!("{}SPELL_DAMAGE,{},{},133,\"Feuerball\",0x4,{},{}", t("05:01.000"), twink, MOB22, mobadv(), d22(300, 300, false)),
        // Gegner trifft den Twink: gehört zum Twink
        format!("{}SWING_DAMAGE,{},{},{},{}", t("05:02.000"), MOB22, twink, mobadv(), d22(20, 20, false)),
        format!("{}SPELL_DAMAGE,{},{},133,\"Feuerball\",0x4,{},{}", t("05:03.000"), twink, MOB22, mobadv(), d22(300, 300, false)),
        // zurück zum Hauptcharakter, neuer Kampf
        format!("{}SPELL_DAMAGE,{},{},5201,\"Klaue\",0x1,{},{}", t("10:01.000"), ME22, MOB22, mobadv(), d22(50, 50, false)),
    ];
    let mut m = Multi::new(true);
    for l in &lines {
        m.feed(&parse_line(l, 2026).expect(l));
    }
    m.flush();
    assert_eq!(m.chars.len(), 2);
    let main = m.active().unwrap();
    assert_eq!(main.me_name.as_deref(), Some("Heldin-Lox-Normal-EU"));
    assert_eq!(main.fights.len(), 2);
    let tw = m.chars.iter().find(|a| a.me_name.as_deref() == Some("Twinki-Lox-Normal-EU")).unwrap();
    assert_eq!(tw.fights.len(), 1);
    assert!(tw.advanced == Some(true), "Kopfzeile auch für den Twink");
    let r = report::build(tw, None, &HashSet::new(), &Limits { fights: 10, abilities: 20, verlauf: 5 }, V::obj());
    assert_eq!(num(r.get("gesamt").unwrap(), &["schaden"]), 600.0);
    let rm = report::build(main, None, &HashSet::new(), &Limits { fights: 10, abilities: 20, verlauf: 5 }, V::obj());
    assert_eq!(num(rm.get("gesamt").unwrap(), &["schaden"]), 250.0);
}

#[test]
fn arsenal_seite() {
    use crate::arsenal::{parse_profile, profile_url};
    assert_eq!(profile_url("Heldin-Lox-Normal-EU").as_deref(), Some("https://worldofwarcraft.blizzard.com/de-de/forever/eu/armory/character/heldin-lox"));
    let html = r#"x"averageItemLevel":35,"class":{"id":11,"name":"Druidin","enum":"DRUID"},"faction":{"id":0,"name":"Allianz"},"gender":{"id":1,"name":"Weiblich"},"guild":{"faction":{"id":0,"name":"Allianz","enum":"ALLIANCE"},"name":"Testgilde","region":"eu"},"level":{"value":35},"level":44,"media":{"main-raw":{"url":"https://render.example/1-main-raw.png"},"avatar":{"url":"https://render.example/1-avatar.jpg"}},"name":"Heldin","race":{"id":95,"name":"Himmelsgeborene des Hohen Ordens"}"#;
    let v = parse_profile(html).unwrap();
    assert_eq!(v.get("gilde").unwrap().as_str(), Some("Testgilde"));
    assert_eq!(v.get("klasse").unwrap().as_str(), Some("Druidin"));
    assert_eq!(v.get("volk").unwrap().as_str(), Some("Himmelsgeborene des Hohen Ordens"));
    assert_eq!(v.get("level").unwrap().as_f64(), Some(44.0));
    assert_eq!(v.get("gegenstandsstufe").unwrap().as_f64(), Some(35.0));
    assert_eq!(v.get("avatar").unwrap().as_str(), Some("https://render.example/1-avatar.jpg"));
    // Cache als Lua schreiben und wieder lesen
    let mut c = V::obj();
    c.set("Heldin-Lox-Normal-EU", v);
    let src = format!("-- x\nArsenal = {}\n", crate::value::to_lua(&c));
    let top = crate::luasv::parse(&src).unwrap();
    assert_eq!(top[0].0, "Arsenal");
    assert_eq!(top[0].1.get("Heldin-Lox-Normal-EU").unwrap().get("gilde").unwrap().as_str(), Some("Testgilde"));
}

#[test]
fn staende_nach_guid() {
    // Zwei gleichnamige Charaktere auf verschiedenen Realms: das Addon trennt sie über die GUID
    let src = r#"WieDollHautDB = { ["chars"] = {
        ["Heldin-0000AAA1"] = { ["guid"] = "Player-6855-0000AAA1", ["stands"] = { ["S1"] = { ["class"] = "DRUID", }, }, },
        ["Heldin-0000AAA2"] = { ["guid"] = "Player-6855-0000AAA2", ["stands"] = { ["S1"] = { ["class"] = "WARRIOR", }, }, },
    }, }"#;
    let db = &crate::luasv::parse(src).unwrap()[0].1;
    let w = report::stands_from_sv(db, Some("Heldin-Skyslash-Normal-EU"), Some("Player-6855-0000AAA2"), None).unwrap();
    assert_eq!(w.char_key, "Heldin-0000AAA2");
    let d = report::stands_from_sv(db, Some("Heldin-Lox-Normal-EU"), Some("Player-6855-0000AAA1"), None).unwrap();
    assert_eq!(d.char_key, "Heldin-0000AAA1");
    // unbekannte GUID: keine fremden Stände
    assert!(report::stands_from_sv(db, Some("Heldin-X"), Some("Player-1-1"), None).is_none());

    // alter gemeinsamer Eintrag "Heldin-?" (vor dem Update): nach Klasse trennen
    let src = r#"WieDollHautDB = { ["chars"] = { ["Heldin-?"] = {
        ["stands"] = { ["S1"] = { ["class"] = "DRUID", ["stats"] = { ["level"] = 44, }, }, ["S2"] = { ["class"] = "WARRIOR", ["stats"] = { ["level"] = 13, }, }, },
        ["timeline"] = { { ["lt"] = "20261121190000", ["id"] = "S1", ["level"] = 44, }, { ["lt"] = "20261121193000", ["id"] = "S2", ["level"] = 13, }, },
    }, }, }"#;
    let db = &crate::luasv::parse(src).unwrap()[0].1;
    let d = report::stands_from_sv(db, Some("Heldin-Lox-Normal-EU"), Some("Player-6855-0000AAA1"), Some("DRUID")).unwrap();
    assert_eq!(d.timeline.last().unwrap().2, Some(44));
    let w = report::stands_from_sv(db, Some("Heldin-Skyslash-Normal-EU"), Some("Player-6855-0000AAA2"), Some("WARRIOR")).unwrap();
    assert_eq!(w.timeline.last().unwrap().2, Some(13));
    assert_eq!(crate::arsenal::class_enum("Kriegerin"), Some("WARRIOR"));
    assert_eq!(crate::arsenal::class_enum("Druidin"), Some("DRUID"));
}

#[test]
fn preise_aus_was_letzte_preis() {
    let dir = std::env::temp_dir().join(format!("kb_wlp_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("WasLetztePreis.lua"), r#"WasLetztePreisDB = { ["markets"] = {
        ["|Horde"] = { ["items"] = { [12643] = { ["p"] = 900, }, }, },
        ["|Alliance"] = { ["items"] = { [12643] = { ["p"] = 1200, ["m"] = 1100, ["a"] = 1050.4, }, [9187] = { ["p"] = 5000, }, }, },
    }, }"#).unwrap();
    let sv = dir.join("WieDollHaut.lua");
    let m = crate::wlp_prices(&sv, Some("Alliance"));
    assert_eq!(m.get(&12643), Some(&1050.4));
    assert_eq!(m.get(&9187), Some(&5000.0));
    let h = crate::wlp_prices(&sv, Some("Horde"));
    assert_eq!(h.get(&12643), Some(&900.0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn verbrauchsgueter_herausrechnen() {
    use crate::report::Agg;
    assert!(report::is_consumable(9000001703, "Waffe: Beschwert (+8 Schaden)"));
    assert!(report::is_consumable(11334, "Elixier der großen Beweglichkeit"));
    assert!(report::is_consumable(1, "Wohlgenährt"));
    assert!(!report::is_consumable(1126, "Mal der Wildnis"));
    // vorher 10 Kämpfe (4 ohne), nachher 8 (5 ohne): bereinigter Vergleich nur aus den Kämpfen ohne
    let ag = |n: u64, dps: f64| Agg { fights: n, dur: n as f64 * 30.0, total: n as f64 * 30.0 * dps, ..Default::default() };
    let mut e = V::obj();
    report::set_clean(&mut e, Some(&ag(4, 100.0)), Some(&ag(5, 110.0)), 10, 8);
    assert!(matches!(e.get("bereinigt"), Some(V::Bool(true))));
    assert!((num(&e, &["deltaProzentOhne"]) - 0.1).abs() < 0.001);
    // nichts zu bereinigen
    let mut e2 = V::obj();
    report::set_clean(&mut e2, Some(&ag(4, 100.0)), Some(&ag(5, 110.0)), 4, 5);
    assert!(e2.get("bereinigt").is_none());
}

#[test]
fn lagerfeuer_buffs() {
    assert!(report::is_camp("Lagervorteile") && report::is_camp("Gut erholt") && !report::is_camp("Mal der Wildnis"));
    assert!(report::camp_combat("Lagervorteile", Some("Erhält die folgenden Lagerboni: Angriffskraft um 10 erhöht.")));
    assert!(!report::camp_combat("Gut erholt", Some("Erfahrungsgewinn um 1% erhöht.")));
    assert!(!report::camp_combat("Lagervorteile", None));
    assert!(report::is_consumable(1249519, "Satt"));
}

#[test]
fn lagerboni_lesen() {
    let t = "Erhält die folgenden Lagerboni: Fischglas: Schaden um 8% erhöht. Trommel: Angriffskraft um 20 erhöht. Zelt: Ruhebonus. Kristall: Alle Werte um 8% erhöht.";
    let v = crate::berater::parse_camp(t, 100.0, 1000.0, 0.1, 0.2, 0.15, 1.0, 50.0);
    assert_eq!(v.len(), 3, "{:?}", v);
    assert!(v[2].2 && (v[2].1 - 4.0).abs() < 1e-9 && !v[0].2);
    assert_eq!(v[0].0, "Fischglas");
    assert!((v[0].1 - 8.0).abs() < 1e-9);
    assert!((v[1].1 - 2.0).abs() < 1e-9);
}

#[test]
fn klassen_aus_buffs() {
    let src = r#"X = { ["liste"] = {
        { ["name"] = "Segen der Könige", ["art"] = "fremd", ["von"] = "Hobotank", },
        { ["name"] = "Segen der Macht", ["art"] = "fremd", ["von"] = "Raviel", },
        { ["name"] = "Schlachtruf", ["art"] = "fremd", ["von"] = "Miyuki", },
        { ["name"] = "Mal der Wildnis", ["art"] = "eigen", ["von"] = "Heldin", },
        { ["name"] = "Machtwort: Seelenstärke", ["art"] = "fremd", ["von"] = "Raja", },
    }, }"#;
    let v = &crate::luasv::parse(src).unwrap()[0].1;
    let k = report::classes_from_buffs(v);
    assert_eq!(num(&k, &["PALADIN"]), 2.0);
    assert_eq!(num(&k, &["WARRIOR"]), 1.0);
    assert_eq!(num(&k, &["PRIEST"]), 1.0);
    assert!(k.get("DRUID").is_none());
}

// ---------------------------------------------------------------- Begegnungen (raid.rs)
#[test]
fn begegnungen_instanz() {
    use crate::raid::{encounter_v, ilvl_from_combatant, RaidLog};
    let adv = |g: &str, hp: u32, max: u32, mana: u32| format!("{},0000000000000000,{},{},500,10,900,0,0,0,0,{},1000,0,-1.00,-2.00,1418,1.0000,45", g, hp, max, mana);
    let me = "Player-1-0000000A,\"Heldin-Lox\",0x511,0x0";
    let heal = "Player-1-0000000B,\"Heila-Lox\",0x512,0x0";
    let boss = "Creature-0-1-1-1-100-000000000A,\"Theka\",0xa48,0x0";
    let mob = "Creature-0-1-1-1-200-000000000B,\"Bluttrinker\",0xa48,0x0";
    let ls = vec![
        "11/21/2026 19:00:00.000  ZONE_CHANGE,209,\"Zul'Farrak\",1".to_string(),
        // Trash-Pull
        format!("11/21/2026 19:00:01.000  SPELL_DAMAGE,{},{},1082,\"Klaue\",0x1,{},100,0,1,0,0,0,nil,nil,nil", me, mob, adv("Creature-0-1-1-1-200-000000000B", 900, 1000, 0)),
        format!("11/21/2026 19:00:04.000  SPELL_DAMAGE,{},{},1082,\"Klaue\",0x1,{},200,0,1,0,0,0,1,nil,nil", me, mob, adv("Creature-0-1-1-1-200-000000000B", 700, 1000, 0)),
        // Ruhe > 8 s, dann Boss
        "11/21/2026 19:01:00.000  ENCOUNTER_START,596,\"Theka\",1,5,209".to_string(),
        format!("11/21/2026 19:01:00.100  COMBATANT_INFO,Player-1-0000000A,1,10,10,10,10,10,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,10,10,[],(0,0,0,0),[(1,40,(),(),()),(2,42,(),(),()),(3,38,(),(),()),(4,1,(),(),()),(5,40,(),(),()),(0,0,(),(),()),(6,40,(),(),())],[],1,0,0,0"),
        format!("11/21/2026 19:01:02.000  SPELL_DAMAGE,{},{},1082,\"Klaue\",0x1,{},300,0,1,0,0,0,nil,nil,nil", me, boss, adv("Creature-0-1-1-1-100-000000000A", 4000, 5000, 0)),
        format!("11/21/2026 19:01:03.000  SPELL_DAMAGE,{},{},20825,\"Schattenblitz\",0x20,{},250,0,32,0,0,0,nil,nil,nil", boss, heal, adv("Player-1-0000000B", 150, 1000, 300)),
        format!("11/21/2026 19:01:04.000  SPELL_HEAL,{},{},2054,\"Heilung\",0x2,{},400,400,100,0,nil", heal, me, adv("Player-1-0000000A", 900, 1000, 0)),
        format!("11/21/2026 19:01:05.000  SPELL_CAST_SUCCESS,{},0000000000000000,nil,0x80000000,0x80000000,2054,\"Heilung\",0x2,{}", heal, adv("Player-1-0000000B", 150, 1000, 250)),
        format!("11/21/2026 19:01:06.000  SPELL_DAMAGE,{},{},20825,\"Schattenblitz\",0x20,{},200,0,32,0,0,0,nil,nil,nil", boss, heal, adv("Player-1-0000000B", 0, 1000, 250)),
        format!("11/21/2026 19:01:06.100  UNIT_DIED,0000000000000000,nil,0x80000000,0x80000000,{},0", heal),
        "11/21/2026 19:01:30.000  ENCOUNTER_END,596,\"Theka\",1,5,1,30000".to_string(),
    ];
    let mut r = RaidLog::new(None);
    for l in &ls {
        r.feed(&parse_line(l, 2026).unwrap());
    }
    r.flush();
    assert_eq!(r.done.len(), 2, "Trash + Boss");
    let t = &r.done[0];
    assert!(!t.boss);
    assert_eq!(t.name, "Bluttrinker");
    assert_eq!(t.instance, "Zul'Farrak");
    let b = &r.done[1];
    assert!(b.boss && b.kill == Some(true) && b.attempt == 1);
    assert!((b.duration() - 30.0).abs() < 0.5);
    let me_p = &b.players["Player-1-0000000A"];
    assert_eq!(me_p.dmg, 300.0);
    assert_eq!(me_p.class, Some("DRUID"));
    assert_eq!(me_p.ilvl, Some(40.0)); // (40+42+38+40+40)/5, Hemd (1) und leerer Platz zählen nicht
    let h = &b.players["Player-1-0000000B"];
    assert_eq!(h.heal, 300.0); // 400 minus 100 Überheilung
    assert_eq!(h.overheal, 100.0);
    assert_eq!(h.taken, 450.0);
    assert_eq!(h.deaths, 1);
    assert_eq!(h.class, Some("PRIEST"));
    assert!(h.mana.iter().any(|x| (x.1 - 25.0).abs() < 0.1), "{:?}", h.mana);
    assert_eq!(b.deaths[0].hits.len(), 2);
    let v = encounter_v(b, true);
    assert_eq!(v.get("art").unwrap().as_str(), Some("boss"));
    assert!(matches!(v.get("kill"), Some(V::Bool(true))));
    let hr = match v.get("spieler").unwrap() { V::Arr(a) => a.iter().find(|x| x.get("name").and_then(|n| n.as_str()) == Some("Heila")).cloned().unwrap(), _ => panic!() };
    assert_eq!(hr.get("rolle").unwrap().as_str(), Some("heiler"));
    // JSON hin und zurück
    let back = crate::value::parse_json(&crate::value::to_json(&v, false)).unwrap();
    assert_eq!(back.get("name").unwrap().as_str(), Some("Theka"));
    assert_eq!(ilvl_from_combatant(&["COMBATANT_INFO".to_string()]), None);
}

#[test]
fn zwei_bosse_gleichzeitig() {
    use crate::raid::RaidLog;
    let ls = [
        "11/21/2026 20:00:00.000  ZONE_CHANGE,209,\"Zul'Farrak\",1",
        "11/21/2026 20:22:05.919  ENCOUNTER_START,599,\"Schattenpriester Sezz'ziz\",1,5,209",
        "11/21/2026 20:22:05.921  ENCOUNTER_START,598,\"Nekrum der Ausweider\",1,5,209",
        "11/21/2026 20:22:36.260  ENCOUNTER_END,599,\"Schattenpriester Sezz'ziz\",1,5,1,30333",
        "11/21/2026 20:23:05.704  ENCOUNTER_END,598,\"Nekrum der Ausweider\",1,5,1,59781",
    ];
    let mut r = RaidLog::new(None);
    for l in ls {
        r.feed(&parse_line(l, 2026).unwrap());
    }
    assert_eq!(r.done.len(), 1);
    assert_eq!(r.done[0].name, "Schattenpriester Sezz'ziz & Nekrum der Ausweider");
    assert_eq!(r.done[0].kill, Some(true));
    assert!((r.done[0].duration() - 59.8).abs() < 0.2);
}

#[test]
fn sonderaktionen_und_vermeidbar() {
    use crate::raid::{avoidable_auto, RaidLog};
    let adv = |g: &str, hp: u32, max: u32, mana: u32| format!("{},0000000000000000,{},{},500,10,900,0,0,0,0,{},1000,0,-1.00,-2.00,1418,1.0000,45", g, hp, max, mana);
    let dru = "Player-1-0000000A,\"Heldin-Lox\",0x511,0x0";
    let hea = "Player-1-0000000B,\"Heila-Lox\",0x512,0x0";
    let dd = "Player-1-0000000C,\"Haudrauf-Lox\",0x512,0x0";
    let boss = "Creature-0-1-1-1-100-000000000A,\"Theka\",0xa48,0x0";
    let mut ls = vec!["11/21/2026 19:00:00.000  ZONE_CHANGE,209,\"Zul'Farrak\",1".to_string(), "11/21/2026 19:01:00.000  ENCOUNTER_START,596,\"Theka\",1,5,209".to_string()];
    // Heiler heilt viel (Rolle Heiler), hat dann 20 % Mana
    for i in 0..5 {
        ls.push(format!("11/21/2026 19:01:0{}.000  SPELL_HEAL,{},{},2054,\"Heilung\",0x2,{},500,500,0,0,nil", i + 1, hea, dd, adv("Player-1-0000000C", 600, 1000, 0)));
    }
    ls.push(format!("11/21/2026 19:01:06.000  SPELL_CAST_SUCCESS,{},0000000000000000,nil,0x80000000,0x80000000,2054,\"Heilung\",0x2,{}", hea, adv("Player-1-0000000B", 800, 1000, 200)));
    // Flächenschaden trifft 2 von 3 auf einmal (Feuerregen), Nahkampf auf den Druiden
    ls.push(format!("11/21/2026 19:01:07.000  SPELL_DAMAGE,{},{},100,\"Feuerregen\",0x4,{},300,300,0,4,0,0,0,nil,nil,nil", boss, dd, adv("Player-1-0000000C", 300, 1000, 0)));
    ls.push(format!("11/21/2026 19:01:07.100  SPELL_DAMAGE,{},{},100,\"Feuerregen\",0x4,{},300,300,0,4,0,0,0,nil,nil,nil", boss, dru, adv("Player-1-0000000A", 300, 1000, 0)));
    ls.push(format!("11/21/2026 19:01:07.200  SPELL_DAMAGE,{},{},101,\"Klaue\",0x1,{},100,0,1,0,0,0,nil,nil,nil", dru, boss, adv("Creature-0-1-1-1-100-000000000A", 4000, 5000, 0)));
    // Gruppe niedrig: Heiler 800/1000 = 80, DD 30, Druide 30 -> Ø 47 % -> Gelassenheit zählt
    ls.push(format!("11/21/2026 19:01:08.000  SPELL_CAST_SUCCESS,{},0000000000000000,nil,0x80000000,0x80000000,740,\"Gelassenheit\",0x8,{}", dru, adv("Player-1-0000000A", 300, 1000, 50)));
    // Anregen auf den Heiler mit 20 % Mana
    ls.push(format!("11/21/2026 19:01:09.000  SPELL_CAST_SUCCESS,{},{},29166,\"Anregen\",0x8,{}", dru, hea, adv("Player-1-0000000A", 300, 1000, 50)));
    ls.push("11/21/2026 19:01:30.000  ENCOUNTER_END,596,\"Theka\",1,5,1,30000".to_string());
    let mut r = RaidLog::new(None);
    for l in &ls {
        r.feed(&parse_line(l, 2026).unwrap());
    }
    let b = &r.done[0];
    let titles: Vec<&str> = b.highlights.iter().map(|h| h.titel).collect();
    assert!(titles.contains(&"Gruppe gerettet"), "{:?}", titles);
    assert!(titles.contains(&"Heiler versorgt"), "{:?}", titles);
    let fr = &b.enemy[&("Theka".to_string(), "Feuerregen".to_string())];
    assert_eq!(fr.bursts, 1);
    assert!(avoidable_auto(fr, "Feuerregen", 3)); // 2 von 3 getroffen
    assert!(!avoidable_auto(fr, "Nahkampf", 3));
    assert!(!avoidable_auto(fr, "Feuerregen", 2)); // alle getroffen -> nicht ausweichbar
}

#[test]
fn heiler_und_eule() {
    use crate::analyze::{Ab, HealAb};
    use crate::report::Agg;
    let mut g = Agg { fights: 2, dur: 100.0, ..Default::default() };
    // Nachwachsen: 10 direkte (davon 5 Krit) + 70 Ticks, 20 % Überheilung, 400 Mana je Zauber
    g.heals.insert(8938, HealAb { name: "Nachwachsen".into(), eff: 8000.0, over: 2000.0, hits: 80, crits: 5, ticks: 70, direct_eff: 4000.0 });
    let mut ab = Ab::new(8938, "Nachwachsen", 8);
    ab.casts = 10;
    ab.energy_sum = 4000.0;
    ab.energy_n = 10;
    g.abilities.insert(8938, ab);
    let h = crate::rollen::heal_v(&g, Some(44), None, "Test");
    assert!(matches!(h.get("vorhanden"), Some(V::Bool(true))));
    assert_eq!(num(&h, &["hps"]), 80.0);
    assert!((num(&h, &["ueberheilung"]) - 0.2).abs() < 1e-9);
    assert!((num(&h, &["heilungJeMana"]) - 2.0).abs() < 1e-9); // 8000 / 4000
    let hp = match h.get("gewichte").unwrap() { V::Arr(a) => a.iter().find(|x| x.get("stat").and_then(|s| s.as_str()) == Some("Heilkraft")).cloned().unwrap(), _ => panic!() };
    // (10 × 0,325 + 70 × 0,0714) × 0,8 / 100 s
    assert!((num(&hp, &["hpsJePunkt"]) - (10.0 * 0.325 + 70.0 * 0.0714) * 0.8 / 100.0).abs() < 0.002);
    // Eule: Zorn 20 Treffer, 10 Fehlschläge
    let mut z = Ab::new(9912, "Zorn", 8);
    z.casts = 30;
    z.hits = 18;
    z.crits = 2;
    z.total = 6000.0;
    z.normal_total = 5000.0;
    z.misses.insert("RESIST".into(), 10);
    g.abilities.insert(9912, z);
    let e = crate::rollen::owl_v(&g, Some(44), None, "Kämpfe in Mondkingestalt");
    assert!(matches!(e.get("vorhanden"), Some(V::Bool(true))));
    assert_eq!(num(&e, &["dps"]), 60.0);
    assert!(e.get("reihenfolge").and_then(|x| x.as_str()).unwrap().contains("Zaubertreffer"));
}

fn klassen_sv(class: &str, spez: &str, rolle: &str) -> crate::Stands {
    let sv = format!(
        r#"BiSAnalyticsDB = {{ ["chars"] = {{ ["X-Y"] = {{
["spez"] = {{ ["key"] = "{}", ["rolle"] = "{}", }},
["stands"] = {{ ["S1"] = {{ ["class"] = "{}", ["stats"] = {{ ["level"] = 60, ["strength"] = 50, ["agility"] = 50, ["attackPower"] = 300, }}, }}, }},
["timeline"] = {{ {{ ["lt"] = "20261121000000", ["id"] = "S1", ["level"] = 60, }}, }},
["itemSuche"] = {{ ["level"] = 60, ["skillungen"] = {{ {{ ["key"] = "{}", ["name"] = "N", }}, }}, ["funde"] = {{
{{ ["id"] = 7, ["name"] = "Gut", ["platz"] = "Kopf", ["plus"] = 0, ["spez"] = {{ ["{}"] = 4.5, ["andere"] = -2, }}, }},
{{ ["id"] = 7, ["name"] = "Gut", ["platz"] = "Waffen-Set", ["plus"] = 0, ["zweit"] = {{ ["id"] = 9, ["name"] = "Neben", }}, ["spez"] = {{ ["{}"] = 3.5, }}, }},
{{ ["id"] = 8, ["name"] = "Schlecht", ["platz"] = "Kopf", ["plus"] = 0, ["spez"] = {{ ["{}"] = -1, }}, }},
}}, }},
}}, }}, }}"#,
        spez, rolle, class, spez, spez, spez, spez
    );
    let p = luasv::parse(&sv).unwrap();
    report::stands_from_sv(&p[0].1, None, None, None).unwrap()
}

/// Jede Klasse/Skillung: der Kampf bekommt eine Rolle, die zur Klasse passt, und die Funde bleiben je Skillung erhalten
#[test]
fn rollen_fuer_alle_klassen() {
    for (class, spez, rolle, erwartet) in [
        ("WARRIOR", "waffen", "nah", "nah"),
        ("WARRIOR", "schutz", "tank", "tank"),
        ("PALADIN", "vergeltung", "nah", "nah"),
        ("PALADIN", "schutz", "tank", "tank"),
        ("HUNTER", "ueberleben", "fern", "fern"),
        ("ROGUE", "meucheln", "nah", "nah"),
        ("PRIEST", "schatten", "zauber", "zauber"),
        ("SHAMAN", "verstaerkung", "nah", "nah"),
        ("MAGE", "feuer", "zauber", "zauber"),
        ("WARLOCK", "zerstoerung", "zauber", "zauber"),
        ("DRUID", "katze", "nah", "nah"),
    ] {
        let st = klassen_sv(class, spez, rolle);
        let r = run(Some(&st));
        let k = r.get("letzterKampf").unwrap();
        assert_eq!(k.get("rolle").and_then(|x| x.as_str()), Some(erwartet), "{} {}", class, spez);
        assert_eq!(k.get("spez").and_then(|x| x.as_str()), Some(spez), "{} {}", class, spez);
        let vs = r.get("berater").unwrap().get("statPrio").unwrap().get("vorschlaege").unwrap();
        match vs.get("liste").unwrap() {
            V::Arr(l) => {
                assert_eq!(l.len(), 2, "{} {}: gleiches Item einzeln und im Paar", class, spez);
                assert_eq!(num(&l[0], &["spez", spez]), 4.5);
                assert_eq!(num(&l[1], &["zweit", "id"]), 9.0);
            }
            _ => panic!(),
        }
        assert!(vs.get("suche").unwrap().get("skillungen").is_some());
    }
}

/// Raidbosse: ganze Begegnung auch bei reiner Heilung, Trash davor getrennt, Versuche gezählt, Unbeteiligtes weggelassen
#[test]
fn raidbosse_ohne_trash() {
    let me22 = adv(350, 60);
    let hit = |t: &str, a: u32| format!("11/21/2026 21:{}  SPELL_DAMAGE,{},{},1082,\"Klaue\",0x1,{},{}", t, ME, MOB, me22, d22(a, a, false));
    let heal = |t: &str, a: u32| format!("11/21/2026 21:{}  SPELL_HEAL,{},{},774,\"Verjüngung\",0x8,{},{},{},0,0,nil", t, ME, ME, me22, a, a);
    let lines = vec![
        "11/21/2026 21:00:00.0000  COMBAT_LOG_VERSION,22,ADVANCED_LOG_ENABLED,1,BUILD_VERSION,1.60.1,PROJECT_ID,18".to_string(),
        "11/21/2026 21:00:00.1000  ZONE_CHANGE,249,\"Onyxias Hort\",9".to_string(),
        "11/21/2026 21:00:00.2000  ZONE_CHANGE,249,\"Unterzone\",9".to_string(),
        hit("00:50.0000", 10),
        hit("00:57.0000", 10), // Trash läuft noch, als der Boss beginnt
        "11/21/2026 21:01:00.0000  ENCOUNTER_START,1084,\"Onyxia\",9,40,249".to_string(),
        heal("01:10.0000", 500),
        // namenloser Effekt mit meiner Kennung darf den Kampf nicht zerteilen
        "11/21/2026 21:01:20.0000  SPELL_AURA_APPLIED,0000000000000000,nil,0x511,0x0,Player-1-0001,\"Heldin-Realm\",0x511,0x0,1297904,\"Mana\",0x40,DEBUFF".to_string(),
        heal("02:30.0000", 700), // 80 s Pause
        "11/21/2026 21:03:00.0000  ENCOUNTER_END,1084,\"Onyxia\",9,40,0,120000".to_string(),
        hit("03:20.0000", 10), // Trash
        "11/21/2026 21:05:00.0000  ENCOUNTER_START,1084,\"Onyxia\",9,40,249".to_string(),
        hit("05:10.0000", 300),
        "11/21/2026 21:06:00.0000  ENCOUNTER_END,1084,\"Onyxia\",9,40,1,60000".to_string(),
        "11/21/2026 21:08:00.0000  ENCOUNTER_START,1085,\"Fremd\",9,40,249".to_string(),
        "11/21/2026 21:09:00.0000  ENCOUNTER_END,1085,\"Fremd\",9,40,1,60000".to_string(),
    ];
    let mut m = crate::analyze::Multi::new(true);
    for l in &lines {
        m.feed(&parse_line(l, 2026).unwrap());
    }
    m.flush();
    assert_eq!(m.chars.len(), 1);
    let an = m.chars.remove(0);
    assert_eq!(an.fights.len(), 4, "Trash, Versuch 1, Trash, Versuch 2");
    let r = report::build(&an, None, &HashSet::new(), &Limits { fights: 1, abilities: 20, verlauf: 5 }, V::obj());
    let b = match r.get("raidBosse") {
        Some(V::Arr(a)) => a.clone(),
        _ => panic!("raidBosse fehlt"),
    };
    assert_eq!(b.len(), 2);
    assert_eq!((num(&b[0], &["dauer"]), num(&b[0], &["schaden"]), num(&b[0], &["versuch"])), (60.0, 300.0, 2.0));
    assert_eq!(b[0].get("sieg"), Some(&V::Bool(true)));
    assert_eq!((num(&b[1], &["dauer"]), num(&b[1], &["heilung"]), num(&b[1], &["hps"])), (120.0, 1200.0, 10.0));
    assert_eq!(b[1].get("sieg"), Some(&V::Bool(false)));
    // Heilkurve: je Sekunde, Summe = Heilung des Kampfs
    let hk = match b[1].get("verlauf").and_then(|v| v.get("heilung")) {
        Some(V::Arr(a)) => a.iter().map(|x| x.as_f64().unwrap()).collect::<Vec<_>>(),
        _ => panic!("Heilkurve fehlt"),
    };
    assert_eq!((hk.len(), hk[10], hk[90], hk.iter().sum::<f64>()), (121, 500.0, 700.0, 1200.0));
    assert!(b[0].get("verlauf").unwrap().get("heilung").is_none(), "ohne Heilung keine Kurve");
    assert_eq!(b[1].get("instanz").and_then(|x| x.as_str()), Some("Onyxias Hort"));
}

/// Gewichtung je Kampf: Anteile ergeben 100 %, `roh` behält die Schlüssel der BiS-Listen (auch Schulen)
#[test]
fn gewichtung_je_kampf() {
    let mut w = V::obj();
    w.set("heal", 0.2.into()).set("mp5", 0.6.into()).set("nat", 0.1.into());
    let g = report::gewichtung("heil", &w).unwrap();
    let werte = match g.get("werte") {
        Some(V::Arr(a)) => a.clone(),
        _ => panic!("werte fehlen"),
    };
    assert_eq!(werte.len(), 2);
    assert_eq!((num(&werte[0], &["anteil"]), num(&werte[1], &["anteil"])), (75.0, 25.0));
    assert_eq!((num(&g, &["roh", "heal"]), num(&g, &["roh", "nat"])), (0.2, 0.1));
}

/// Update: Versionen, Signatur, Addon ersetzen (Sync bleibt, alte Dateien weg), exe tauschen
#[test]
fn update_installieren() {
    use crate::update::*;
    assert!(newer("1.10.0", "1.9.9") && !newer("1.1.3", "1.1.3") && !newer("1.1", "1.0.0"));
    for x in ["", "1.2", "1.2.3.4", "1.2.x", "../../a", "1.2.3/..", "-1.2.3"] {
        assert!(parse_version(x).is_none(), "{}", x);
    }
    assert!(verify(b"x", "kaputt", "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3").is_err());
    let sig = "untrusted comment: signature from minisign secret key\nRUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=\ntrusted comment: timestamp:1633700835\tfile:test\tprehashed\nwLMDjy9FLAuxZ3q4NlEvkgtyhrr0gtTu6KC4KBJdITbbOeAi1zBIYo0v4iTgt8jJpIidRJnp94ABQkJAgAooBQ==";
    let key = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
    assert_eq!(verify(b"test", sig, key), Ok(()));
    assert!(verify(b"Test", sig, key).is_err(), "veränderte Datei");
    let d = std::env::temp_dir().join(format!("bisa-update-{}", std::process::id()));
    let w = |p: &str, t: &str| {
        let f = d.join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, t).unwrap();
    };
    let r = |p: &str| std::fs::read_to_string(d.join(p)).ok();
    w("a/BiSAnalytics.toc", "## Version: 1.0.0\n");
    w("a/Core/Alt.lua", "alt");
    w("a/Core/X.lua", "1");
    w("a/Sync/Auswertung.lua", "meine Daten");
    w("n/BiSAnalytics.toc", "## Title: x\n## Version: 1.2.0\r\n");
    w("n/Core/X.lua", "2");
    w("n/Sync/Auswertung.lua", "leer");
    install_addon(&d.join("n"), &d.join("a"), &d.join("v")).unwrap();
    assert_eq!(toc_version(&d.join("a")).as_deref(), Some("1.2.0"));
    assert_eq!((r("a/Core/X.lua").as_deref(), r("a/Core/Alt.lua"), r("a/Sync/Auswertung.lua").as_deref()), (Some("2"), None, Some("meine Daten")));
    assert_eq!((r("v/Core/X.lua").as_deref(), r("v/Core/Alt.lua").as_deref()), (Some("1"), Some("alt")));
    w("t/Tool.exe", "alt");
    w("t2.exe", "neu");
    swap_exe(&d.join("t2.exe"), &d.join("t/Tool.exe")).unwrap();
    assert_eq!((r("t/Tool.exe").as_deref(), r("t/Tool-alt.exe").as_deref()), (Some("neu"), Some("alt")));
    std::fs::remove_dir_all(&d).unwrap();
}

/// Echter Abruf von GitHub in einen Testordner (BISA_WOW); nur von Hand: cargo test --lib -- --ignored update_echt
#[test]
#[ignore]
fn update_echt() {
    let wow = std::path::PathBuf::from(std::env::var("BISA_WOW").unwrap());
    let r = crate::update::run(&wow, &wow.join("daten"));
    println!("ERGEBNIS {:?} {}", r, crate::update::status_json());
    assert!(r.is_ok());
}
