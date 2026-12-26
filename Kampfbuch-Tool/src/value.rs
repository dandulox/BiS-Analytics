//! Kleiner Datenbaum, der sich als JSON (für Claude/Web) und als Lua-Tabelle (für das Addon) schreiben lässt.

#[derive(Clone, Debug, PartialEq)]
pub enum V {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<V>),
    Obj(Vec<(String, V)>),
}

impl V {
    pub fn obj() -> V {
        V::Obj(Vec::new())
    }
    /// Feld anhängen (nur für Obj)
    pub fn set(&mut self, k: &str, v: V) -> &mut V {
        if let V::Obj(list) = self {
            list.push((k.to_string(), v));
        }
        self
    }
    pub fn get(&self, k: &str) -> Option<&V> {
        match self {
            V::Obj(list) => list.iter().find(|(a, _)| a == k).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            V::Num(n) => Some(*n),
            V::Str(s) => s.parse().ok(),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            V::Str(s) => Some(s),
            _ => None,
        }
    }
}

impl From<f64> for V {
    fn from(n: f64) -> V {
        V::Num(n)
    }
}
impl From<u64> for V {
    fn from(n: u64) -> V {
        V::Num(n as f64)
    }
}
impl From<u32> for V {
    fn from(n: u32) -> V {
        V::Num(n as f64)
    }
}
impl From<i64> for V {
    fn from(n: i64) -> V {
        V::Num(n as f64)
    }
}
impl From<&str> for V {
    fn from(s: &str) -> V {
        V::Str(s.to_string())
    }
}
impl From<String> for V {
    fn from(s: String) -> V {
        V::Str(s)
    }
}
impl From<bool> for V {
    fn from(b: bool) -> V {
        V::Bool(b)
    }
}
impl<T: Into<V>> From<Option<T>> for V {
    fn from(o: Option<T>) -> V {
        match o {
            Some(x) => x.into(),
            None => V::Null,
        }
    }
}

fn num(n: f64) -> String {
    if !n.is_finite() {
        return "0".into();
    }
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        // 4 Nachkommastellen genügen, Nullen am Ende weg
        let s = format!("{:.4}", n);
        let s = s.trim_end_matches('0').trim_end_matches('.');
        s.to_string()
    }
}

fn json_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn to_json(v: &V, pretty: bool) -> String {
    let mut s = String::new();
    write_json(v, &mut s, pretty, 0);
    s
}

fn indent(out: &mut String, pretty: bool, d: usize) {
    if pretty {
        out.push('\n');
        for _ in 0..d {
            out.push_str("  ");
        }
    }
}

fn write_json(v: &V, out: &mut String, pretty: bool, d: usize) {
    match v {
        V::Null => out.push_str("null"),
        V::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        V::Num(n) => out.push_str(&num(*n)),
        V::Str(s) => json_str(s, out),
        V::Arr(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                indent(out, pretty, d + 1);
                write_json(x, out, pretty, d + 1);
            }
            indent(out, pretty, d);
            out.push(']');
        }
        V::Obj(o) => {
            if o.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (k, x)) in o.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                indent(out, pretty, d + 1);
                json_str(k, out);
                out.push(':');
                if pretty {
                    out.push(' ');
                }
                write_json(x, out, pretty, d + 1);
            }
            indent(out, pretty, d);
            out.push('}');
        }
    }
}

fn lua_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\{}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Lua-Ausdruck (Tabellen-Literal). Null wird als nil geschrieben; in Arrays würde das Lücken erzeugen,
/// deshalb dort als false.
pub fn to_lua(v: &V) -> String {
    let mut s = String::new();
    write_lua(v, &mut s, 0, false);
    s
}

fn write_lua(v: &V, out: &mut String, d: usize, in_arr: bool) {
    match v {
        V::Null => out.push_str(if in_arr { "false" } else { "nil" }),
        V::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        V::Num(n) => out.push_str(&num(*n)),
        V::Str(s) => lua_str(s, out),
        V::Arr(a) => {
            out.push('{');
            for x in a {
                out.push('\n');
                for _ in 0..=d {
                    out.push('\t');
                }
                write_lua(x, out, d + 1, true);
                out.push(',');
            }
            if !a.is_empty() {
                out.push('\n');
                for _ in 0..d {
                    out.push('\t');
                }
            }
            out.push('}');
        }
        V::Obj(o) => {
            out.push('{');
            for (k, x) in o {
                if matches!(x, V::Null) {
                    continue;
                }
                out.push('\n');
                for _ in 0..=d {
                    out.push('\t');
                }
                out.push('[');
                lua_str(k, out);
                out.push_str("] = ");
                write_lua(x, out, d + 1, false);
                out.push(',');
            }
            if !o.is_empty() {
                out.push('\n');
                for _ in 0..d {
                    out.push('\t');
                }
            }
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn json_und_lua() {
        let mut o = V::obj();
        o.set("a", 1.5.into()).set("b", "x\"y".into()).set("c", V::Arr(vec![V::Null, 2u64.into()]));
        assert_eq!(to_json(&o, false), r#"{"a":1.5,"b":"x\"y","c":[null,2]}"#);
        let l = to_lua(&o);
        assert!(l.contains("[\"a\"] = 1.5"));
        assert!(l.contains("false,"));
    }
}

/// Kleiner JSON-Leser (für gespeicherte Begegnungen)
pub fn parse_json(s: &str) -> Result<V, String> {
    struct P<'a> {
        b: &'a [u8],
        i: usize,
    }
    impl<'a> P<'a> {
        fn ws(&mut self) {
            while self.i < self.b.len() && (self.b[self.i] as char).is_whitespace() {
                self.i += 1;
            }
        }
        fn val(&mut self) -> Result<V, String> {
            self.ws();
            match self.b.get(self.i) {
                Some(b'{') => {
                    self.i += 1;
                    let mut o: Vec<(String, V)> = Vec::new();
                    loop {
                        self.ws();
                        if self.b.get(self.i) == Some(&b'}') {
                            self.i += 1;
                            break;
                        }
                        let k = match self.val()? {
                            V::Str(k) => k,
                            _ => return Err("Schlüssel erwartet".into()),
                        };
                        self.ws();
                        if self.b.get(self.i) != Some(&b':') {
                            return Err(": erwartet".into());
                        }
                        self.i += 1;
                        let v = self.val()?;
                        o.push((k, v));
                        self.ws();
                        if self.b.get(self.i) == Some(&b',') {
                            self.i += 1;
                        }
                    }
                    Ok(V::Obj(o))
                }
                Some(b'[') => {
                    self.i += 1;
                    let mut a = Vec::new();
                    loop {
                        self.ws();
                        if self.b.get(self.i) == Some(&b']') {
                            self.i += 1;
                            break;
                        }
                        a.push(self.val()?);
                        self.ws();
                        if self.b.get(self.i) == Some(&b',') {
                            self.i += 1;
                        }
                    }
                    Ok(V::Arr(a))
                }
                Some(b'"') => {
                    self.i += 1;
                    let mut out = String::new();
                    let start = self.i;
                    let mut buf: Vec<u8> = Vec::new();
                    let _ = start;
                    while self.i < self.b.len() {
                        let c = self.b[self.i];
                        self.i += 1;
                        match c {
                            b'"' => break,
                            b'\\' => {
                                let e = *self.b.get(self.i).unwrap_or(&b'"');
                                self.i += 1;
                                match e {
                                    b'n' => buf.push(b'\n'),
                                    b't' => buf.push(b'\t'),
                                    b'r' => buf.push(b'\r'),
                                    b'u' => {
                                        let h = std::str::from_utf8(&self.b[self.i..(self.i + 4).min(self.b.len())]).unwrap_or("0");
                                        let cp = u32::from_str_radix(h, 16).unwrap_or(63);
                                        self.i += 4;
                                        let ch = char::from_u32(cp).unwrap_or('?');
                                        let mut tmp = [0u8; 4];
                                        buf.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
                                    }
                                    other => buf.push(other),
                                }
                            }
                            _ => buf.push(c),
                        }
                    }
                    out.push_str(&String::from_utf8_lossy(&buf));
                    Ok(V::Str(out))
                }
                Some(b't') if self.b[self.i..].starts_with(b"true") => {
                    self.i += 4;
                    Ok(V::Bool(true))
                }
                Some(b'f') if self.b[self.i..].starts_with(b"false") => {
                    self.i += 5;
                    Ok(V::Bool(false))
                }
                Some(b'n') if self.b[self.i..].starts_with(b"null") => {
                    self.i += 4;
                    Ok(V::Null)
                }
                Some(_) => {
                    let st = self.i;
                    while self.i < self.b.len() && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                        self.i += 1;
                    }
                    std::str::from_utf8(&self.b[st..self.i]).ok().and_then(|x| x.parse::<f64>().ok()).map(V::Num).ok_or_else(|| format!("unerwartetes Zeichen bei {}", st))
                }
                None => Err("Ende".into()),
            }
        }
    }
    let mut p = P { b: s.as_bytes(), i: 0 };
    p.val()
}
