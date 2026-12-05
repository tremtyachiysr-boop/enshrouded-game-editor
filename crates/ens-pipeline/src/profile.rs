//! Профиль трейнера для новой сборки: автоподстройка по байтам `enshrouded.exe`
//! (`ens_live::live::adapt::adapt_exe`) и печать JSON в том же оформлении, что у прошлых профилей.
//!
//! Оформление профилей ручное (короткие объекты в строку, длинные списки переносятся по смыслу),
//! поэтому печататель берёт раскладку из образца — текста прошлого профиля: какие объекты и массивы
//! стоят в одну строку, где переносы строк. Образец сам собой печатается обратно байт в байт
//! (проверяют тесты), а новый профиль получает ту же раскладку, если у него те же ключи.

use std::collections::BTreeMap;
use std::path::Path;

use ens_live::live::adapt::adapt_exe;
use serde_json::{Map, Value};

/// Раскладка контейнера: открыт переносом (`{` и конец на своей строке) или в строку (`{ ` … ` }`),
/// сколько детей на каждой строке, раскладки детей.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cont {
    brk: bool,
    lines: Vec<usize>,
    keys: Vec<String>,
    kids: Vec<Layout>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Layout {
    Leaf,
    Obj(Cont),
    Arr(Cont),
}

/// Образец оформления: раскладка и хвост текста после значения (перевод строки).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    layout: Layout,
    tail: String,
}

struct Reader<'a> {
    s: &'a [u8],
    text: &'a str,
    pos: usize,
}

impl<'a> Reader<'a> {
    /// Пропускает пробелы; true, если среди них был перевод строки.
    fn ws(&mut self) -> bool {
        let mut nl = false;
        while let Some(&c) = self.s.get(self.pos) {
            match c {
                b'\n' => nl = true,
                b' ' | b'\t' | b'\r' => {}
                _ => break,
            }
            self.pos += 1;
        }
        nl
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.pos).copied()
    }

    fn err<T>(&self, what: &str) -> Result<T, String> {
        Err(format!("JSON, байт {}: {what}", self.pos))
    }

    fn scalar(&mut self) -> Result<Value, String> {
        let start = self.pos;
        if self.peek() == Some(b'"') {
            self.pos += 1;
            loop {
                match self.peek() {
                    Some(b'\\') => self.pos += 2,
                    Some(b'"') => {
                        self.pos += 1;
                        break;
                    }
                    Some(_) => self.pos += 1,
                    None => return self.err("строка не закрыта"),
                }
            }
        } else {
            while let Some(c) = self.peek() {
                if matches!(c, b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t') {
                    break;
                }
                self.pos += 1;
            }
        }
        serde_json::from_str(&self.text[start..self.pos]).map_err(|e| format!("JSON, байт {start}: {e}"))
    }

    fn value(&mut self) -> Result<(Value, Layout), String> {
        match self.peek() {
            Some(b'{') => self.container(true),
            Some(b'[') => self.container(false),
            Some(_) => Ok((self.scalar()?, Layout::Leaf)),
            None => self.err("конец текста"),
        }
    }

    fn container(&mut self, obj: bool) -> Result<(Value, Layout), String> {
        let close = if obj { b'}' } else { b']' };
        self.pos += 1;
        let brk = self.ws();
        let mut cont = Cont { brk, lines: Vec::new(), keys: Vec::new(), kids: Vec::new() };
        let mut map = Map::new();
        let mut arr = Vec::new();
        if self.peek() == Some(close) {
            self.pos += 1;
            let v = if obj { Value::Object(map) } else { Value::Array(arr) };
            return Ok((v, if obj { Layout::Obj(cont) } else { Layout::Arr(cont) }));
        }
        let mut new_line = true;
        loop {
            if new_line {
                cont.lines.push(0);
            }
            *cont.lines.last_mut().expect("строка") += 1;
            if obj {
                let key = match self.scalar()? {
                    Value::String(k) => k,
                    _ => return self.err("ключ не строка"),
                };
                self.ws();
                if self.peek() != Some(b':') {
                    return self.err("нет двоеточия");
                }
                self.pos += 1;
                self.ws();
                let (v, l) = self.value()?;
                cont.keys.push(key.clone());
                map.insert(key, v);
                cont.kids.push(l);
            } else {
                let (v, l) = self.value()?;
                arr.push(v);
                cont.kids.push(l);
            }
            self.ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    new_line = self.ws();
                }
                Some(c) if c == close => {
                    self.pos += 1;
                    break;
                }
                _ => return self.err("ждали запятую или закрывающую скобку"),
            }
        }
        let v = if obj { Value::Object(map) } else { Value::Array(arr) };
        Ok((v, if obj { Layout::Obj(cont) } else { Layout::Arr(cont) }))
    }
}

impl Template {
    /// Разбирает текст профиля: значение и образец оформления.
    pub fn parse(text: &str) -> Result<(Value, Template), String> {
        let mut r = Reader { s: text.as_bytes(), text, pos: 0 };
        r.ws();
        let (v, layout) = r.value()?;
        let tail = text[r.pos..].to_string();
        if !tail.trim().is_empty() {
            return Err("после JSON есть лишний текст".into());
        }
        Ok((v, Template { layout, tail }))
    }

    /// Печатает значение в оформлении образца.
    pub fn print(&self, v: &Value) -> String {
        let mut out = String::new();
        print_value(v, Some(&self.layout), 0, &mut out);
        out.push_str(&self.tail);
        out
    }
}

fn scalar_text(v: &Value) -> String {
    serde_json::to_string(v).expect("скаляр")
}

/// Строки контейнера: по образцу, если число детей совпало, иначе по одному на строку (или все в одной).
fn line_plan(cont: Option<&Cont>, n: usize) -> (bool, Vec<usize>) {
    match cont {
        Some(c) if c.lines.iter().sum::<usize>() == n => (c.brk, c.lines.clone()),
        Some(c) if c.brk => (true, vec![1; n]),
        _ => (false, vec![n]),
    }
}

fn print_value(v: &Value, layout: Option<&Layout>, indent: usize, out: &mut String) {
    match v {
        Value::Object(m) => {
            let cont = match layout {
                Some(Layout::Obj(c)) => Some(c),
                _ => None,
            };
            // Порядок ключей — как в образце, новые ключи — в конце по алфавиту.
            let mut order: Vec<&String> = Vec::new();
            if let Some(c) = cont {
                order.extend(c.keys.iter().filter(|k| m.contains_key(k.as_str())));
            }
            let mut rest: Vec<&String> = m.keys().filter(|k| !order.contains(k)).collect();
            rest.sort();
            let same = cont.is_some_and(|c| rest.is_empty() && order.len() == c.keys.len());
            order.extend(rest);
            let cont_used: Option<Cont> = cont.map(|c| if same { c.clone() } else { Cont { lines: vec![], ..c.clone() } });
            let items: Vec<(String, &Value, Option<&Layout>)> = order
                .iter()
                .map(|k| {
                    let kid = cont.and_then(|c| c.keys.iter().position(|x| x == *k).map(|i| &c.kids[i]));
                    (format!("{}: ", scalar_text(&Value::String((*k).clone()))), &m[k.as_str()], kid)
                })
                .collect();
            emit(items, cont_used.as_ref(), '{', '}', true, indent, out);
        }
        Value::Array(a) => {
            let cont = match layout {
                Some(Layout::Arr(c)) => Some(c),
                _ => None,
            };
            let items: Vec<(String, &Value, Option<&Layout>)> = a
                .iter()
                .enumerate()
                .map(|(i, x)| (String::new(), x, cont.and_then(|c| c.kids.get(i).or(c.kids.last()))))
                .collect();
            let c2 = cont.map(|c| if c.lines.iter().sum::<usize>() == a.len() { c.clone() } else { Cont { lines: vec![], ..c.clone() } });
            emit(items, c2.as_ref(), '[', ']', false, indent, out);
        }
        _ => out.push_str(&scalar_text(v)),
    }
}

fn emit(items: Vec<(String, &Value, Option<&Layout>)>, cont: Option<&Cont>, open: char, close: char, pad: bool, indent: usize, out: &mut String) {
    if items.is_empty() {
        out.push(open);
        out.push(close);
        return;
    }
    let (brk, lines) = line_plan(cont, items.len());
    out.push(open);
    if brk {
        out.push('\n');
    } else if pad {
        out.push(' ');
    }
    let inner = indent + 2;
    let mut it = items.into_iter();
    for (li, n) in lines.iter().enumerate() {
        if brk || li > 0 {
            out.push_str(&" ".repeat(inner));
        }
        for j in 0..*n {
            let (prefix, v, l) = it.next().expect("число детей");
            out.push_str(&prefix);
            print_value(v, l, if brk || li > 0 { inner } else { indent }, out);
            if j + 1 < *n {
                out.push_str(", ");
            }
        }
        if li + 1 < lines.len() {
            out.push_str(",\n");
        } else if brk {
            out.push('\n');
        }
    }
    if brk {
        out.push_str(&" ".repeat(indent));
    } else if pad {
        out.push(' ');
    }
    out.push(close);
}

/// Строки вида `0xabc` (с маленькими буквами из автоподстройки) → `0xABC`; хеши типов (`…hash`) —
/// ровно 8 цифр, как в прошлых профилях. Остальные строки не трогаем.
pub fn normalize_hex(v: &mut Value, path: &str) {
    match v {
        Value::String(s) => {
            let hex = s.strip_prefix("0x").filter(|h| !h.is_empty() && h.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
            if let Some(h) = hex {
                if let Ok(n) = u64::from_str_radix(h, 16) {
                    *s = if path.ends_with(".hash") && path.contains(".types.") { format!("0x{n:08X}") } else { format!("0x{n:X}") };
                }
            }
        }
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                normalize_hex(x, &if path.is_empty() { k.clone() } else { format!("{path}.{k}") });
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter_mut().enumerate() {
                normalize_hex(x, &format!("{path}.{i}"));
            }
        }
        _ => {}
    }
}

/// Листья JSON (путь → текст значения) — для сравнения профилей.
pub fn leaves(v: &Value, path: &str, out: &mut BTreeMap<String, String>) {
    let join = |k: &str| if path.is_empty() { k.to_string() } else { format!("{path}.{k}") };
    match v {
        Value::Object(m) => m.iter().for_each(|(k, x)| leaves(x, &join(k), out)),
        Value::Array(a) => a.iter().enumerate().for_each(|(i, x)| leaves(x, &join(&i.to_string()), out)),
        _ => {
            out.insert(path.to_string(), v.to_string());
        }
    }
}

/// Отличия двух профилей по листьям: (путь, было, стало), в том числе добавленные и убранные.
pub fn compare(old: &Value, new: &Value) -> Vec<(String, String, String)> {
    let (mut a, mut b) = (BTreeMap::new(), BTreeMap::new());
    leaves(old, "", &mut a);
    leaves(new, "", &mut b);
    let mut out = Vec::new();
    for (k, x) in &a {
        match b.get(k) {
            Some(y) if y == x => {}
            Some(y) => out.push((k.clone(), x.clone(), y.clone())),
            None => out.push((k.clone(), x.clone(), "(нет)".into())),
        }
    }
    for (k, y) in &b {
        if !a.contains_key(k) {
            out.push((k.clone(), "(нет)".into(), y.clone()));
        }
    }
    out
}

/// Профиль новой сборки по байтам exe. `template` — текст прошлого профиля (оформление).
/// Правила вывода чисел — у самого нового вшитого профиля (`adapt_exe`).
pub fn build_profile(exe: &[u8], steam: u32, internal: u64, template: &str) -> Result<String, String> {
    let adapted = adapt_exe(exe)?;
    let mut raw = adapted.raw().clone();
    {
        let b = raw.get_mut("build").and_then(Value::as_object_mut).ok_or("в профиле нет build")?;
        b.insert("steam".into(), Value::from(steam));
        b.insert("internal".into(), Value::from(internal));
    }
    normalize_hex(&mut raw, "");
    let (_, tpl) = Template::parse(template)?;
    Ok(tpl.print(&raw))
}

/// Самый новый профиль `<N>.json` в папке (кроме `<N>-stacks.json`), N не больше `max_build`.
pub fn newest_profile(dir: &Path, max_build: u64) -> Result<(u64, std::path::PathBuf), String> {
    let mut best: Option<(u64, std::path::PathBuf)> = None;
    for e in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if let Some(n) = name.strip_suffix(".json").and_then(|s| s.parse::<u64>().ok()) {
            if n <= max_build && best.as_ref().is_none_or(|b| n > b.0) {
                best = Some((n, e.path()));
            }
        }
    }
    best.ok_or_else(|| format!("в {} нет прошлых профилей", dir.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn profiles_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../ens-live/profiles")
    }

    fn read(name: &str) -> String {
        std::fs::read_to_string(profiles_dir().join(name)).unwrap()
    }

    #[test]
    fn existing_profiles_print_back_byte_for_byte() {
        for n in ["26430625.json", "27054636.json"] {
            let text = read(n);
            let (v, tpl) = Template::parse(&text).unwrap();
            assert_eq!(tpl.print(&v), text, "{n}");
        }
    }

    #[test]
    fn old_profile_in_new_layout_is_identical() {
        // Оформление 27054636 переносится на 26430625: тот же набор ключей — тот же текст.
        let (_, tpl) = Template::parse(&read("27054636.json")).unwrap();
        let old = read("26430625.json");
        let (v, _) = Template::parse(&old).unwrap();
        assert_eq!(tpl.print(&v), old);
    }

    #[test]
    fn small_documents_and_fallbacks() {
        let (v, t) = Template::parse("{\n  \"a\": [1, 2],\n  \"b\": { \"c\": 1, \"d\": \"x\" }\n}\n").unwrap();
        assert_eq!(t.print(&v), "{\n  \"a\": [1, 2],\n  \"b\": { \"c\": 1, \"d\": \"x\" }\n}\n");
        // новый ключ — в конце, массив другой длины
        let w = json!({"a": [1, 2, 3], "b": {"c": 1, "d": "x"}, "z": 0});
        assert_eq!(t.print(&w), "{\n  \"a\": [1, 2, 3],\n  \"b\": { \"c\": 1, \"d\": \"x\" },\n  \"z\": 0\n}\n");
        assert!(Template::parse("{} лишнее").is_err());
        assert!(Template::parse("{\"a\": ").is_err());
    }

    #[test]
    fn hex_is_normalized_like_old_profiles() {
        let mut v = json!({"a": "0x15fefc0", "singletons": {"hash": "0xa0"}, "types": {"x": {"hash": "0x27ac564"}}, "k": "0xDC101091", "s": "abc", "n": "0x4"});
        normalize_hex(&mut v, "ecs");
        assert_eq!(v, json!({"a": "0x15FEFC0", "singletons": {"hash": "0xA0"}, "types": {"x": {"hash": "0x027AC564"}}, "k": "0xDC101091", "s": "abc", "n": "0x4"}));
    }

    #[test]
    fn compare_lists_changes() {
        let d = compare(&json!({"a": 1, "b": [1, 2], "c": 5}), &json!({"a": 1, "b": [1, 3], "d": 7}));
        assert_eq!(
            d,
            vec![("b.1".into(), "2".into(), "3".into()), ("c".into(), "5".into(), "(нет)".into()), ("d".into(), "(нет)".into(), "7".into())]
        );
    }

    #[test]
    fn newest_profile_ignores_stacks() {
        let (n, p) = newest_profile(&profiles_dir(), u64::MAX).unwrap();
        assert!(n >= 27054636 && p.file_name().unwrap().to_string_lossy() == format!("{n}.json"));
        assert_eq!(newest_profile(&profiles_dir(), 27054636).unwrap().0, 27054636);
    }

    const GAME_EXE: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Enshrouded\enshrouded.exe";

    /// Профиль, снятый с установленного exe, совпадает с вшитым профилем этой же сборки байт в байт
    /// (поля build подставляются из Steam и .kfc).
    #[test]
    #[ignore = "нужна установленная игра; после регистрации профиля 27063612"]
    fn installed_exe_gives_embedded_profile() {
        let exe = std::fs::read(GAME_EXE).unwrap();
        let game = Path::new(GAME_EXE).parent().unwrap();
        let steam = crate::steam::steam_build(game).unwrap();
        let internal = crate::steam::internal_build(game).unwrap();
        let (n, tpl_path) = newest_profile(&profiles_dir(), steam as u64 - 1).unwrap();
        let got = build_profile(&exe, steam, internal, &std::fs::read_to_string(tpl_path).unwrap()).unwrap();
        eprintln!("образец {n}");
        assert_eq!(got, read(&format!("{steam}.json")));
    }
}
