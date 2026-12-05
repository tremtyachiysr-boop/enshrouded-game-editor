//! JSON: печать по правилам `json-выгрузки.md`, п. 6, и свой разбор текста с сохранением
//! порядка ключей и точных целых (нужен для сверки с эталоном без лишних зависимостей).

use std::io::{self, Write};

use crate::error::{ReflectError, Result};
use crate::value::{PrimArray, Value};

// ---------------------------------------------------------------- печать

/// Дробное как в эталоне: кратчайшая запись `f64`, читающаяся обратно в то же число; всегда есть
/// дробная часть или экспонента. При `|x| < 1e-5` — экспонента без плюса и ведущих нулей.
/// Если два кратчайших варианта одинаково близки к числу (оно ровно посередине), берётся тот,
/// у которого последняя цифра чётная.
pub fn format_f64(x: f64) -> String {
    if x == 0.0 {
        return if x.is_sign_negative() { "-0.0".into() } else { "0.0".into() };
    }
    let (neg, mut digits, exp) = shortest_digits(x);
    fix_tie(x, &mut digits, exp);
    let mut out = String::with_capacity(digits.len() + 8);
    if neg {
        out.push('-');
    }
    let n = digits.len() as i32;
    if x.abs() < 1e-5 {
        out.push_str(&digits[..1]);
        if n > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        out.push_str(&exp.to_string());
    } else if exp >= 0 {
        if n <= exp + 1 {
            out.push_str(&digits);
            for _ in 0..(exp + 1 - n) {
                out.push('0');
            }
            out.push_str(".0");
        } else {
            out.push_str(&digits[..(exp + 1) as usize]);
            out.push('.');
            out.push_str(&digits[(exp + 1) as usize..]);
        }
    } else {
        out.push_str("0.");
        for _ in 0..(-exp - 1) {
            out.push('0');
        }
        out.push_str(&digits);
    }
    out
}

/// Знак, цифры и десятичный порядок кратчайшей записи Rust (`d.ddde-N` → цифры «dddd», порядок N).
fn shortest_digits(x: f64) -> (bool, String, i32) {
    let s = format!("{:e}", x.abs());
    let (m, e) = s.split_once('e').expect("в записи {:e} есть экспонента");
    (x < 0.0, m.replace('.', ""), e.parse().expect("порядок — целое"))
}

/// Если число лежит ровно посередине между двумя `n`-значными записями и Rust выбрал нечётную,
/// берём чётную (так округляет эталон).
fn fix_tie(x: f64, digits: &mut String, exp: i32) {
    let n = digits.len();
    if n > 17 || (digits.as_bytes()[n - 1] - b'0') % 2 == 0 {
        return;
    }
    let exact = format!("{:.*e}", n + 24, x.abs());
    let (m, e) = exact.split_once('e').expect("в записи {:e} есть экспонента");
    if e.parse::<i32>().ok() != Some(exp) {
        return;
    }
    let m: String = m.replace('.', "");
    let (head, tail) = m.split_at(n);
    if !(tail.starts_with('5') && tail[1..].bytes().all(|b| b == b'0')) {
        return;
    }
    let d: u64 = head.parse().expect("цифры");
    let even = if d % 2 == 0 { d } else { d + 1 };
    let cand = even.to_string();
    if cand.len() != n || cand == *digits {
        return;
    }
    // Проверка: запись читается обратно в то же число.
    let text = format!("{}.{}e{}", &cand[..1], &cand[1..], exp);
    if text.parse::<f64>().ok() == Some(x.abs()) {
        *digits = cand;
    }
}

fn nan_error() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "NaN или бесконечность в значении: в JSON их записать нельзя")
}

fn push_f64(out: &mut Vec<u8>, x: f64) -> io::Result<()> {
    if !x.is_finite() {
        return Err(nan_error());
    }
    out.extend_from_slice(format_f64(x).as_bytes());
    Ok(())
}

fn push_u64(out: &mut Vec<u8>, mut n: u64) {
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    out.extend_from_slice(&buf[i..]);
}

fn push_i64(out: &mut Vec<u8>, n: i64) {
    if n < 0 {
        out.push(b'-');
    }
    push_u64(out, n.unsigned_abs());
}

/// Строка в кавычках: экранируются только `"`, `\` и управляющие знаки.
pub fn push_string(out: &mut Vec<u8>, s: &str) {
    out.push(b'"');
    let bytes = s.as_bytes();
    let mut start = 0;
    for (i, &b) in bytes.iter().enumerate() {
        let esc: Option<&[u8]> = match b {
            b'"' => Some(b"\\\""),
            b'\\' => Some(b"\\\\"),
            b'\n' => Some(b"\\n"),
            b'\r' => Some(b"\\r"),
            b'\t' => Some(b"\\t"),
            0x08 => Some(b"\\b"),
            0x0C => Some(b"\\f"),
            _ => None,
        };
        if let Some(e) = esc {
            out.extend_from_slice(&bytes[start..i]);
            out.extend_from_slice(e);
            start = i + 1;
        } else if b < 0x20 {
            out.extend_from_slice(&bytes[start..i]);
            out.extend_from_slice(format!("\\u{:04x}", b).as_bytes());
            start = i + 1;
        }
    }
    out.extend_from_slice(&bytes[start..]);
    out.push(b'"');
}

struct Printer<'w, W: Write> {
    w: &'w mut W,
    buf: Vec<u8>,
}

const FLUSH_AT: usize = 1 << 16;

impl<'w, W: Write> Printer<'w, W> {
    fn flush_if_big(&mut self) -> io::Result<()> {
        if self.buf.len() >= FLUSH_AT {
            self.flush()?;
        }
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.w.write_all(&self.buf)?;
        self.buf.clear();
        Ok(())
    }

    fn indent(&mut self, level: usize) {
        for _ in 0..level {
            self.buf.extend_from_slice(b"  ");
        }
    }

    fn prim_items<T: Copy>(&mut self, items: &[T], level: usize, mut put: impl FnMut(&mut Vec<u8>, T) -> io::Result<()>) -> io::Result<()> {
        if items.is_empty() {
            self.buf.extend_from_slice(b"[]");
            return Ok(());
        }
        self.buf.extend_from_slice(b"[\n");
        for (i, &x) in items.iter().enumerate() {
            if i > 0 {
                self.buf.extend_from_slice(b",\n");
            }
            self.indent(level + 1);
            put(&mut self.buf, x)?;
            self.flush_if_big()?;
        }
        self.buf.push(b'\n');
        self.indent(level);
        self.buf.push(b']');
        Ok(())
    }

    fn value(&mut self, v: &Value, level: usize) -> io::Result<()> {
        match v {
            Value::Null => self.buf.extend_from_slice(b"null"),
            Value::Bool(b) => self.buf.extend_from_slice(if *b { b"true" } else { b"false" }),
            Value::Int(n) => push_i64(&mut self.buf, *n),
            Value::UInt(n) => push_u64(&mut self.buf, *n),
            Value::F32(x) => push_f64(&mut self.buf, *x as f64)?,
            Value::Float(x) => push_f64(&mut self.buf, *x)?,
            Value::Str(s) => push_string(&mut self.buf, s),
            Value::Array(a) => {
                if a.is_empty() {
                    self.buf.extend_from_slice(b"[]");
                } else {
                    self.buf.extend_from_slice(b"[\n");
                    for (i, x) in a.iter().enumerate() {
                        if i > 0 {
                            self.buf.extend_from_slice(b",\n");
                        }
                        self.indent(level + 1);
                        self.value(x, level + 1)?;
                        self.flush_if_big()?;
                    }
                    self.buf.push(b'\n');
                    self.indent(level);
                    self.buf.push(b']');
                }
            }
            Value::Prims(p) => match p {
                PrimArray::U8(v) => self.prim_items(v, level, |b, x| Ok(push_u64(b, x as u64)))?,
                PrimArray::I8(v) => self.prim_items(v, level, |b, x| Ok(push_i64(b, x as i64)))?,
                PrimArray::U16(v) => self.prim_items(v, level, |b, x| Ok(push_u64(b, x as u64)))?,
                PrimArray::I16(v) => self.prim_items(v, level, |b, x| Ok(push_i64(b, x as i64)))?,
                PrimArray::U32(v) => self.prim_items(v, level, |b, x| Ok(push_u64(b, x as u64)))?,
                PrimArray::I32(v) => self.prim_items(v, level, |b, x| Ok(push_i64(b, x as i64)))?,
                PrimArray::U64(v) => self.prim_items(v, level, |b, x| Ok(push_u64(b, x)))?,
                PrimArray::I64(v) => self.prim_items(v, level, |b, x| Ok(push_i64(b, x)))?,
                PrimArray::F32(v) => self.prim_items(v, level, |b, x| push_f64(b, x as f64))?,
            },
            Value::Object(o) => {
                if o.is_empty() {
                    self.buf.extend_from_slice(b"{}");
                } else {
                    self.buf.extend_from_slice(b"{\n");
                    for (i, (k, x)) in o.iter().enumerate() {
                        if i > 0 {
                            self.buf.extend_from_slice(b",\n");
                        }
                        self.indent(level + 1);
                        push_string(&mut self.buf, k);
                        self.buf.extend_from_slice(b": ");
                        self.value(x, level + 1)?;
                        self.flush_if_big()?;
                    }
                    self.buf.push(b'\n');
                    self.indent(level);
                    self.buf.push(b'}');
                }
            }
        }
        Ok(())
    }
}

/// Печатает значение: UTF-8 без BOM, отступ 2 пробела, `\n`, без перевода строки в конце.
/// NaN и бесконечности — ошибка `InvalidData`.
pub fn write_json<W: Write>(w: &mut W, v: &Value) -> io::Result<()> {
    let mut p = Printer { w, buf: Vec::with_capacity(FLUSH_AT + 4096) };
    p.value(v, 0)?;
    p.flush()
}

/// То же в строку (для небольших значений и тестов).
pub fn to_json_string(v: &Value) -> io::Result<String> {
    let mut out = Vec::new();
    write_json(&mut out, v)?;
    String::from_utf8(out).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

// ---------------------------------------------------------------- разбор

struct Reader<'a> {
    s: &'a [u8],
    pos: usize,
}

const MAX_DEPTH: usize = 512;

impl<'a> Reader<'a> {
    fn err<T>(&self, what: &str) -> Result<T> {
        Err(ReflectError::Json { pos: self.pos, what: what.to_string() })
    }

    fn ws(&mut self) {
        while let Some(&b) = self.s.get(self.pos) {
            if matches!(b, b' ' | b'\n' | b'\r' | b'\t') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn lit(&mut self, word: &[u8], v: Value) -> Result<Value> {
        if self.s[self.pos..].starts_with(word) {
            self.pos += word.len();
            Ok(v)
        } else {
            self.err("неизвестное слово")
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value> {
        if depth > MAX_DEPTH {
            return self.err("слишком глубокая вложенность");
        }
        self.ws();
        match self.s.get(self.pos) {
            None => self.err("неожиданный конец текста"),
            Some(b'{') => {
                self.pos += 1;
                let mut items = Vec::new();
                self.ws();
                if self.s.get(self.pos) == Some(&b'}') {
                    self.pos += 1;
                    return Ok(Value::Object(items));
                }
                loop {
                    self.ws();
                    if self.s.get(self.pos) != Some(&b'"') {
                        return self.err("ожидался ключ в кавычках");
                    }
                    let k = self.string()?;
                    self.ws();
                    if self.s.get(self.pos) != Some(&b':') {
                        return self.err("ожидалось «:»");
                    }
                    self.pos += 1;
                    let v = self.value(depth + 1)?;
                    items.push((k.as_str().into(), v));
                    self.ws();
                    match self.s.get(self.pos) {
                        Some(b',') => self.pos += 1,
                        Some(b'}') => {
                            self.pos += 1;
                            return Ok(Value::Object(items));
                        }
                        _ => return self.err("ожидалась «,» или «}»"),
                    }
                }
            }
            Some(b'[') => {
                self.pos += 1;
                let mut items = Vec::new();
                self.ws();
                if self.s.get(self.pos) == Some(&b']') {
                    self.pos += 1;
                    return Ok(Value::Array(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    self.ws();
                    match self.s.get(self.pos) {
                        Some(b',') => self.pos += 1,
                        Some(b']') => {
                            self.pos += 1;
                            return Ok(Value::Array(items));
                        }
                        _ => return self.err("ожидалась «,» или «]»"),
                    }
                }
            }
            Some(b'"') => Ok(Value::Str(self.string()?.as_str().into())),
            Some(b't') => self.lit(b"true", Value::Bool(true)),
            Some(b'f') => self.lit(b"false", Value::Bool(false)),
            Some(b'n') => self.lit(b"null", Value::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => self.err("неожиданный знак"),
        }
    }

    fn number(&mut self) -> Result<Value> {
        let start = self.pos;
        let mut is_float = false;
        while let Some(&b) = self.s.get(self.pos) {
            match b {
                b'0'..=b'9' | b'-' | b'+' => {}
                b'.' | b'e' | b'E' => is_float = true,
                _ => break,
            }
            self.pos += 1;
        }
        let text = std::str::from_utf8(&self.s[start..self.pos]).expect("цифры — ASCII");
        if !is_float {
            if let Ok(n) = text.parse::<u64>() {
                return Ok(Value::UInt(n));
            }
            if let Ok(n) = text.parse::<i64>() {
                return Ok(Value::Int(n));
            }
        }
        match text.parse::<f64>() {
            Ok(x) => Ok(Value::Float(x)),
            Err(_) => {
                self.pos = start;
                self.err("неверное число")
            }
        }
    }

    fn hex4(&mut self) -> Result<u32> {
        let h = self.s.get(self.pos..self.pos + 4).and_then(|b| std::str::from_utf8(b).ok());
        match h.and_then(|h| u32::from_str_radix(h, 16).ok()) {
            Some(n) => {
                self.pos += 4;
                Ok(n)
            }
            None => self.err("неверная запись \\u"),
        }
    }

    fn string(&mut self) -> Result<String> {
        self.pos += 1; // открывающая кавычка
        let mut out = Vec::new();
        loop {
            let Some(&b) = self.s.get(self.pos) else { return self.err("строка не закрыта") };
            self.pos += 1;
            match b {
                b'"' => break,
                b'\\' => {
                    let Some(&e) = self.s.get(self.pos) else { return self.err("строка не закрыта") };
                    self.pos += 1;
                    match e {
                        b'"' => out.push(b'"'),
                        b'\\' => out.push(b'\\'),
                        b'/' => out.push(b'/'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let mut c = self.hex4()?;
                            if (0xD800..0xDC00).contains(&c) {
                                if self.s.get(self.pos..self.pos + 2) == Some(b"\\u") {
                                    self.pos += 2;
                                    let lo = self.hex4()?;
                                    if (0xDC00..0xE000).contains(&lo) {
                                        c = 0x10000 + ((c - 0xD800) << 10) + (lo - 0xDC00);
                                    } else {
                                        return self.err("неверная пара суррогатов");
                                    }
                                } else {
                                    return self.err("одиночный суррогат");
                                }
                            }
                            let Some(ch) = char::from_u32(c) else { return self.err("неверный знак \\u") };
                            let mut tmp = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
                        }
                        _ => return self.err("неверный escape"),
                    }
                }
                _ => out.push(b),
            }
        }
        String::from_utf8(out).map_err(|_| ReflectError::Json { pos: self.pos, what: "строка не UTF-8".into() })
    }
}

/// Разбирает JSON. Целые — `UInt`/`Int` (точно), числа с точкой или экспонентой — `Float`.
/// Порядок ключей сохраняется.
pub fn parse_json(text: &[u8]) -> Result<Value> {
    let mut r = Reader { s: text, pos: 0 };
    if r.s.starts_with(&[0xEF, 0xBB, 0xBF]) {
        r.pos = 3;
    }
    let v = r.value(0)?;
    r.ws();
    if r.pos != r.s.len() {
        return r.err("лишние знаки после значения");
    }
    Ok(v)
}
