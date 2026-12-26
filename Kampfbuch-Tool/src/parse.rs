//! Zeilen des Kampflogs zerlegen: Zeitstempel + kommagetrennte Felder.
//!
//! Formate (je nach Client):
//!   `11/21 20:15:03.123  SWING_DAMAGE,...`            (Classic, ohne Jahr)
//!   `11/21/2026 20:15:03.1234-5  SWING_DAMAGE,...`    (neuere Clients, mit Jahr und Zeitzone)
//! Zeiten werden als "naive Ortszeit" in Sekunden geführt (ohne Zeitzone), damit sie direkt mit den
//! Zeitstempeln des Addons (date("%Y%m%d%H%M%S")) vergleichbar sind.

/// Tage seit 1970-01-01 für ein Datum (proleptisch gregorianisch)
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// naive Sekunden -> "2026-11-21 20:15:03"
pub fn fmt_time(t: f64) -> String {
    let s = t.floor() as i64;
    let days = s.div_euclid(86400);
    let rem = s.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, m, d, rem / 3600, (rem / 60) % 60, rem % 60)
}

/// "20261121201503" (Addon-Format) -> naive Sekunden
pub fn parse_compact(s: &str) -> Option<f64> {
    if s.len() < 14 || !s.bytes().take(14).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = |a: usize, b: usize| s[a..b].parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (n(0, 4)?, n(4, 6)?, n(6, 8)?, n(8, 10)?, n(10, 12)?, n(12, 14)?);
    Some((days_from_civil(y, mo as u32, d as u32) * 86400 + h * 3600 + mi * 60 + se) as f64)
}

/// Zeitstempel am Zeilenanfang. `year` wird benutzt, wenn die Zeile keines hat.
pub fn parse_ts(ts: &str, year: i64) -> Option<f64> {
    let mut it = ts.split_whitespace();
    let date = it.next()?;
    let time = it.next()?;
    let dp: Vec<&str> = date.split('/').collect();
    if dp.len() < 2 {
        return None;
    }
    let m: u32 = dp[0].parse().ok()?;
    let d: u32 = dp[1].parse().ok()?;
    let y: i64 = if dp.len() >= 3 { dp[2].parse().ok()? } else { year };
    // Zeitzone am Ende abschneiden ("...4001-5" / "+1")
    let t = {
        let b = time.as_bytes();
        let mut end = b.len();
        for (i, c) in b.iter().enumerate().skip(6) {
            if *c == b'-' || *c == b'+' {
                end = i;
                break;
            }
        }
        &time[..end]
    };
    let tp: Vec<&str> = t.split(':').collect();
    if tp.len() != 3 {
        return None;
    }
    let h: f64 = tp[0].parse().ok()?;
    let mi: f64 = tp[1].parse().ok()?;
    let s: f64 = tp[2].parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d) as f64 * 86400.0 + h * 3600.0 + mi * 60.0 + s)
}

/// Felder trennen: Kommas außerhalb von "..." und [] / ()
pub fn split_fields(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut q = false;
    let mut depth = 0i32;
    for c in s.chars() {
        match c {
            '"' => {
                q = !q;
            }
            '[' | '(' if !q => {
                depth += 1;
                cur.push(c);
            }
            ']' | ')' if !q => {
                depth -= 1;
                cur.push(c);
            }
            ',' if !q && depth <= 0 => {
                out.push(std::mem::take(&mut cur));
            }
            '\r' | '\n' => {}
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

#[derive(Clone)]
pub struct Line {
    pub t: f64,
    pub f: Vec<String>,
}

pub fn parse_line(line: &str, year: i64) -> Option<Line> {
    // Zeitstempel und Ereignis sind durch zwei Leerzeichen getrennt
    let pos = line.find("  ")?;
    let t = parse_ts(&line[..pos], year)?;
    let f = split_fields(line[pos..].trim());
    if f.is_empty() {
        return None;
    }
    Some(Line { t, f })
}

pub fn hex(s: &str) -> u64 {
    let s = s.trim();
    let s = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
    u64::from_str_radix(s, 16).unwrap_or(0)
}

pub fn is_float(s: &str) -> bool {
    s.contains('.') && s.parse::<f64>().is_ok()
}
pub fn is_int(s: &str) -> bool {
    !s.is_empty() && s.parse::<i64>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zeit() {
        let a = parse_ts("11/21 20:15:03.250", 2026).unwrap();
        let b = parse_ts("11/21/2026 20:15:03.2500-5", 0).unwrap();
        assert!((a - b).abs() < 1e-6);
        assert_eq!(fmt_time(a), "2026-11-21 20:15:03");
        assert_eq!(parse_compact("20261121201503").unwrap(), a.floor());
    }
    #[test]
    fn felder() {
        let f = split_fields("SPELL_DAMAGE,Player-1,\"Heldin, die Katze\",0x511,[1,2],(3,4),nil");
        assert_eq!(f.len(), 7);
        assert_eq!(f[2], "Heldin, die Katze");
        assert_eq!(f[4], "[1,2]");
    }
}
