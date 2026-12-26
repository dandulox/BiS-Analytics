//! Berater: Was soll ich wann drücken, welche Werte bringen am meisten?
//! Alles wird aus den eigenen Kampfdaten gerechnet; wo Messwerte fehlen, steht eine gekennzeichnete Annahme.
use crate::analyze::{Ab, PET_FLAG, SWING_ID};
use crate::report::{art, Agg, Ctx, Stands};
use crate::value::V;

fn r1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}
fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}
fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}
fn de(x: f64, d: usize) -> String {
    format!("{:.*}", d, x).replace('.', ",")
}

fn paid(a: &Ab) -> u64 {
    a.energy_n.saturating_sub(a.free)
}
fn avg_cost(a: &Ab) -> Option<f64> {
    let p = paid(a);
    if p == 0 || a.energy_sum <= 0.0 {
        None
    } else {
        Some(a.energy_sum / p as f64 / cost_unit(a))
    }
}
fn per_cast(a: &Ab) -> f64 {
    if a.casts > 0 {
        a.total / a.casts as f64
    } else {
        0.0
    }
}
fn resource(a: &Ab) -> &'static str {
    match a.ptype.as_deref() {
        Some("3") => "Energie",
        Some("1") => "Wut",
        Some("0") => "Mana",
        Some("2") => "Fokus",
        Some("6") => "Runenmacht",
        _ => "?",
    }
}
/// Wut wird im Log in Zehnteln geführt
fn cost_unit(a: &Ab) -> f64 {
    if a.ptype.as_deref() == Some("1") || a.ptype.as_deref() == Some("6") {
        10.0
    } else {
        1.0
    }
}
fn is_finisher(a: &Ab) -> bool {
    !a.cp.is_empty()
}
fn is_dotty(a: &Ab) -> bool {
    a.ticks > 0 && a.ticks * 2 >= a.landed()
}
fn mitig(a: &Ab) -> f64 {
    if a.base_total > 0.0 {
        (a.base_amount / a.base_total).clamp(0.05, 1.5)
    } else {
        1.0
    }
}
fn crit_rate(a: &Ab) -> f64 {
    let l = a.landed();
    if l > 0 {
        a.crits as f64 / l as f64
    } else {
        0.0
    }
}
fn crit_mult(a: &Ab) -> f64 {
    if a.crits > 0 && a.hits > 0 && a.normal_total > 0.0 {
        (a.crit_total / a.crits as f64) / (a.normal_total / a.hits as f64)
    } else {
        2.0
    }
}

/// Umrechnung Stärke/Beweglichkeit -> Angriffskraft/Krit aus den Stat-Ständen des Addons
struct Conv {
    ap_per_str: f64,
    ap_per_agi: f64,
    crit_per_agi: f64,
    measured: bool,
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Some(v[v.len() / 2])
}

fn conv(stands: Option<&Stands>) -> Conv {
    let mut aps = Vec::new();
    let mut apa = Vec::new();
    let mut cra = Vec::new();
    if let Some(s) = stands {
        let rows: Vec<(f64, f64, f64, f64, f64)> = s
            .info
            .values()
            .filter_map(|i| {
                let st = i.get("stats")?;
                let g = |k: &str| st.get(k).and_then(|x| x.as_f64());
                Some((i.get("form").and_then(|x| x.as_f64()).unwrap_or(0.0), g("strength")?, g("agility")?, g("attackPower")?, g("crit").unwrap_or(0.0)))
            })
            .collect();
        for i in 0..rows.len() {
            for j in (i + 1)..rows.len() {
                let (a, b) = (rows[i], rows[j]);
                if a.0 != b.0 {
                    continue; // andere Gestalt
                }
                let (ds, da, dap, dc) = (b.1 - a.1, b.2 - a.2, b.3 - a.3, b.4 - a.4);
                // nur plausible Verhältnisse: gleichzeitige Buff-Wechsel (z. B. Segen der Macht) verfälschen sonst die Messung
                if ds.abs() > 0.5 && da.abs() < 0.5 && dap.abs() > 0.5 {
                    let r = dap / ds;
                    if (0.5..=3.0).contains(&r) {
                        aps.push(r);
                    }
                }
                if da.abs() > 0.5 && ds.abs() < 0.5 {
                    if dap.abs() > 0.5 {
                        let r = dap / da;
                        if (0.5..=2.5).contains(&r) {
                            apa.push(r);
                        }
                    }
                    let c = dc / da;
                    if (0.0..=0.2).contains(&c) {
                        cra.push(c);
                    }
                }
            }
        }
    }
    let last = stands.and_then(|s| s.timeline.last().and_then(|(_, id, _)| s.info.get(id)));
    let class = last.and_then(|i| i.get("class")).and_then(|x| x.as_str()).unwrap_or("DRUID");
    // Classic-Werte je Klasse: AP je Stärke, AP je Beweglichkeit, % Krit je Beweglichkeit (Stufe 60)
    let (ds, da, dc) = match class {
        "ROGUE" => (1.0, 1.0, 1.0 / 29.0),
        "HUNTER" => (1.0, 2.0, 1.0 / 53.0),
        "WARRIOR" | "PALADIN" | "SHAMAN" => (2.0, 0.0, 0.05),
        _ => (2.0, 1.0, 0.05),
    };
    let (s, a, c) = (median(aps), median(apa), median(cra));
    Conv {
        measured: s.is_some() || a.is_some(),
        ap_per_str: s.unwrap_or(ds),
        ap_per_agi: a.unwrap_or(da),
        crit_per_agi: c.unwrap_or(dc),
    }
}

fn weapon_speed(stands: Option<&Stands>) -> Option<f64> {
    let s = stands?;
    let (_, id, _) = s.timeline.last()?;
    s.info.get(id)?.get("stats")?.get("weaponSpeed")?.as_f64()
}

/// `clean`: dieselben Kämpfe ohne Verbrauchsgüter (für die AP-Steigung, damit z. B. ein Gewichtsstein
/// den Grundschaden nicht verschiebt); None = nicht genug davon
pub fn build(g: &Agg, cx: &Ctx, stands: Option<&Stands>, seen_buffs: &[String], clean: Option<&Agg>) -> V {
    let dur = g.dur.max(1.0);
    let own: Vec<&Ab> = g.abilities.values().filter(|a| a.id & PET_FLAG == 0).collect();
    let mut tipps: Vec<String> = Vec::new();
    let mut o = V::obj();

    // ---------------------------------------------------------------- Priorität (Aufbauer)
    // Hauptressource = die mit den meisten Wirkungen (z. B. Energie in Katzengestalt)
    let mut res_count: std::collections::BTreeMap<&str, u64> = Default::default();
    for a in &own {
        if a.casts > 0 && !is_finisher(a) && a.landed() + a.missed() > 0 && !a.shield {
            *res_count.entry(resource(a)).or_default() += a.casts;
        }
    }
    let main_res = res_count.iter().max_by_key(|x| x.1).map(|x| *x.0).unwrap_or("Energie");
    let mut all_builders: Vec<(&Ab, f64, f64)> = own
        .iter()
        .filter(|a| a.casts > 0 && !is_finisher(a) && !a.shield && a.landed() + a.missed() > 0)
        .filter_map(|a| avg_cost(a).map(|c| (*a, c, per_cast(a) / c)))
        .collect();
    all_builders.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());
    let builders: Vec<(&Ab, f64, f64)> = all_builders.iter().filter(|b| resource(b.0) == main_res).cloned().collect();
    o.set("hauptRessource", main_res.into());
    o.set(
        "prioritaet",
        V::Arr(
            all_builders
                .iter()
                .map(|(a, c, dpe)| {
                    let mut e = V::obj();
                    e.set("id", a.id.into())
                        .set("name", a.name.as_str().into())
                        .set("art", art(a, cx).into())
                        .set("zauber", a.casts.into())
                        .set("ressource", resource(a).into())
                        .set("kosten", r1(*c).into())
                        .set("schadenProZauber", r1(per_cast(a)).into())
                        .set("schadenProEnergie", r2(*dpe).into())
                        .set("gratis", a.free.into())
                        .set("dot", is_dotty(a).into());
                    e
                })
                .collect(),
        ),
    );
    let direct: Vec<&(&Ab, f64, f64)> = builders.iter().filter(|b| !is_dotty(b.0)).collect();
    if let (Some(best), Some(worst)) = (direct.first(), direct.last()) {
        if direct.len() >= 2 && best.2 > worst.2 * 1.1 {
            tipps.push(format!(
                "Aufbauer ({}): {} bringt am meisten Schaden pro Punkt ({} statt {} bei {}). Wenn beide gehen, {} drücken.",
                main_res,
                best.0.name,
                de(best.2, 2),
                de(worst.2, 2),
                worst.0.name,
                best.0.name
            ));
        }
    }

    // ---------------------------------------------------------------- DoTs
    let mut dots = Vec::new();
    let avg_fight = if g.fights > 0 { g.dur / g.fights as f64 } else { 0.0 };
    for (a, c, dpe) in builders.iter().filter(|b| is_dotty(b.0)) {
        let apps = g.debuffs.get(&a.id).map(|x| x.n).unwrap_or(0);
        let refr = g.refresh.get(&a.id).map(|x| x.n).unwrap_or(0);
        let tpa = if apps > 0 { a.ticks as f64 / apps as f64 } else { 0.0 };
        let mut e = V::obj();
        e.set("id", a.id.into())
            .set("name", a.name.as_str().into())
            .set("auftragungen", apps.into())
            .set("auffrischungen", refr.into())
            .set("ticksProAuftragung", r1(tpa).into())
            .set("schadenProZauber", r1(per_cast(a)).into())
            .set("schadenProEnergie", r2(*dpe).into())
            .set("kosten", r1(*c).into());
        dots.push(e);
        if let Some(best) = direct.first() {
            if *dpe < best.2 * 0.95 {
                tipps.push(format!(
                    "{} lohnt sich bei deinen Kämpfen (Ø {} s) weniger als {}: {} gegen {} Schaden pro Energie, im Schnitt nur {} Ticks pro Auftragung. Nur bei Gegnern setzen, die länger leben.",
                    a.name,
                    de(avg_fight, 0),
                    best.0.name,
                    de(*dpe, 2),
                    de(best.2, 2),
                    de(tpa, 1)
                ));
            } else {
                tipps.push(format!(
                    "{} lohnt sich: {} Schaden pro Energie (inkl. Ticks), mehr als {} ({}). Früh im Kampf setzen.",
                    a.name,
                    de(*dpe, 2),
                    best.0.name,
                    de(best.2, 2)
                ));
            }
        }
        if apps >= 5 && refr as f64 / apps as f64 > 0.25 {
            tipps.push(format!(
                "{}: {} % deiner Auftragungen frischen einen noch laufenden DoT auf. Erst neu setzen, wenn er ausgelaufen ist.",
                a.name,
                de(refr as f64 * 100.0 / apps as f64, 0)
            ));
        }
    }
    o.set("dots", V::Arr(dots));

    // ---------------------------------------------------------------- Finisher
    let mut fins = Vec::new();
    for a in own.iter().filter(|a| is_finisher(a)) {
        let total: u64 = a.cp.values().map(|c| c.casts).sum();
        let low: u64 = a.cp.iter().filter(|(k, _)| **k <= 2).map(|(_, c)| c.casts).sum();
        let rows: Vec<V> = a
            .cp
            .iter()
            .map(|(cp, c)| {
                let pc = if c.casts > 0 { c.dmg / c.casts as f64 } else { 0.0 };
                let mut e = V::obj();
                e.set("comboPunkte", (*cp as u64).into())
                    .set("zauber", c.casts.into())
                    .set("schadenProZauber", r1(pc).into())
                    .set("schadenProPunkt", r1(pc / *cp as f64).into());
                e
            })
            .collect();
        let mut e = V::obj();
        e.set("id", a.id.into())
            .set("name", a.name.as_str().into())
            .set("zauber", total.into())
            .set("kosten", avg_cost(a).map(r1).into())
            .set("anteilWenigePunkte", r3(if total > 0 { low as f64 / total as f64 } else { 0.0 }).into())
            .set("jePunkte", V::Arr(rows));
        fins.push(e);
        // Daten entscheiden: lohnt es sich, Punkte zu sammeln?
        let per_cp = |k: u32| a.cp.get(&k).filter(|c| c.casts >= 2).map(|c| c.dmg / c.casts as f64 / k as f64);
        let hi = a.cp.keys().rev().find(|k| **k >= 4 && per_cp(**k).is_some()).map(|k| (*k, per_cp(*k).unwrap()));
        let lo = a.cp.keys().find(|k| **k <= 2 && per_cp(**k).is_some()).map(|k| (*k, per_cp(*k).unwrap()));
        let low_share = if total > 0 { low as f64 / total as f64 } else { 0.0 };
        match (hi, lo) {
            (Some((hk, hv)), Some((lk, lv))) if hv >= lv * 1.05 => {
                if low_share > 0.3 {
                    tipps.push(format!(
                        "{}: Punkte sammeln lohnt sich – {} CP bringen {} Schaden pro Punkt, {} CP nur {}. Du nutzt es zu {} % mit 1–2 Punkten; besser bis {} Punkte warten (außer das Ziel stirbt gleich).",
                        a.name, hk, de(hv, 0), lk, de(lv, 0), de(low_share * 100.0, 0), hk
                    ));
                }
            }
            (Some((hk, hv)), Some((lk, lv))) => {
                tipps.push(format!(
                    "{}: Bei deinen Kämpfen bringt ein Punkt bei {} CP {} Schaden, bei {} CP nur {}{}. Hohe Punkte zahlen sich nicht aus, weil die Ziele vorher sterben – für kurze Kämpfe einen direkten Finisher nehmen, {} mit vielen Punkten nur bei zähen Gegnern.",
                    a.name,
                    lk,
                    de(lv, 0),
                    hk,
                    de(hv, 0),
                    if is_dotty(a) { " (der DoT läuft nicht aus)" } else { "" },
                    a.name
                ));
            }
            _ if total >= 3 && low_share > 0.3 => {
                tipps.push(format!(
                    "{} wird zu {} % mit nur 1–2 Combo-Punkten benutzt. Für einen Vergleich fehlen noch Daten mit 4–5 Punkten.",
                    a.name,
                    de(low_share * 100.0, 0)
                ));
            }
            _ => {}
        }
    }
    o.set("finisher", V::Arr(fins));

    // ---------------------------------------------------------------- Freizaubern
    let free: Vec<&&Ab> = own.iter().filter(|a| a.free > 0 && paid(a) > 0 && resource(a) == main_res).collect();
    if !free.is_empty() {
        let used: Vec<String> = free.iter().map(|a| format!("{} ({}×)", a.name, a.free)).collect();
        if let Some(best) = builders.iter().max_by(|a, b| per_cast(a.0).partial_cmp(&per_cast(b.0)).unwrap()) {
            tipps.push(format!(
                "Kostenlose Wirkungen (z. B. nach Freizaubern) genutzt für: {}. Den meisten Schaden pro Druck macht {} ({}) – dafür aufheben.",
                used.join(", "),
                best.0.name,
                de(per_cast(best.0), 0)
            ));
        }
    }

    // ---------------------------------------------------------------- Stat-Gewichte
    let swing = own.iter().find(|a| a.id == SWING_ID).copied();
    let speed_meas = swing.and_then(|s| {
        let n = s.landed() + s.missed();
        if n > 10 {
            Some(dur / n as f64)
        } else {
            None
        }
    });
    let speed = weapon_speed(stands).or(speed_meas).unwrap_or(1.0);
    // AP-Steigung bevorzugt aus Kämpfen ohne Verbrauchsgüter
    let slope_of = |a: &Ab| clean.and_then(|c| c.abilities.get(&a.id)).and_then(|x| x.ap_slope()).or_else(|| a.ap_slope());
    let slope_clean = clean.is_some();
    let swing_slope_meas = swing.and_then(|s| slope_of(s));
    let swing_slope = swing_slope_meas.unwrap_or(speed / 14.0);
    let mut ap_w = 0.0;
    let mut ap_measured = 0usize;
    let mut ap_assumed = 0usize;
    let mut crit_w = 0.0;
    let mut melee_dps = 0.0;
    let mut miss_n = 0u64;
    let mut att_n = 0u64;
    for a in &own {
        let k = art(a, cx);
        let melee = a.id == SWING_ID || (k == "faehigkeit" && a.school == 1);
        let direct_hits = a.landed().saturating_sub(a.ticks) as f64;
        let cfac = 1.0 + crit_rate(a) * (crit_mult(a) - 1.0);
        let slope = match slope_of(a) {
            Some(s) => {
                ap_measured += 1;
                Some(s)
            }
            None if melee && direct_hits > 0.0 => {
                ap_assumed += 1;
                Some(swing_slope)
            }
            None => None,
        };
        if let Some(sl) = slope {
            ap_w += direct_hits / dur * sl.max(0.0) * mitig(a) * cfac;
        }
        if a.landed() > 0 && a.hits > 0 && (a.crits > 0 || melee) {
            let navg = a.normal_total / a.hits as f64;
            crit_w += a.landed() as f64 / dur * navg * (crit_mult(a) - 1.0) * 0.01;
        }
        if melee {
            melee_dps += a.total / dur;
            miss_n += a.misses.get("MISS").copied().unwrap_or(0);
            att_n += a.landed() + a.missed();
        }
    }
    let miss_rate = if att_n > 0 { miss_n as f64 / att_n as f64 } else { 0.0 };
    let hit_w = if miss_rate > 0.005 { melee_dps * 0.01 / (1.0 - miss_rate).max(0.5) } else { 0.0 };
    let wdps_w = swing
        .map(|s| {
            let swings = (s.landed() as f64) / dur;
            swings * speed * mitig(s) * (1.0 + crit_rate(s) * (crit_mult(s) - 1.0))
        })
        .unwrap_or(0.0);
    let cv = conv(stands);
    let str_w = cv.ap_per_str * ap_w;
    let agi_w = cv.ap_per_agi * ap_w + cv.crit_per_agi * crit_w;
    let ap_src = if ap_measured > 0 && ap_assumed == 0 {
        "gemessen"
    } else if ap_measured > 0 {
        "teils gemessen"
    } else {
        "Annahme"
    };
    let conv_src = if cv.measured { "aus deinen Stat-Ständen" } else { "Annahme (Classic-Werte deiner Klasse)" };
    let mut stats = vec![
        ("Angriffskraft", "+1", ap_w, format!("{} (AP-Steigung {})", ap_src, if swing_slope_meas.is_some() { if slope_clean { "aus deinen Treffern ohne Verbrauchsgüter" } else { "aus deinen Treffern" } } else { "Tempo/14" })),
        ("Stärke", "+1", str_w, format!("1 Stärke = {} AP – {}", de(cv.ap_per_str, 2), conv_src)),
        ("Beweglichkeit", "+1", agi_w, format!("1 Bew. = {} AP + {} % Krit – {}", de(cv.ap_per_agi, 2), de(cv.crit_per_agi, 3), conv_src)),
        ("Krit", "+1 %", crit_w, "aus deinen Treffern und Krit-Faktor".to_string()),
        ("Trefferchance", "+1 %", hit_w, format!("nur solange du verfehlst (jetzt {} % Fehlschläge)", de(miss_rate * 100.0, 1))),
        ("Waffen-DPS", "+1", wdps_w, "nur automatische Schläge (Annahme)".to_string()),
    ];
    stats.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());
    o.set(
        "statGewichte",
        V::Arr(
            stats
                .iter()
                .map(|(n, step, w, src)| {
                    let mut e = V::obj();
                    e.set("stat", (*n).into())
                        .set("schritt", (*step).into())
                        .set("dpsPlus", r3(*w).into())
                        .set("apAequivalent", r2(if ap_w > 0.0 { w / ap_w } else { 0.0 }).into())
                        .set("quelle", src.as_str().into());
                    e
                })
                .collect(),
        ),
    );
    if ap_w > 0.0 {
        let per_point: Vec<&(&str, &str, f64, String)> = stats.iter().filter(|s| s.1 == "+1" && s.0 != "Waffen-DPS").collect();
        if let Some(top) = per_point.first() {
            tipps.push(format!(
                "Pro Punkt bringt {} am meisten (+{} DPS = {} AP). +1 % Krit ist so viel wert wie {} AP.",
                top.0,
                de(top.2, 2),
                de(top.2 / ap_w, 2),
                de(crit_w / ap_w, 0)
            ));
        }
    }
    if g.fights < 10 {
        tipps.push(format!("Erst {} Kämpfe ausgewertet – die Zahlen schwanken noch stark.", g.fights));
    }

    // ---------------------------------------------------------------- Lagerfeuer: Buffs vor dem Kampf, gewichtet mit den Stat-Gewichten
    // (Werte sind Classic-Werte – im Spiel im Tooltip prüfen; Forever kann abweichen)
    // id = Item-ID (Classic) für den AH-Preis; waffe = wirkt über den Waffenschaden (in Tiergestalt nutzlos)
    struct Opt {
        name: &'static str,
        id: u64,
        art: &'static str,
        quelle: &'static str,
        werte: &'static str,
        min_lvl: u32,
        agi: f64,
        str_: f64,
        crit: f64,
        ap: f64,
        wdmg: f64,
        muster: &'static [&'static str],
    }
    const AL: &str = "Alchemie / AH";
    const KO: &str = "Kochen / AH";
    const SK: &str = "Schmiedekunst / AH";
    const SR: &str = "Drop / AH";
    let opts = [
        Opt { name: "Gegrillter Tintenfisch", id: 13928, art: "Essen", quelle: KO, werte: "+10 Beweglichkeit", min_lvl: 35, agi: 10.0, str_: 0.0, crit: 0.0, ap: 0.0, wdmg: 0.0, muster: &["Tintenfisch"] },
        Opt { name: "Geräucherte Wüstenknödel", id: 20452, art: "Essen", quelle: KO, werte: "+20 Stärke", min_lvl: 45, agi: 0.0, str_: 20.0, crit: 0.0, ap: 0.0, wdmg: 0.0, muster: &["Wüstenknödel"] },
        Opt { name: "Elixier der geringen Beweglichkeit", id: 3390, art: "Elixier", quelle: AL, werte: "+8 Beweglichkeit", min_lvl: 18, agi: 8.0, str_: 0.0, crit: 0.0, ap: 0.0, wdmg: 0.0, muster: &["geringen Beweglichkeit", "Geringe Beweglichkeit"] },
        Opt { name: "Elixier der Beweglichkeit", id: 8949, art: "Elixier", quelle: AL, werte: "+15 Beweglichkeit", min_lvl: 27, agi: 15.0, str_: 0.0, crit: 0.0, ap: 0.0, wdmg: 0.0, muster: &["Elixier der Beweglichkeit"] },
        Opt { name: "Elixier der großen Beweglichkeit", id: 9187, art: "Elixier", quelle: AL, werte: "+25 Beweglichkeit", min_lvl: 38, agi: 25.0, str_: 0.0, crit: 0.0, ap: 0.0, wdmg: 0.0, muster: &["großen Beweglichkeit", "Große Beweglichkeit"] },
        Opt { name: "Elixier der Mungo", id: 13452, art: "Elixier", quelle: AL, werte: "+25 Beweglichkeit, +2 % Krit", min_lvl: 46, agi: 25.0, str_: 0.0, crit: 2.0, ap: 0.0, wdmg: 0.0, muster: &["Mungo"] },
        Opt { name: "Elixier der Löwenstärke", id: 2454, art: "Elixier", quelle: AL, werte: "+4 Stärke", min_lvl: 1, agi: 0.0, str_: 4.0, crit: 0.0, ap: 0.0, wdmg: 0.0, muster: &["Löwenstärke", "Stärke des Löwen"] },
        Opt { name: "Elixier der Ogerstärke", id: 3391, art: "Elixier", quelle: AL, werte: "+8 Stärke", min_lvl: 20, agi: 0.0, str_: 8.0, crit: 0.0, ap: 0.0, wdmg: 0.0, muster: &["Ogerstärke", "Stärke des Ogers"] },
        Opt { name: "Elixier der Riesen", id: 9206, art: "Elixier", quelle: AL, werte: "+25 Stärke", min_lvl: 46, agi: 0.0, str_: 25.0, crit: 0.0, ap: 0.0, wdmg: 0.0, muster: &["Riesen"] },
        Opt { name: "Winterfell-Feuerwasser", id: 12820, art: "Trank", quelle: "Drop Winterfell-Furbolgs / AH", werte: "+35 Angriffskraft", min_lvl: 45, agi: 0.0, str_: 0.0, crit: 0.0, ap: 35.0, wdmg: 0.0, muster: &["Winterfell-Feuerwasser", "Feuerwasser"] },
        Opt { name: "Rolle der Beweglichkeit II", id: 1477, art: "Rolle", quelle: SR, werte: "+9 Beweglichkeit", min_lvl: 25, agi: 9.0, str_: 0.0, crit: 0.0, ap: 0.0, wdmg: 0.0, muster: &["Beweglichkeit II"] },
        Opt { name: "Rolle der Beweglichkeit III", id: 4425, art: "Rolle", quelle: SR, werte: "+13 Beweglichkeit", min_lvl: 40, agi: 13.0, str_: 0.0, crit: 0.0, ap: 0.0, wdmg: 0.0, muster: &["Beweglichkeit III"] },
        Opt { name: "Rolle der Stärke II", id: 2289, art: "Rolle", quelle: SR, werte: "+9 Stärke", min_lvl: 25, agi: 0.0, str_: 9.0, crit: 0.0, ap: 0.0, wdmg: 0.0, muster: &["Stärke II"] },
        Opt { name: "Rolle der Stärke III", id: 4426, art: "Rolle", quelle: SR, werte: "+13 Stärke", min_lvl: 40, agi: 0.0, str_: 13.0, crit: 0.0, ap: 0.0, wdmg: 0.0, muster: &["Stärke III"] },
        Opt { name: "Schwerer Gewichtsstein", id: 3241, art: "Waffe", quelle: SK, werte: "+4 Waffenschaden (stumpf)", min_lvl: 15, agi: 0.0, str_: 0.0, crit: 0.0, ap: 0.0, wdmg: 4.0, muster: &["Beschwert (+4"] },
        Opt { name: "Robuster Gewichtsstein", id: 7965, art: "Waffe", quelle: SK, werte: "+6 Waffenschaden (stumpf)", min_lvl: 25, agi: 0.0, str_: 0.0, crit: 0.0, ap: 0.0, wdmg: 6.0, muster: &["Beschwert (+6"] },
        Opt { name: "Dichter Gewichtsstein", id: 12643, art: "Waffe", quelle: SK, werte: "+8 Waffenschaden (stumpf)", min_lvl: 35, agi: 0.0, str_: 0.0, crit: 0.0, ap: 0.0, wdmg: 8.0, muster: &["Beschwert (+8", "Gewichtsstein"] },
        Opt { name: "Robuster Wetzstein", id: 7964, art: "Waffe", quelle: SK, werte: "+6 Waffenschaden (Klinge)", min_lvl: 25, agi: 0.0, str_: 0.0, crit: 0.0, ap: 0.0, wdmg: 6.0, muster: &["Geschärft (+6"] },
        Opt { name: "Dichter Wetzstein", id: 12404, art: "Waffe", quelle: SK, werte: "+8 Waffenschaden (Klinge)", min_lvl: 35, agi: 0.0, str_: 0.0, crit: 0.0, ap: 0.0, wdmg: 8.0, muster: &["Geschärft (+8", "Wetzstein"] },
        Opt { name: "Segen der Macht (Paladin)", id: 0, art: "Gruppe", quelle: "Paladin in der Gruppe", werte: "+~85 Angriffskraft (Rang 4)", min_lvl: 1, agi: 0.0, str_: 0.0, crit: 0.0, ap: 85.0, wdmg: 0.0, muster: &["Segen der Macht"] },
        Opt { name: "Schlachtruf (Krieger)", id: 0, art: "Gruppe", quelle: "Krieger in der Gruppe", werte: "+~110 Angriffskraft (Rang 5)", min_lvl: 1, agi: 0.0, str_: 0.0, crit: 0.0, ap: 110.0, wdmg: 0.0, muster: &["Schlachtruf"] },
        Opt { name: "Mal der Wildnis (eigen)", id: 0, art: "Eigen", quelle: "Druide", werte: "+~12 alle Werte (Rang 5)", min_lvl: 1, agi: 12.0, str_: 12.0, crit: 0.0, ap: 0.0, wdmg: 0.0, muster: &["Mal der Wildnis", "Gabe der Wildnis"] },
    ];
    // Tiergestalt: Waffenschaden zählt nicht (Wetz-/Gewichtsstein, „Schlag“-Verzauberung bringen nichts)
    let cur_info = stands.and_then(|s| s.timeline.last().and_then(|(_, id, _)| s.info.get(id)));
    let class = cur_info.and_then(|i| i.get("class")).and_then(|x| x.as_str()).unwrap_or("");
    let feral = class == "DRUID" && (main_res == "Energie" || main_res == "Wut");
    let wdmg_dps = |d: f64| if feral { 0.0 } else { d / speed.max(0.1) * wdps_w };
    let preis = |id: u64| -> V {
        stands.and_then(|s| s.preise.get(&id)).map(|p| V::Num(p.round())).unwrap_or(V::Null)
    };
    let lvl = stands
        .and_then(|s| s.timeline.last())
        .and_then(|(_, id, l)| l.or_else(|| stands.and_then(|s| s.info.get(id)).and_then(|i| i.get("stats")).and_then(|x| x.get("level")).and_then(|x| x.as_f64()).map(|x| x as u32)));
    let mut camp: Vec<(f64, V)> = Vec::new();
    for op in &opts {
        let dps = op.agi * agi_w + op.str_ * str_w + op.crit * crit_w + op.ap * ap_w + wdmg_dps(op.wdmg);
        // Klammern ignorieren: Forever schreibt „Beschwert +8“, Classic „Beschwert (+8 Schaden)“
        let norm = |x: &str| x.replace('(', "");
        let active = seen_buffs.iter().any(|b| op.muster.iter().any(|m| norm(b).contains(&norm(m))));
        let mut e = V::obj();
        e.set("name", op.name.into())
            .set("id", if op.id > 0 { V::Num(op.id as f64) } else { V::Null })
            .set("quelle", op.quelle.into())
            .set("preis", if op.id > 0 { preis(op.id) } else { V::Null })
            .set("hinweis", if feral && op.wdmg > 0.0 { V::Str("in Tiergestalt nutzlos (Waffenschaden zählt nicht)".into()) } else { V::Null })
            .set("art", op.art.into())
            .set("werte", op.werte.into())
            .set("abLevel", (op.min_lvl as u64).into())
            .set("dpsPlus", r2(dps).into())
            .set("gesehen", active.into())
            .set("passtZumLevel", lvl.map(|l| l >= op.min_lvl).into());
        camp.push((dps, e));
    }
    camp.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let mut camp_tips = Vec::new();
    let usable: Vec<&(f64, V)> = camp.iter().filter(|(_, e)| !matches!(e.get("passtZumLevel"), Some(V::Bool(false)))).collect();
    let top: Vec<String> = usable
        .iter()
        .filter(|(_, e)| matches!(e.get("art").and_then(|x| x.as_str()), Some("Essen") | Some("Elixier") | Some("Waffe")))
        .take(3)
        .map(|(d, e)| format!("{} ({}, +{} DPS)", e.get("name").and_then(|x| x.as_str()).unwrap_or(""), e.get("werte").and_then(|x| x.as_str()).unwrap_or(""), de(*d, 1)))
        .collect();
    if !top.is_empty() {
        camp_tips.push(format!("Am Lagerfeuer/vor dem Kampf lohnt am meisten: {}.", top.join(", ")));
    }
    let missing: Vec<String> = usable
        .iter()
        .filter(|(_, e)| matches!(e.get("gesehen"), Some(V::Bool(false))))
        .filter(|(_, e)| matches!(e.get("art").and_then(|x| x.as_str()), Some("Essen") | Some("Elixier")))
        .take(2)
        .map(|(_, e)| e.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string())
        .collect();
    if !missing.is_empty() && !seen_buffs.iter().any(|b| b.contains("Satt") || b.contains("Wohlgenährt") || b.contains("Elixier")) {
        camp_tips.push(format!("In deinen Kämpfen war weder Essen- noch Elixier-Buff aktiv – z. B. {} kochen bzw. mitnehmen.", missing.join(" oder ")));
    }
    camp_tips.push("Werte sind Classic-Werte – im Spiel im Tooltip prüfen, Forever kann abweichen. Die DPS kommen aus deinen Stat-Gewichten.".to_string());
    let mut lf = V::obj();
    lf.set("optionen", V::Arr(camp.into_iter().map(|x| x.1).collect()))
        .set("tipps", V::Arr(camp_tips.into_iter().map(V::Str).collect()))
        .set("level", lvl.map(|x| x as u64).into());
    o.set("lagerfeuer", lf);

    // ---------------------------------------------------------------- Kombi: welche Buffs zusammen das meiste bringen
    // Je Gruppe höchstens eins (ein Essen, ein Beweglichkeits- und ein Stärke-Elixier, eine Rolle je Wert,
    // ein Stein, ein Lagerbonus). Zusätzlich: Buffs, die laut Buff-Aufnahmen nie gleichzeitig aktiv waren.
    struct KOpt {
        name: String,
        gruppe: String,
        dps: f64,
        preis: Option<f64>,
        dauer: f64,
        quelle: String,
        muster: Vec<String>,
        /// gleiche Marke = stapelt nicht (z. B. „alle Werte %“: Segen der Könige und Lagerbonus)
        tag: Option<&'static str>,
    }
    let mut kopts: Vec<KOpt> = Vec::new();
    for op in &opts {
        let gruppe = match op.art {
            "Essen" => "Essen",
            "Elixier" if op.agi > 0.0 => "Elixier (Beweglichkeit)",
            "Elixier" => "Elixier (Stärke)",
            "Rolle" if op.agi > 0.0 => "Rolle (Beweglichkeit)",
            "Rolle" => "Rolle (Stärke)",
            "Trank" => "Trank",
            "Waffe" => "Waffe",
            _ => continue, // Gruppen-Buffs kann man nicht kaufen
        };
        if lvl.map(|l| l < op.min_lvl).unwrap_or(false) {
            continue;
        }
        let dps = op.agi * agi_w + op.str_ * str_w + op.crit * crit_w + op.ap * ap_w + wdmg_dps(op.wdmg);
        if dps <= 0.05 {
            continue;
        }
        let dauer = match op.art {
            "Essen" => 900.0,
            "Trank" => 1200.0,
            "Rolle" | "Waffe" => 1800.0,
            _ => 3600.0,
        };
        kopts.push(KOpt {
            name: op.name.to_string(),
            gruppe: gruppe.to_string(),
            dps,
            preis: if op.id > 0 { stands.and_then(|s| s.preise.get(&op.id)).copied() } else { None },
            dauer,
            quelle: op.quelle.to_string(),
            muster: op.muster.iter().map(|m| m.to_string()).collect(),
            tag: None,
        });
    }
    // Segen der Könige (SDK, Paladin): +10 % alle Werte – stapelt nicht mit Lagerboni auf alle Werte
    let st_now = cur_info.and_then(|i| i.get("stats"));
    let stv = |k: &str| st_now.and_then(|x| x.get(k)).and_then(|x| x.as_f64()).unwrap_or(0.0);
    let stats_dps = stv("agility") * agi_w + stv("strength") * str_w;
    if stats_dps > 0.0 {
        kopts.push(KOpt {
            name: "Segen der Könige (Paladin)".into(),
            gruppe: "Segen der Könige".into(),
            dps: stats_dps * 0.10,
            preis: None,
            dauer: 3600.0,
            quelle: "Paladin in der Gruppe".into(),
            muster: vec!["Segen der Könige".into(), "Großer Segen der Könige".into()],
            tag: Some("Werte %"),
        });
    }
    // Lagerboni aus allen gesehenen „Lagervorteile“-Texten (das Spiel listet die aktiven Boni im Tooltip)
    let base_dps = g.total / dur;
    let cur_ap = cur_info.and_then(|i| i.get("stats")).and_then(|x| x.get("attackPower")).and_then(|x| x.as_f64()).unwrap_or(0.0);
    let mut camp_seen: Vec<String> = Vec::new();
    if let Some(s) = stands {
        let mut texts: Vec<&String> = Vec::new();
        for (id, list) in &s.buff_text_hist {
            if s.buff_text.get(id).map(|_| true).unwrap_or(true) {
                texts.extend(list.iter());
            }
        }
        for (_, t) in &s.buff_text {
            texts.push(t);
        }
        for t in texts {
            if !t.contains("Lagerboni") && !t.contains("Lagervorteil") {
                continue;
            }
            for (name, dps, all_stats) in parse_camp(t, base_dps, cur_ap, ap_w, agi_w, str_w, crit_w, stats_dps) {
                if !kopts.iter().any(|k| k.name == name) {
                    camp_seen.push(name.clone());
                    kopts.push(KOpt { name: name.clone(), gruppe: "Lagerbonus".into(), dps, preis: None, dauer: 3600.0, quelle: "Lagerfeuer + Lagerobjekt".into(), muster: vec![name], tag: if all_stats { Some("Werte %") } else { None } });
                }
            }
        }
    }
    // Ausschlüsse aus den Buff-Aufnahmen: beide oft gesehen, aber nie zusammen
    let mut never: Vec<(String, String)> = Vec::new();
    if let Some(s) = stands {
        let watch = |n: &str| crate::report::is_consumable(0, n) || crate::report::is_camp(n);
        let mut cnt: std::collections::BTreeMap<String, u32> = Default::default();
        let mut pair: std::collections::BTreeSet<(String, String)> = Default::default();
        for (_, list) in &s.buffs {
            let mut names: Vec<String> = list.iter().map(|x| x.1.clone()).filter(|n| watch(n)).collect();
            names.sort();
            names.dedup();
            for n in &names {
                *cnt.entry(n.clone()).or_default() += 1;
            }
            for i in 0..names.len() {
                for j in (i + 1)..names.len() {
                    pair.insert((names[i].clone(), names[j].clone()));
                }
            }
        }
        let often: Vec<&String> = cnt.iter().filter(|(_, c)| **c >= 3).map(|(n, _)| n).collect();
        for i in 0..often.len() {
            for j in (i + 1)..often.len() {
                let (a, b) = (often[i].clone(), often[j].clone());
                if a != b && !pair.contains(&(a.clone(), b.clone())) && !pair.contains(&(b.clone(), a.clone())) {
                    never.push((a, b));
                }
            }
        }
    }
    let matches = |k: &KOpt, buff: &str| k.muster.iter().any(|m| buff.replace('(', "").contains(&m.replace('(', "")));
    let excl = |a: &KOpt, b: &KOpt| -> bool {
        a.gruppe == b.gruppe || (a.tag.is_some() && a.tag == b.tag) || never.iter().any(|(x, y)| (matches(a, x) && matches(b, y)) || (matches(a, y) && matches(b, x)))
    };
    // je Gruppe die besten 4, dann alle erlaubten Kombinationen durchprobieren
    let mut groups: Vec<String> = kopts.iter().map(|k| k.gruppe.clone()).collect();
    groups.sort();
    groups.dedup();
    let mut by_g: Vec<Vec<usize>> = Vec::new();
    for gname in &groups {
        let mut idx: Vec<usize> = (0..kopts.len()).filter(|i| &kopts[*i].gruppe == gname).collect();
        idx.sort_by(|a, b| kopts[*b].dps.partial_cmp(&kopts[*a].dps).unwrap());
        idx.truncate(4);
        by_g.push(idx);
    }
    let mut combos: Vec<(f64, Vec<usize>)> = Vec::new();
    fn walk(gi: usize, by_g: &[Vec<usize>], cur: &mut Vec<usize>, ok: &dyn Fn(&[usize], usize) -> bool, out: &mut Vec<Vec<usize>>) {
        if gi == by_g.len() {
            if !cur.is_empty() {
                out.push(cur.clone());
            }
            return;
        }
        walk(gi + 1, by_g, cur, ok, out);
        for &i in &by_g[gi] {
            if ok(cur, i) {
                cur.push(i);
                walk(gi + 1, by_g, cur, ok, out);
                cur.pop();
            }
        }
    }
    let ok = |cur: &[usize], i: usize| cur.iter().all(|&j| !excl(&kopts[j], &kopts[i]));
    let mut all_c: Vec<Vec<usize>> = Vec::new();
    walk(0, &by_g, &mut Vec::new(), &ok, &mut all_c);
    for c in all_c {
        let d: f64 = c.iter().map(|&i| kopts[i].dps).sum();
        combos.push((d, c));
    }
    combos.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap().then(a.1.len().cmp(&b.1.len())));
    let cost = |c: &[usize]| -> (f64, bool) {
        let mut sum = 0.0;
        let mut full = true;
        for &i in c {
            match kopts[i].preis {
                Some(p) => sum += p * 3600.0 / kopts[i].dauer,
                // kostenlos: Lagerboni und Segen der Könige (Paladin)
                None if kopts[i].gruppe == "Lagerbonus" || kopts[i].gruppe == "Segen der Könige" => {}
                None => full = false,
            }
        }
        (sum, full)
    };
    let kv = |d: f64, c: &[usize], label: &str| -> V {
        let (k, full) = cost(c);
        let mut e = V::obj();
        e.set("art", label.into())
            .set("dpsPlus", r2(d).into())
            .set("prozent", if base_dps > 0.0 { r3(d / base_dps).into() } else { V::Null })
            .set("kostenProStunde", if k > 0.0 { V::Num(k.round()) } else { V::Null })
            .set("preiseVollstaendig", full.into())
            .set(
                "teile",
                V::Arr(
                    c.iter()
                        .map(|&i| {
                            let mut t = V::obj();
                            t.set("name", kopts[i].name.as_str().into())
                                .set("gruppe", kopts[i].gruppe.as_str().into())
                                .set("dpsPlus", r2(kopts[i].dps).into())
                                .set("quelle", kopts[i].quelle.as_str().into())
                                .set("preis", kopts[i].preis.map(|p| V::Num(p.round())).unwrap_or(V::Null));
                            t
                        })
                        .collect(),
                ),
            );
        e
    };
    let mut kl = Vec::new();
    if let Some((d, c)) = combos.first() {
        kl.push(kv(*d, c, "Maximum"));
        // bestes Preis-Leistungs-Verhältnis: mind. 60 % des Maximums, alle Preise bekannt
        let best = *d;
        if let Some((d2, c2)) = combos
            .iter()
            .filter(|(x, c)| *x >= 0.6 * best && cost(c).1 && cost(c).0 > 0.0)
            .min_by(|a, b| (cost(&a.1).0 / a.0).partial_cmp(&(cost(&b.1).0 / b.0)).unwrap())
        {
            if c2 != c {
                kl.push(kv(*d2, c2, "Preis-Leistung"));
            }
        }
        // ohne Kosten: nur Lagerboni (und was nichts kostet)
        if let Some((d3, c3)) = combos.iter().find(|(_, c)| c.iter().all(|&i| kopts[i].gruppe == "Lagerbonus" || kopts[i].gruppe == "Segen der Könige")) {
            kl.push(kv(*d3, c3, "Kostenlos"));
        }
        for (d4, c4) in combos.iter().skip(1).take(4) {
            kl.push(kv(*d4, c4, "Alternative"));
        }
    }
    let mut regeln: Vec<String> = vec![
        "Je Gruppe nur eins: ein Essen, ein Beweglichkeits- und ein Stärke-Elixier, eine Rolle je Wert, ein Trank, ein Stein, ein Lagerbonus.".into(),
        "Segen der Könige (+10 % alle Werte) stapelt nicht mit einem Lagerbonus auf alle Werte (z. B. Fischglas).".into(),
    ];
    for (a, b) in never.iter().filter(|(a, b)| kopts.iter().any(|k| matches(k, a)) && kopts.iter().any(|k| matches(k, b))) {
        regeln.push(format!("Nie gleichzeitig gesehen: {} und {} (aus deinen Buff-Aufnahmen).", a, b));
    }
    if feral {
        regeln.push("Tiergestalt: Wetz-/Gewichtssteine bringen nichts und fehlen in den Kombis.".into());
    }
    let mut kb = V::obj();
    kb.set("liste", V::Arr(kl))
        .set("regeln", V::Arr(regeln.into_iter().map(V::Str).collect()))
        .set("lagerboni", V::Arr(camp_seen.into_iter().map(V::Str).collect()))
        .set("grundDps", r1(base_dps).into())
        .set(
            "hinweis",
            "DPS-Plus aus deinen Stat-Gewichten (Classic-Werte der Verbrauchsgüter), Prozent-Boni auf deinen Schnitt gerechnet. Kosten je Stunde aus den AH-Preisen von „Was letzte Preis?“. Lagerboni kennt das Tool erst, wenn das Addon den Tooltip von „Lagervorteile“ gelesen hat.".into(),
        );
    o.set("kombis", kb);

    // ---------------------------------------------------------------- Bausteine für den Gruppen-Buff-Berater (Web rechnet die Kombis)
    // Tank-Wert (Bär): 1 = 1 Ausdauer (gleiche Richtwerte wie `gewichteBaer` in items.rs)
    let tank_of = |agi: f64, str_: f64, ap: f64, crit: f64, sta: f64| agi * 0.3 + str_ * 0.08 + ap * 0.04 + crit * 0.4 + sta;
    let l = lvl.unwrap_or(60);
    let rank = |t: &[(u32, f64)]| t.iter().filter(|(ab, _)| l >= *ab).map(|(_, v)| *v).last().unwrap_or(0.0);
    let mut bo: Vec<V> = Vec::new();
    let opt_v = |name: &str, gruppe: &str, tag: Option<&str>, dps: f64, tank: f64, preis: Option<f64>, dauer: f64, quelle: &str, art: &str, klasse: Option<&str>, nur_gruppe: bool, wirkung: &str| -> V {
        let mut e = V::obj();
        e.set("name", name.into())
            .set("gruppe", gruppe.into())
            .set("tag", tag.map(|t| V::Str(t.into())).unwrap_or(V::Null))
            .set("dps", r2(dps).into())
            .set("dpsTank", r2(tank).into())
            .set("preis", preis.map(|p| V::Num(p.round())).unwrap_or(V::Null))
            .set("dauer", dauer.into())
            .set("quelle", quelle.into())
            .set("art", art.into())
            .set("klasse", klasse.map(|k| V::Str(k.into())).unwrap_or(V::Null))
            .set("nurGruppe", nur_gruppe.into())
            .set("wirkung", wirkung.into());
        e
    };
    for k in &kopts {
        if k.gruppe == "Segen der Könige" {
            continue; // kommt unten als Klassenbuff
        }
        let op = opts.iter().find(|o| o.name == k.name);
        let tank = op.map(|o| tank_of(o.agi, o.str_, o.ap, o.crit, 0.0)).unwrap_or(0.0);
        let (art, wirkung) = if k.gruppe == "Lagerbonus" {
            ("lager", if k.tag == Some("Werte %") { "werte%" } else { "schaden%" })
        } else {
            ("verbrauch", if op.map(|o| o.ap > 0.0).unwrap_or(false) { "ap" } else { "stat" })
        };
        bo.push(opt_v(&k.name, &k.gruppe, k.tag, k.dps, tank, k.preis, k.dauer, &k.quelle, art, None, false, wirkung));
    }
    // Klassenbuffs (Classic-Werte, Rang nach Level)
    let ap_bs = rank(&[(1, 20.0), (12, 40.0), (22, 57.0), (32, 93.0), (42, 138.0), (52, 193.0), (60, 232.0)]);
    let ap_bom = rank(&[(4, 20.0), (12, 35.0), (22, 55.0), (32, 85.0), (42, 115.0), (52, 155.0), (60, 185.0)]);
    let motw = rank(&[(10, 2.0), (20, 4.0), (30, 6.0), (40, 8.0), (50, 10.0), (60, 12.0)]);
    let soe = rank(&[(10, 10.0), (24, 20.0), (38, 36.0), (52, 61.0)]);
    let goa = rank(&[(42, 43.0), (56, 67.0)]);
    let tsa = rank(&[(40, 100.0), (50, 150.0), (60, 200.0)]);
    let fort = rank(&[(1, 3.0), (12, 8.0), (24, 20.0), (36, 32.0), (48, 43.0), (60, 54.0)]);
    let (sta_now, agi_now, str_now) = (stv("stamina"), stv("agility"), stv("strength"));
    let pal = "Segen (Paladin)";
    if l >= 20 {
        bo.push(opt_v("Segen der Könige", pal, Some("Werte %"), stats_dps * 0.10, tank_of(agi_now * 0.1, str_now * 0.1, 0.0, 0.0, sta_now * 0.1), None, 3600.0, "Paladin", "klasse", Some("PALADIN"), false, "werte%"));
    }
    if ap_bom > 0.0 {
        bo.push(opt_v(&format!("Segen der Macht (+{} AP)", ap_bom), pal, None, ap_bom * ap_w, tank_of(0.0, 0.0, ap_bom, 0.0, 0.0), None, 3600.0, "Paladin", "klasse", Some("PALADIN"), false, "ap"));
    }
    if ap_bs > 0.0 {
        bo.push(opt_v(&format!("Schlachtruf (+{} AP)", ap_bs), "Schlachtruf", None, ap_bs * ap_w, tank_of(0.0, 0.0, ap_bs, 0.0, 0.0), None, 120.0, "Krieger", "klasse", Some("WARRIOR"), false, "ap"));
    }
    if motw > 0.0 {
        bo.push(opt_v(&format!("Mal der Wildnis (+{} Werte)", motw), "Mal der Wildnis", None, motw * (agi_w + str_w), tank_of(motw, motw, 0.0, 0.0, motw), None, 1800.0, "Druide", "klasse", Some("DRUID"), false, "stat"));
    }
    if soe > 0.0 {
        bo.push(opt_v(&format!("Totem der Stärke der Erde (+{} Stä)", soe), "Erdtotem", None, soe * str_w, tank_of(0.0, soe, 0.0, 0.0, 0.0), None, 120.0, "Schamane", "klasse", Some("SHAMAN"), true, "stat"));
    }
    if goa > 0.0 {
        bo.push(opt_v(&format!("Totem der Anmut der Luft (+{} Bew)", goa), "Lufttotem", None, goa * agi_w, tank_of(goa, 0.0, 0.0, 0.0, 0.0), None, 120.0, "Schamane", "klasse", Some("SHAMAN"), true, "stat"));
    }
    if l >= 32 && !feral {
        bo.push(opt_v("Totem des Windzorns", "Lufttotem", None, base_dps * 0.10, 0.0, None, 120.0, "Schamane", "klasse", Some("SHAMAN"), true, "schaden%"));
    }
    if tsa > 0.0 {
        bo.push(opt_v(&format!("Aura des Volltreffers (+{} AP)", tsa), "Volltreffer", None, tsa * ap_w, tank_of(0.0, 0.0, tsa, 0.0, 0.0), None, 3600.0, "Jäger (Talent)", "klasse", Some("HUNTER"), true, "ap"));
    }
    if fort > 0.0 {
        bo.push(opt_v(&format!("Machtwort: Seelenstärke (+{} Ausd.)", fort), "Seelenstärke", None, 0.0, fort, None, 1800.0, "Priester", "klasse", Some("PRIEST"), false, "stat"));
    }
    // Ausschlüsse: feste Regeln + „nie gleichzeitig gesehen“ (als Namenspaare der Optionen)
    let mut aus: Vec<V> = Vec::new();
    let names_of = |buff: &str| -> Vec<String> { kopts.iter().filter(|k| matches(k, buff)).map(|k| k.name.clone()).collect() };
    for (a, b) in &never {
        for x in names_of(a) {
            for y in names_of(b) {
                aus.push(V::Arr(vec![V::Str(x.clone()), V::Str(y)]));
            }
        }
    }
    let mut bb = V::obj();
    bb.set("optionen", V::Arr(bo))
        .set("ausschluesse", V::Arr(aus))
        .set("grundDps", r1(base_dps).into())
        .set("tiergestalt", feral.into())
        .set(
            "regeln",
            V::Arr(vec![
                V::Str("Je Gruppe höchstens eins (Essen, Elixier je Wert, Rolle je Wert, Trank, Stein, Lagerbonus, Totem je Element).".into()),
                V::Str("Gleiche Marke stapelt nicht: „Werte %“ (Segen der Könige ↔ Lagerbonus auf alle Werte, z. B. Fischglas).".into()),
                V::Str("Ein Paladin gibt einen Segen, zwei Paladine beide. Totems und Aura des Volltreffers wirken nur in der eigenen 5er-Gruppe.".into()),
            ]),
        );
    o.set("buffBerater", bb);

    // ---------------------------------------------------------------- Dauerhafte Verzauberungen (Classic-Werte)
    // (Platz, Name, Werte, sinnvoll ab Level, Bew, Stä, Waffenschaden, Krit-%)
    let ench: [(u32, &str, &str, u32, f64, f64, f64, f64); 21] = [
        (5, "Brust – Geringe Werte", "+2 alle Werte", 15, 2.0, 2.0, 0.0, 0.0),
        (5, "Brust – Werte", "+3 alle Werte", 30, 3.0, 3.0, 0.0, 0.0),
        (5, "Brust – Große Werte", "+4 alle Werte", 45, 4.0, 4.0, 0.0, 0.0),
        (15, "Umhang – Geringe Beweglichkeit", "+3 Beweglichkeit", 25, 3.0, 0.0, 0.0, 0.0),
        (9, "Armschiene – Geringe Stärke", "+3 Stärke", 15, 0.0, 3.0, 0.0, 0.0),
        (9, "Armschiene – Stärke", "+5 Stärke", 30, 0.0, 5.0, 0.0, 0.0),
        (9, "Armschiene – Große Stärke", "+7 Stärke", 40, 0.0, 7.0, 0.0, 0.0),
        (9, "Armschiene – Überragende Stärke", "+9 Stärke", 50, 0.0, 9.0, 0.0, 0.0),
        (10, "Handschuhe – Beweglichkeit", "+5 Beweglichkeit", 35, 5.0, 0.0, 0.0, 0.0),
        (10, "Handschuhe – Stärke", "+5 Stärke", 35, 0.0, 5.0, 0.0, 0.0),
        (10, "Handschuhe – Große Beweglichkeit", "+7 Beweglichkeit", 50, 7.0, 0.0, 0.0, 0.0),
        (10, "Handschuhe – Große Stärke", "+7 Stärke", 50, 0.0, 7.0, 0.0, 0.0),
        (8, "Stiefel – Geringe Beweglichkeit", "+3 Beweglichkeit", 25, 3.0, 0.0, 0.0, 0.0),
        (8, "Stiefel – Beweglichkeit", "+5 Beweglichkeit", 40, 5.0, 0.0, 0.0, 0.0),
        (8, "Stiefel – Große Beweglichkeit", "+7 Beweglichkeit", 50, 7.0, 0.0, 0.0, 0.0),
        (16, "Waffe – Geringer Schlag", "+2 Waffenschaden", 15, 0.0, 0.0, 2.0, 0.0),
        (16, "Waffe – Schlag", "+3 Waffenschaden", 25, 0.0, 0.0, 3.0, 0.0),
        (16, "Waffe – Großer Schlag", "+4 Waffenschaden", 35, 0.0, 0.0, 4.0, 0.0),
        (16, "Waffe – Kreuzfahrer", "Proc: +100 Stärke für 15 s (≈ 25 Stärke im Schnitt)", 45, 0.0, 25.0, 0.0, 0.0),
        (16, "Waffe – Beweglichkeit", "+15 Beweglichkeit", 50, 15.0, 0.0, 0.0, 0.0),
        (16, "Zweihandwaffe – Beweglichkeit", "+25 Beweglichkeit (nur Zweihänder)", 50, 25.0, 0.0, 0.0, 0.0),
    ];
    let enchanted = |slot: u32| -> Option<f64> {
        stands.and_then(|s| s.verzauberungen.as_ref()).and_then(|v| v.get(&slot.to_string())).and_then(|x| x.as_f64())
    };
    let slot_name = |slot: u32| match slot {
        5 => "Brust",
        15 => "Rücken",
        9 => "Handgelenke",
        10 => "Hände",
        8 => "Füße",
        _ => "Waffe",
    };
    let mut ev: Vec<V> = Vec::new();
    let mut ench_tips = Vec::new();
    for slot in [16u32, 10, 5, 8, 9, 15] {
        let mut rows: Vec<(f64, V)> = Vec::new();
        for (sl, name, werte, ab, agi, str_, wd, cr) in ench.iter() {
            if *sl != slot {
                continue;
            }
            let dps = agi * agi_w + str_ * str_w + cr * crit_w + wdmg_dps(*wd);
            let mut e = V::obj();
            e.set("name", (*name).into())
                .set("werte", (*werte).into())
                .set("abLevel", (*ab as u64).into())
                .set("dpsPlus", r2(dps).into())
                .set("passtZumLevel", lvl.map(|l| l >= *ab).into())
                .set("hinweis", if feral && *wd > 0.0 { V::Str("in Tiergestalt nutzlos".into()) } else { V::Null });
            rows.push((dps, e));
        }
        rows.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        let cur = enchanted(slot);
        let best = rows.iter().find(|(_, e)| !matches!(e.get("passtZumLevel"), Some(V::Bool(false)))).map(|(d, e)| (*d, e.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string()));
        if let (Some(c), Some((d, n))) = (cur, &best) {
            if c == 0.0 && *d > 0.05 {
                ench_tips.push(format!("{} ist nicht verzaubert – z. B. {} (+{} DPS).", slot_name(slot), n, de(*d, 1)));
            }
        }
        let mut s = V::obj();
        s.set("platz", slot_name(slot).into())
            .set("slot", (slot as u64).into())
            .set("verzauberungId", cur.map(V::Num).unwrap_or(V::Null))
            .set("optionen", V::Arr(rows.into_iter().map(|x| x.1).collect()));
        ev.push(s);
    }
    if stands.map(|s| s.verzauberungen.is_none()).unwrap_or(true) {
        ench_tips.push("Welche Teile schon verzaubert sind, weiß das Tool erst nach /reload mit dem neuen Addon.".to_string());
    }
    ench_tips.push("Werte sind Classic-Werte (Verzauberkunst / AH) – im Spiel prüfen. Proc-Verzauberungen wie Kreuzfahrer stehen mit ihrem Schaden bzw. Buff unter „Procs“ und „Buffs“.".to_string());
    let mut vz = V::obj();
    vz.set("plaetze", V::Arr(ev)).set("tipps", V::Arr(ench_tips.into_iter().map(V::Str).collect())).set("tiergestalt", feral.into());
    o.set("verzauberungen", vz);
    let wts = crate::items::Weights {
        ap: ap_w,
        str_: str_w,
        agi: agi_w,
        crit_pct: crit_w,
        hit_pct: hit_w,
        wdps: wdps_w,
        miss_rate,
        ap_src: format!("{} aus deinen Treffern", ap_src),
        conv_src: conv_src.to_string(),
    };
    o.set("statPrio", crate::items::build(&wts, stands, lvl, main_res));
    let mut ti = Vec::new();
    for (i, t) in tipps.iter().enumerate() {
        let mut e = V::obj();
        e.set("text", t.as_str().into())
            .set("prio", ((if i < 2 { 1 } else if i < 5 { 2 } else { 3 }) as u64).into())
            .set("bereich", (if t.contains("Kämpfe ausgewertet") { "hinweis" } else { "rotation" }).into());
        ti.push(e);
    }
    o.set("tippsInfo", V::Arr(ti));
    o.set("tipps", V::Arr(tipps.into_iter().map(V::Str).collect()));
    let mut b = V::obj();
    b.set("kaempfe", g.fights.into())
        .set("dauer", r1(g.dur).into())
        .set("waffenTempo", r2(speed).into())
        .set("fehlschlagQuote", r3(miss_rate).into());
    o.set("grundlage", b);
    o
}

/// Lagerboni aus dem Tooltip von „Lagervorteile“ lesen, z. B.
/// "Erhält die folgenden Lagerboni: Fischglas: Schaden um 8% erhöht. Trommel: Angriffskraft um 20 erhöht."
/// Liefert (Name, DPS-Plus) je erkanntem Bonus.
/// `stats_dps`: DPS-Wert deiner Grundwerte (Bew. × Gewicht + Stä. × Gewicht) für „alle Werte um x %“.
/// Drittes Feld: true = Bonus auf alle Werte (stapelt nicht mit Segen der Könige).
pub fn parse_camp(t: &str, base_dps: f64, ap: f64, ap_w: f64, agi_w: f64, str_w: f64, crit_w: f64, stats_dps: f64) -> Vec<(String, f64, bool)> {
    let body = t.split_once("Lagerboni:").map(|x| x.1).unwrap_or(t);
    let mut out = Vec::new();
    for raw in body.split(['.', ';', '\n']) {
        let part = raw.trim();
        if part.is_empty() {
            continue;
        }
        let (name, eff) = match part.split_once(':') {
            Some((n, e)) => (n.trim().to_string(), e.trim()),
            None => (part.to_string(), part),
        };
        let num = |s: &str| -> Option<f64> {
            let mut buf = String::new();
            let mut found = None;
            for ch in s.chars() {
                if ch.is_ascii_digit() || ((ch == ',' || ch == '.') && !buf.is_empty()) {
                    buf.push(if ch == ',' { '.' } else { ch });
                } else if !buf.is_empty() {
                    found = buf.trim_end_matches('.').parse().ok();
                    break;
                }
            }
            found.or_else(|| buf.trim_end_matches('.').parse().ok())
        };
        let pct = eff.contains('%');
        let v = match num(eff) {
            Some(v) => v,
            None => continue,
        };
        // Fischglas: laut Spielern wie Segen der Könige (Prozent auf Werte) – stapelt nicht damit
        let all_stats = pct && (eff.contains("Werte") || eff.contains("Attribute") || (name.contains("Fischglas") && !eff.contains("Schaden")));
        let dps = if all_stats {
            stats_dps * v / 100.0
        } else if eff.contains("Schaden") && pct {
            base_dps * v / 100.0
        } else if eff.contains("Angriffskraft") {
            if pct { ap * v / 100.0 * ap_w } else { v * ap_w }
        } else if eff.contains("Beweglichkeit") && !pct {
            v * agi_w
        } else if eff.contains("Stärke") && !pct {
            v * str_w
        } else if (eff.contains("kritisch") || eff.contains("Krit")) && pct {
            v * crit_w
        } else if (eff.contains("Tempo") || eff.contains("Angriffsgeschwindigkeit")) && pct {
            base_dps * v / 100.0
        } else {
            continue;
        };
        let label = if name.len() > 40 { format!("Lagerbonus {}", out.len() + 1) } else { name };
        out.push((label, dps, all_stats));
    }
    out
}
