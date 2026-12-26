//! Auswertung für Heiler (Wiederherstellung) und Eule (Gleichgewicht / Zauberschaden).
//!
//! Gerechnet wird mit den Koeffizienten der Classic-Zauber (Anteil der Heil-/Zauberkraft je Treffer bzw. Tick)
//! und den echten Treffern, Krits, Ticks, Überheilungen und Mana-Kosten aus dem Kampflog.
//! Werte sind Richtwerte: Forever kann bei Koeffizienten abweichen.
use crate::analyze::Ab;
use crate::report::{Agg, Stands};
use crate::value::V;

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}
fn r1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// (Anteil je direktem Treffer, Anteil je Tick) der Heilkraft – Classic-Werte
fn heal_coef(name: &str) -> (f64, f64) {
    match name {
        "Heilende Berührung" => (1.0, 0.0),
        "Nachwachsen" => (0.325, 0.0714),
        "Verjüngung" => (0.0, 0.2),
        "Gelassenheit" => (0.0, 0.15),
        "Blitzheilung" | "Geringe Welle der Heilung" | "Lichtblitz" => (0.43, 0.0),
        "Große Heilung" | "Heilung" | "Welle der Heilung" => (0.86, 0.0),
        "Kettenheilung" => (0.71, 0.0),
        "Heiliges Licht" => (0.71, 0.0),
        "Erneuerung" => (0.0, 0.2),
        "Gebet der Heilung" => (0.29, 0.0),
        _ => (0.5, 0.1),
    }
}

/// (Anteil je direktem Treffer, Anteil je Tick, Schule: "natur"/"arkan"/"") der Zauberkraft
fn spell_coef(name: &str) -> (f64, f64, &'static str) {
    match name {
        "Zorn" => (0.571, 0.0, "natur"),
        "Sternenfeuer" => (1.0, 0.0, "arkan"),
        "Mondfeuer" => (0.15, 0.13, "arkan"),
        "Hurrikan" => (0.0, 0.107, "natur"),
        "Insektenschwarm" => (0.0, 0.0, "natur"),
        "Dornen" => (0.0, 0.0, "natur"),
        // Magier
        "Frostblitz" => (0.814, 0.0, "frost"),
        "Feuerball" => (1.0, 0.0, "feuer"),
        "Pyroschlag" => (1.0, 0.15, "feuer"),
        "Versengen" | "Feuerschlag" => (0.429, 0.0, "feuer"),
        "Arkane Geschosse" => (0.0, 0.24, "arkan"),
        "Arkane Explosion" => (0.143, 0.0, "arkan"),
        "Kältekegel" | "Frostnova" => (0.129, 0.0, "frost"),
        "Blizzard" => (0.0, 0.042, "frost"),
        // Hexenmeister
        "Schattenblitz" => (0.857, 0.0, "schatten"),
        "Verderbnis" | "Fluch der Pein" => (0.0, 0.167, "schatten"),
        "Lebensentzug" | "Lebensraub" => (0.0, 0.1, "schatten"),
        "Feuerbrand" => (0.2, 0.13, "feuer"),
        "Sengender Schmerz" => (0.429, 0.0, "feuer"),
        "Seelenfeuer" => (1.0, 0.0, "feuer"),
        "Schattenbrand" => (0.429, 0.0, "schatten"),
        // Priester
        "Gedankenschlag" => (0.429, 0.0, "schatten"),
        "Schattenwort: Schmerz" => (0.0, 0.167, "schatten"),
        "Gedankenschinden" => (0.0, 0.15, "schatten"),
        "Heilige Pein" => (0.714, 0.0, "heilig"),
        "Heiliges Feuer" => (0.75, 0.05, "heilig"),
        // Schamane
        "Blitzschlag" => (0.794, 0.0, "natur"),
        "Kettenblitzschlag" => (0.641, 0.0, "natur"),
        "Erdschock" => (0.386, 0.0, "natur"),
        "Frostschock" => (0.386, 0.0, "frost"),
        "Flammenschock" => (0.15, 0.13, "feuer"),
        _ => (0.6, 0.15, ""),
    }
}

/// Mana je Zauber aus den Kosten beim Wirken (Ab.energy_sum / energy_n)
fn mana_per_cast(a: Option<&Ab>) -> Option<f64> {
    let a = a?;
    if a.energy_n > 0 && a.energy_sum > 0.0 {
        Some(a.energy_sum / a.energy_n as f64)
    } else {
        None
    }
}

struct Cons {
    name: &'static str,
    id: u64,
    quelle: &'static str,
    werte: &'static str,
    ab: u32,
    heal: f64,
    sp: f64,
    int: f64,
    mp5: f64,
    crit: f64,
}

/// Verbrauchsgüter für Heiler/Zauberer (Classic-Werte)
const CONS: &[Cons] = &[
    Cons { name: "Nachtflossensuppe", id: 13931, quelle: "Kochen / AH", werte: "+8 Mana alle 5 s", ab: 35, heal: 0.0, sp: 0.0, int: 0.0, mp5: 8.0, crit: 0.0 },
    Cons { name: "Elixier der Weisheit", id: 3383, quelle: "Alchemie / AH", werte: "+6 Intelligenz", ab: 18, heal: 0.0, sp: 0.0, int: 6.0, mp5: 0.0, crit: 0.0 },
    Cons { name: "Elixier der großen Intelligenz", id: 9179, quelle: "Alchemie / AH", werte: "+25 Intelligenz", ab: 47, heal: 0.0, sp: 0.0, int: 25.0, mp5: 0.0, crit: 0.0 },
    Cons { name: "Magierblut-Elixier", id: 20007, quelle: "Alchemie / AH", werte: "+12 Mana alle 5 s", ab: 40, heal: 0.0, sp: 0.0, int: 0.0, mp5: 12.0, crit: 0.0 },
    Cons { name: "Geringes Manaöl", id: 20747, quelle: "Verzauberkunst / AH", werte: "Waffe: +8 Mana alle 5 s", ab: 40, heal: 0.0, sp: 0.0, int: 0.0, mp5: 8.0, crit: 0.0 },
    Cons { name: "Brillantes Manaöl", id: 20748, quelle: "Verzauberkunst / AH", werte: "Waffe: +12 Mana alle 5 s, +25 Heilung", ab: 45, heal: 25.0, sp: 0.0, int: 0.0, mp5: 12.0, crit: 0.0 },
    Cons { name: "Arkanes Elixier", id: 9155, quelle: "Alchemie / AH", werte: "+20 Zauberschaden", ab: 37, heal: 0.0, sp: 20.0, int: 0.0, mp5: 0.0, crit: 0.0 },
    Cons { name: "Großes arkanes Elixier", id: 13454, quelle: "Alchemie / AH", werte: "+35 Zauberschaden", ab: 46, heal: 0.0, sp: 35.0, int: 0.0, mp5: 0.0, crit: 0.0 },
    Cons { name: "Geringes Zaubereröl", id: 20746, quelle: "Verzauberkunst / AH", werte: "Waffe: +16 Zauberschaden", ab: 30, heal: 0.0, sp: 16.0, int: 0.0, mp5: 0.0, crit: 0.0 },
    Cons { name: "Zaubereröl", id: 20750, quelle: "Verzauberkunst / AH", werte: "Waffe: +24 Zauberschaden", ab: 40, heal: 0.0, sp: 24.0, int: 0.0, mp5: 0.0, crit: 0.0 },
    Cons { name: "Brillantes Zaubereröl", id: 20749, quelle: "Verzauberkunst / AH", werte: "Waffe: +36 Zauberschaden, +1 % Zauberkrit", ab: 45, heal: 0.0, sp: 36.0, int: 0.0, mp5: 0.0, crit: 1.0 },
];

fn cons_v(w: &dyn Fn(&Cons) -> f64, unit: &str, lvl: Option<u32>, stands: Option<&Stands>) -> V {
    let mut rows: Vec<(f64, V)> = CONS
        .iter()
        .map(|c| {
            let v = w(c);
            let mut e = V::obj();
            e.set("name", c.name.into())
                .set("id", (c.id as f64).into())
                .set("quelle", c.quelle.into())
                .set("werte", c.werte.into())
                .set("abLevel", (c.ab as u64).into())
                .set("plus", r2(v).into())
                .set("einheit", unit.into())
                .set("passtZumLevel", lvl.map(|l| l >= c.ab).into())
                .set("preis", stands.and_then(|s| s.preise.get(&c.id)).map(|p| V::Num(p.round())).unwrap_or(V::Null));
            (v, e)
        })
        .filter(|(v, _)| *v > 0.01)
        .collect();
    rows.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    V::Arr(rows.into_iter().map(|x| x.1).collect())
}

/// Heiler: HPS je Zauber, Überheilung, Krit-Heilungen, HoT-Ticks, Heilung je Mana, Stat-Gewichte
pub fn heal_v(g: &Agg, lvl: Option<u32>, stands: Option<&Stands>, quelle: &str) -> V {
    let dur = g.dur.max(1.0);
    let mut o = V::obj();
    let eff: f64 = g.heals.values().map(|h| h.eff).sum();
    let over: f64 = g.heals.values().map(|h| h.over).sum();
    if eff <= 0.0 {
        o.set("vorhanden", false.into());
        return o;
    }
    let (mut w_hp, mut w_crit, mut mana_total, mut eff_with_mana) = (0.0, 0.0, 0.0, 0.0);
    let mut list: Vec<(f64, V)> = Vec::new();
    let mut tipps = Vec::new();
    for (id, h) in &g.heals {
        let total = h.eff + h.over;
        let ratio = if total > 0.0 { h.eff / total } else { 1.0 };
        let (cd, ct) = heal_coef(&h.name);
        let direct = h.hits.saturating_sub(h.ticks) as f64;
        w_hp += (direct * cd + h.ticks as f64 * ct) * ratio / dur;
        w_crit += h.direct_eff * 0.01 * 0.5 * ratio / dur;
        let ab = g.abilities.get(id);
        let mpc = mana_per_cast(ab);
        let casts = ab.map(|a| a.casts).unwrap_or(0);
        let mana = mpc.map(|m| m * casts as f64).unwrap_or(0.0);
        if mana > 0.0 {
            mana_total += mana;
            eff_with_mana += h.eff;
        }
        let overp = if total > 0.0 { h.over / total } else { 0.0 };
        if overp > 0.4 && h.eff + h.over > 0.1 * (eff + over) {
            tipps.push(format!(
                "{}: {:.0} % Überheilung – {}",
                h.name,
                overp * 100.0,
                if h.ticks > direct as u64 { "der HoT läuft oft auf volle Ziele, später oder auf andere Ziele legen" } else { "kleineren Rang nutzen oder erst heilen, wenn wirklich Leben fehlt" }
            ));
        }
        let mut e = V::obj();
        e.set("id", (*id).into())
            .set("name", h.name.as_str().into())
            .set("effektiv", r1(h.eff).into())
            .set("hps", r1(h.eff / dur).into())
            .set("anteil", r2(h.eff / eff).into())
            .set("ueberheilung", r2(overp).into())
            .set("treffer", h.hits.into())
            .set("ticks", h.ticks.into())
            .set("kritQuote", if direct > 0.0 { r2(h.crits as f64 / direct.max(1.0)).into() } else { V::Null })
            .set("zauber", casts.into())
            .set("manaJeZauber", mpc.map(|m| V::Num(r1(m))).unwrap_or(V::Null))
            .set("heilungJeMana", if mana > 0.0 { r2(h.eff / mana).into() } else { V::Null });
        list.push((h.eff, e));
    }
    list.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let hpm = if mana_total > 0.0 { eff_with_mana / mana_total } else { 0.0 };
    // Mana in Heilung umrechnen: MP5 = 0,2 Mana/s; Intelligenz = 15 Mana (über ~5 Minuten Kampf verteilt) + 1/60 % Krit;
    // Willenskraft regeneriert vor allem außerhalb der 5-Sekunden-Regel (grob 1/5 davon zählt im Kampf)
    let w_mp5 = 0.2 * hpm;
    let w_int = 15.0 * hpm / 300.0 + w_crit / 60.0;
    let w_spi = 0.02 * hpm;
    let mut gw = Vec::new();
    for (stat, v, src) in [
        ("Heilkraft", w_hp, "Koeffizienten der Zauber × deine Treffer/Ticks × Anteil ohne Überheilung"),
        ("Krit (+1 %)", w_crit, "direkte Heilungen, Krit = 150 %"),
        ("Mana alle 5 s", w_mp5, "0,2 Mana/s × deine Heilung je Mana – zählt, wenn dir das Mana ausgeht"),
        ("Intelligenz", w_int, "15 Mana je Punkt (auf 5 min verteilt) + Krit"),
        ("Willenskraft", w_spi, "Regeneration vor allem außerhalb des Zauberns – grober Richtwert"),
    ] {
        let mut e = V::obj();
        e.set("stat", stat.into()).set("hpsJePunkt", ((v * 1000.0).round() / 1000.0).into()).set("quelle", src.into());
        gw.push((v, e));
    }
    gw.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let top = gw.first().map(|x| x.0).unwrap_or(1.0).max(1e-9);
    let order: Vec<String> = gw.iter().filter(|x| x.0 > 0.0).map(|x| x.1.get("stat").and_then(|s| s.as_str()).unwrap_or("").to_string()).collect();
    let gw: Vec<V> = gw
        .into_iter()
        .map(|(v, mut e)| {
            e.set("relativ", r1(v / top * 100.0).into());
            e
        })
        .collect();
    if over / (eff + over) > 0.3 {
        tipps.insert(0, format!("Insgesamt {:.0} % Überheilung – Mana wird für Heilung ausgegeben, die nicht gebraucht wird.", over / (eff + over) * 100.0));
    }
    if hpm > 0.0 {
        if let Some((n, v)) = list
            .iter()
            .filter_map(|(_, e)| Some((e.get("name")?.as_str()?.to_string(), e.get("heilungJeMana")?.as_f64()?)))
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
        {
            tipps.push(format!("Am sparsamsten heilt {} ({:.1} Heilung je Mana).", n, v));
        }
    }
    let wv = |c: &Cons| c.heal * w_hp + c.int * w_int + c.mp5 * w_mp5 + c.crit * w_crit;
    // Werte je Punkt fürs Addon (Item-Bewertung im Spiel); Krit je 1 %
    let mut gm = V::obj();
    gm.set("heal", ((w_hp * 1000.0).round() / 1000.0).into())
        .set("krit", ((w_crit * 1000.0).round() / 1000.0).into())
        .set("mp5", ((w_mp5 * 1000.0).round() / 1000.0).into())
        .set("int", ((w_int * 1000.0).round() / 1000.0).into())
        .set("spi", ((w_spi * 1000.0).round() / 1000.0).into());
    o.set("gewichteWerte", gm);
    o.set("vorhanden", true.into())
        .set("grundlage", quelle.into())
        .set("kaempfe", g.fights.into())
        .set("dauer", r1(dur).into())
        .set("hps", r1(eff / dur).into())
        .set("effektiv", r1(eff).into())
        .set("ueberheilung", r2(over / (eff + over)).into())
        .set("heilungJeMana", if hpm > 0.0 { r2(hpm).into() } else { V::Null })
        .set("manaJeSekunde", r1(mana_total / dur).into())
        .set("faehigkeiten", V::Arr(list.into_iter().map(|x| x.1).collect()))
        .set("gewichte", V::Arr(gw))
        .set("reihenfolge", order.join(" > ").into())
        .set("verbrauch", cons_v(&wv, "HPS", lvl, stands))
        .set("tipps", V::Arr(tipps.into_iter().map(V::Str).collect()));
    o
}

/// Eule / Zauberschaden: DPS je Zauber, Krits, DoTs, Schaden je Mana, Stat-Gewichte
pub fn owl_v(g: &Agg, lvl: Option<u32>, stands: Option<&Stands>, quelle: &str) -> V {
    let dur = g.dur.max(1.0);
    let mut o = V::obj();
    // Zauberschaden = eigene Fähigkeiten mit magischer Schule (nicht körperlich), ohne Begleiter
    // Schadensschilde (Dornen) und Totems zählen nicht – das sind keine gewirkten Zauber
    let spells: Vec<&Ab> = g
        .abilities
        .values()
        .filter(|a| a.school != 1 && a.school != 0 && a.total > 0.0 && a.id < (1u64 << 40) && !a.shield && !a.name.contains("Totem") && a.name != "Dornen" && a.casts > 0)
        .collect();
    let total: f64 = spells.iter().map(|a| a.total).sum();
    // ohne Mondkin-Kämpfe nur zeigen, wenn nennenswert Zauberschaden da ist
    if total <= 0.0 || (!quelle.contains("Mondkin") && !quelle.contains("Zauberer") && total / dur < 3.0) {
        o.set("vorhanden", false.into());
        return o;
    }
    let (mut w_sp, mut w_nat, mut w_arc, mut w_crit) = (0.0, 0.0, 0.0, 0.0);
    let (mut w_fire, mut w_frost, mut w_shadow, mut w_holy) = (0.0, 0.0, 0.0, 0.0);
    let (mut miss, mut att, mut mana_total) = (0u64, 0u64, 0.0);
    let mut list: Vec<(f64, V)> = Vec::new();
    for a in &spells {
        let (cd, ct, schule) = spell_coef(&a.name);
        let direct = a.landed().saturating_sub(a.ticks) as f64;
        let w = (direct * cd + a.ticks as f64 * ct) / dur;
        w_sp += w;
        // Schule aus der Tabelle, sonst aus dem Kampflog (Bitmaske)
        match (schule, a.school) {
            ("natur", _) | ("", 8) => w_nat += w,
            ("arkan", _) | ("", 64) => w_arc += w,
            ("feuer", _) | ("", 4) => w_fire += w,
            ("frost", _) | ("", 16) => w_frost += w,
            ("schatten", _) | ("", 32) => w_shadow += w,
            ("heilig", _) | ("", 2) => w_holy += w,
            _ => {}
        }
        // Krit: gemessener Krit-Faktor, sonst 1,5
        let navg = if a.hits > 0 { a.normal_total / a.hits as f64 } else { 0.0 };
        let cavg = if a.crits > 0 { (a.total - a.normal_total) / a.crits as f64 } else { 0.0 };
        let cm = if navg > 0.0 && cavg > 0.0 { (cavg / navg).clamp(1.2, 2.5) } else { 1.5 };
        let direct_hits = a.hits.saturating_sub(a.ticks) as f64;
        w_crit += direct_hits * navg * 0.01 * (cm - 1.0) / dur;
        miss += a.missed();
        att += a.landed() + a.missed();
        let mpc = mana_per_cast(Some(a));
        let mana = mpc.map(|m| m * a.casts as f64).unwrap_or(0.0);
        mana_total += mana;
        let mut e = V::obj();
        e.set("id", a.id.into())
            .set("name", a.name.as_str().into())
            .set("schaden", r1(a.total).into())
            .set("dps", r1(a.total / dur).into())
            .set("anteil", r2(a.total / total).into())
            .set("zauber", a.casts.into())
            .set("treffer", a.landed().into())
            .set("ticks", a.ticks.into())
            .set("kritQuote", if direct_hits > 0.0 { r2(a.crits as f64 / direct_hits.max(1.0)).into() } else { V::Null })
            .set("verfehlt", a.missed().into())
            .set("manaJeZauber", mpc.map(|m| V::Num(r1(m))).unwrap_or(V::Null))
            .set("schadenJeMana", if mana > 0.0 { r2(a.total / mana).into() } else { V::Null });
        list.push((a.total, e));
    }
    list.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let miss_rate = if att > 0 { miss as f64 / att as f64 } else { 0.0 };
    let w_hit = if miss_rate > 0.005 { total / dur * 0.01 / (1.0 - miss_rate).max(0.5) } else { 0.0 };
    let dpm = if mana_total > 0.0 { total / mana_total } else { 0.0 };
    let w_int = w_crit / 60.0 + 15.0 * dpm / 300.0;
    let w_mp5 = 0.2 * dpm;
    let mut gw = Vec::new();
    for (stat, v, src) in [
        ("Zauberschaden", w_sp, "Koeffizienten der Zauber × deine Treffer/Ticks"),
        ("Naturschaden", w_nat, "nur Natur-Zauber"),
        ("Arkanschaden", w_arc, "nur Arkan-Zauber"),
        ("Feuerschaden", w_fire, "nur Feuer-Zauber"),
        ("Frostschaden", w_frost, "nur Frost-Zauber"),
        ("Schattenschaden", w_shadow, "nur Schatten-Zauber"),
        ("Heiligschaden", w_holy, "nur Heilig-Zauber"),
        ("Zauberkrit (+1 %)", w_crit, "direkte Treffer, Krit-Faktor aus deinen Treffern"),
        ("Zaubertreffer (+1 %)", w_hit, &*format!("zählt nur solange Zauber verfehlen (jetzt {:.1} %)", miss_rate * 100.0)),
        ("Intelligenz", w_int, "Krit (≈ 60 Int je 1 %) + 15 Mana je Punkt"),
        ("Mana alle 5 s", w_mp5, "zählt, wenn dir das Mana ausgeht"),
    ] {
        let mut e = V::obj();
        e.set("stat", stat.into()).set("dpsJePunkt", ((v * 1000.0).round() / 1000.0).into()).set("quelle", src.into());
        gw.push((v, e));
    }
    gw.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let top = gw.first().map(|x| x.0).unwrap_or(1.0).max(1e-9);
    let order: Vec<String> = gw.iter().filter(|x| x.0 > 0.0).map(|x| x.1.get("stat").and_then(|s| s.as_str()).unwrap_or("").to_string()).collect();
    let gw: Vec<V> = gw
        .into_iter()
        .map(|(v, mut e)| {
            e.set("relativ", r1(v / top * 100.0).into());
            e
        })
        .collect();
    let mut tipps = Vec::new();
    if miss_rate > 0.05 {
        tipps.push(format!("{:.0} % deiner Zauber verfehlen – Zaubertreffer lohnt sich.", miss_rate * 100.0));
    }
    let wv = |c: &Cons| c.sp * w_sp + c.int * w_int + c.mp5 * w_mp5 + c.crit * w_crit;
    let mut gm = V::obj();
    for (k, v) in [("sp", w_sp), ("nat", w_nat), ("arc", w_arc), ("fire", w_fire), ("frost", w_frost), ("shadow", w_shadow), ("holy", w_holy), ("krit", w_crit), ("hit", w_hit), ("int", w_int), ("mp5", w_mp5)] {
        gm.set(k, ((v * 1000.0).round() / 1000.0).into());
    }
    o.set("gewichteWerte", gm);
    o.set("vorhanden", true.into())
        .set("grundlage", quelle.into())
        .set("kaempfe", g.fights.into())
        .set("dauer", r1(dur).into())
        .set("dps", r1(total / dur).into())
        .set("schaden", r1(total).into())
        .set("verfehlt", r2(miss_rate).into())
        .set("schadenJeMana", if dpm > 0.0 { r2(dpm).into() } else { V::Null })
        .set("faehigkeiten", V::Arr(list.into_iter().map(|x| x.1).collect()))
        .set("gewichte", V::Arr(gw))
        .set("reihenfolge", order.join(" > ").into())
        .set("verbrauch", cons_v(&wv, "DPS", lvl, stands))
        .set("tipps", V::Arr(tipps.into_iter().map(V::Str).collect()));
    o
}
