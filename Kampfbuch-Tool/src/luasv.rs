//! Liest SavedVariables-Dateien (Lua-Tabellen-Literale), wie WoW sie schreibt.
use crate::value::V;

struct P<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        loop {
            while self.i < self.s.len() && (self.s[self.i] as char).is_whitespace() {
                self.i += 1;
            }
            if self.s[self.i..].starts_with(b"--") {
                // Kommentar (auch --[[ ]])
                if self.s[self.i..].starts_with(b"--[[") {
                    match find(&self.s[self.i..], b"]]") {
                        Some(p) => self.i += p + 2,
                        None => self.i = self.s.len(),
                    }
                } else {
                    while self.i < self.s.len() && self.s[self.i] != b'\n' {
                        self.i += 1;
                    }
                }
                continue;
            }
            break;
        }
    }
    fn peek(&self) -> u8 {
        if self.i < self.s.len() {
            self.s[self.i]
        } else {
            0
        }
    }
    fn ident(&mut self) -> String {
        let st = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_') {
            self.i += 1;
        }
        String::from_utf8_lossy(&self.s[st..self.i]).into_owned()
    }
    fn string(&mut self) -> Result<String, String> {
        let q = self.s[self.i];
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        while self.i < self.s.len() {
            let c = self.s[self.i];
            if c == q {
                self.i += 1;
                return Ok(String::from_utf8_lossy(&out).into_owned());
            }
            if c == b'\\' {
                self.i += 1;
                let e = self.peek();
                self.i += 1;
                match e {
                    b'n' => out.push(b'\n'),
                    b't' => out.push(b'\t'),
                    b'r' => out.push(b'\r'),
                    b'\n' => out.push(b'\n'),
                    b'0'..=b'9' => {
                        let mut n: u32 = (e - b'0') as u32;
                        for _ in 0..2 {
                            let d = self.peek();
                            if d.is_ascii_digit() {
                                n = n * 10 + (d - b'0') as u32;
                                self.i += 1;
                            } else {
                                break;
                            }
                        }
                        out.push(n as u8);
                    }
                    x => out.push(x),
                }
                continue;
            }
            out.push(c);
            self.i += 1;
        }
        Err("Zeichenkette nicht beendet".into())
    }
    fn number(&mut self) -> Result<f64, String> {
        let st = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || b".-+".contains(&self.s[self.i])) {
            self.i += 1;
        }
        let t = String::from_utf8_lossy(&self.s[st..self.i]).into_owned();
        if let Some(h) = t.strip_prefix("0x") {
            return i64::from_str_radix(h, 16).map(|n| n as f64).map_err(|e| e.to_string());
        }
        t.parse::<f64>().map_err(|_| format!("Zahl? {}", t))
    }
    fn value(&mut self) -> Result<V, String> {
        self.ws();
        match self.peek() {
            b'{' => self.table(),
            b'"' | b'\'' => Ok(V::Str(self.string()?)),
            b'-' | b'0'..=b'9' | b'.' => Ok(V::Num(self.number()?)),
            _ => {
                let id = self.ident();
                match id.as_str() {
                    "true" => Ok(V::Bool(true)),
                    "false" => Ok(V::Bool(false)),
                    "nil" => Ok(V::Null),
                    "" => Err(format!("unerwartetes Zeichen bei {}", self.i)),
                    _ => Ok(V::Null),
                }
            }
        }
    }
    fn table(&mut self) -> Result<V, String> {
        self.i += 1; // {
        let mut pos: Vec<V> = Vec::new();
        let mut keyed: Vec<(String, V)> = Vec::new();
        loop {
            self.ws();
            if self.peek() == b'}' {
                self.i += 1;
                break;
            }
            if self.peek() == 0 {
                return Err("Tabelle nicht beendet".into());
            }
            if self.peek() == b'[' {
                self.i += 1;
                let k = self.value()?;
                self.ws();
                if self.peek() != b']' {
                    return Err("] erwartet".into());
                }
                self.i += 1;
                self.ws();
                if self.peek() != b'=' {
                    return Err("= erwartet".into());
                }
                self.i += 1;
                let v = self.value()?;
                let ks = match k {
                    V::Str(s) => s,
                    V::Num(n) => {
                        if n.fract() == 0.0 {
                            format!("{}", n as i64)
                        } else {
                            n.to_string()
                        }
                    }
                    V::Bool(b) => b.to_string(),
                    _ => continue,
                };
                keyed.push((ks, v));
            } else {
                // name = wert   oder   positionaler Wert
                let save = self.i;
                let id = if self.peek().is_ascii_alphabetic() || self.peek() == b'_' { self.ident() } else { String::new() };
                self.ws();
                if !id.is_empty() && self.peek() == b'=' {
                    self.i += 1;
                    let v = self.value()?;
                    keyed.push((id, v));
                } else {
                    self.i = save;
                    pos.push(self.value()?);
                }
            }
            self.ws();
            if self.peek() == b',' || self.peek() == b';' {
                self.i += 1;
            }
        }
        // reine Liste 1..n -> Arr
        if keyed.is_empty() {
            return Ok(V::Arr(pos));
        }
        let n = keyed.len();
        let mut is_list = pos.is_empty();
        if is_list {
            for (idx, (k, _)) in keyed.iter().enumerate() {
                if k != &(idx + 1).to_string() {
                    is_list = false;
                    break;
                }
            }
        }
        if is_list && n > 0 {
            return Ok(V::Arr(keyed.into_iter().map(|(_, v)| v).collect()));
        }
        let mut all: Vec<(String, V)> = pos.into_iter().enumerate().map(|(i, v)| ((i + 1).to_string(), v)).collect();
        all.extend(keyed);
        Ok(V::Obj(all))
    }
}

fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).position(|w| w == n)
}

/// Alle globalen Zuweisungen `Name = Wert` einer SavedVariables-Datei
pub fn parse(src: &str) -> Result<Vec<(String, V)>, String> {
    let mut p = P { s: src.as_bytes(), i: 0 };
    if src.starts_with('\u{feff}') {
        p.i = 3;
    }
    let mut out = Vec::new();
    loop {
        p.ws();
        if p.i >= p.s.len() {
            break;
        }
        let name = p.ident();
        if name.is_empty() {
            return Err(format!("Name erwartet bei {}", p.i));
        }
        p.ws();
        if p.peek() != b'=' {
            return Err("= erwartet".into());
        }
        p.i += 1;
        let v = p.value()?;
        out.push((name, v));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn liest_sv() {
        let src = "\nKampfbuchDB = {\n[\"chars\"] = {\n[\"Heldin-Realm\"] = {\n[\"timeline\"] = {\n{\n[\"lt\"] = \"20261121201503\",\n[\"id\"] = \"S1\",\n}, -- [1]\n},\n[\"x\"] = 1.5,\n[\"ok\"] = true,\n},\n},\n}\nOther = nil\n";
        let r = parse(src).unwrap();
        assert_eq!(r[0].0, "KampfbuchDB");
        let c = r[0].1.get("chars").unwrap().get("Heldin-Realm").unwrap();
        match c.get("timeline").unwrap() {
            V::Arr(a) => assert_eq!(a[0].get("id").unwrap().as_str(), Some("S1")),
            _ => panic!("keine Liste"),
        }
        assert_eq!(c.get("x").unwrap().as_f64(), Some(1.5));
    }
}
