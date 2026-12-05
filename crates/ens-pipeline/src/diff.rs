//! Отличия двух выгрузок по содержимому: `diff.json` (формат `данные-игры/diff-*.json`)
//! и `diff.md` для людей. Файлы сравниваются по относительным путям: одинаковые байты —
//! равны, иначе сравнивается разобранный JSON (порядок ключей и пробелы не важны).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use serde_json::Value;

/// Сколько изменённых полей одного ресурса запоминаем (остальные только считаем).
pub const FIELDS_PER_RESOURCE: usize = 12;
/// Длина значения в отчёте, символов.
pub const VALUE_CHARS: usize = 80;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldChange {
    pub path: String,
    pub old: String,
    pub new: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changed {
    pub path: String,
    /// Всего отличающихся полей.
    pub fields: usize,
    /// Первые из них.
    pub shown: Vec<FieldChange>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DumpDiff {
    pub a_name: String,
    pub b_name: String,
    pub a_count: usize,
    pub b_count: usize,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<Changed>,
}

/// Ресурсы выгрузки рекурсивно (только `*.json`; служебные файлы вроде метки `.ens-build`
/// не считаются): относительный путь с `/` → полный путь.
pub fn list_files(dir: &Path) -> Result<BTreeMap<String, PathBuf>, String> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, PathBuf>) -> Result<(), String> {
        for e in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let e = e.map_err(|e| e.to_string())?;
            let p = e.path();
            if e.file_type().map_err(|e| e.to_string())?.is_dir() {
                walk(base, &p, out)?;
            } else if p.extension().is_some_and(|x| x == "json") {
                let rel = p.strip_prefix(base).expect("внутри папки").components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/");
                out.insert(rel, p);
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out)?;
    Ok(out)
}

/// Короткое отображение значения: скаляры как JSON, контейнеры — размером; длинное обрезается.
pub fn render(v: &Value) -> String {
    let s = match v {
        Value::Object(m) => format!("{{{} ключей}}", m.len()),
        Value::Array(a) => format!("[{} элементов]", a.len()),
        _ => v.to_string(),
    };
    if s.chars().count() > VALUE_CHARS {
        let cut: String = s.chars().take(VALUE_CHARS).collect();
        format!("{cut}…")
    } else {
        s
    }
}

/// Отличия двух значений: пути полей (`a.b.0.c`) со старым и новым значением. Запоминает
/// не больше `limit` изменений, но считает все; возвращает общее число.
pub fn json_diff(a: &Value, b: &Value, path: &str, out: &mut Vec<FieldChange>, limit: usize) -> usize {
    let join = |k: &str| if path.is_empty() { k.to_string() } else { format!("{path}.{k}") };
    let mut record = |p: String, x: Option<&Value>, y: Option<&Value>, out: &mut Vec<FieldChange>| {
        if out.len() < limit {
            out.push(FieldChange { path: p, old: x.map_or("(нет)".into(), render), new: y.map_or("(нет)".into(), render) });
        }
        1
    };
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
            keys.sort();
            keys.dedup();
            let mut n = 0;
            for k in keys {
                n += match (x.get(k), y.get(k)) {
                    (Some(p), Some(q)) => json_diff(p, q, &join(k), out, limit),
                    (p, q) => record(join(k), p, q, out),
                };
            }
            n
        }
        (Value::Array(x), Value::Array(y)) => {
            let mut n = 0;
            for i in 0..x.len().max(y.len()) {
                n += match (x.get(i), y.get(i)) {
                    (Some(p), Some(q)) => json_diff(p, q, &join(&i.to_string()), out, limit),
                    (p, q) => record(join(&i.to_string()), p, q, out),
                };
            }
            n
        }
        _ if a == b => 0,
        _ => record(path.to_string(), Some(a), Some(b), out),
    }
}

/// Сравнение содержимого двух файлов: `None` — равны, иначе описание отличий.
pub fn compare_bytes(path: &str, a: &[u8], b: &[u8]) -> Result<Option<Changed>, String> {
    if a == b {
        return Ok(None);
    }
    let pa: Value = serde_json::from_slice(a).map_err(|e| format!("{path} (старая): {e}"))?;
    let pb: Value = serde_json::from_slice(b).map_err(|e| format!("{path} (новая): {e}"))?;
    if pa == pb {
        return Ok(None);
    }
    let mut shown = Vec::new();
    let fields = json_diff(&pa, &pb, "", &mut shown, FIELDS_PER_RESOURCE);
    Ok(Some(Changed { path: path.to_string(), fields, shown }))
}

fn dir_label(dir: &Path) -> String {
    let abs = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    abs.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| dir.display().to_string())
}

/// Сравнивает две папки выгрузки в `threads` потоках.
pub fn compare_dirs(a: &Path, b: &Path, threads: usize) -> Result<DumpDiff, String> {
    let fa = list_files(a)?;
    let fb = list_files(b)?;
    let added: Vec<String> = fb.keys().filter(|k| !fa.contains_key(*k)).cloned().collect();
    let removed: Vec<String> = fa.keys().filter(|k| !fb.contains_key(*k)).cloned().collect();
    let common: Vec<(&String, &PathBuf, &PathBuf)> = fa.iter().filter_map(|(k, p)| fb.get(k).map(|q| (k, p, q))).collect();

    let next = AtomicUsize::new(0);
    let found: Mutex<Vec<Changed>> = Mutex::new(Vec::new());
    let errors: Mutex<Vec<String>> = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..threads.clamp(1, 64) {
            s.spawn(|| {
                let mut mine = Vec::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((k, p, q)) = common.get(i) else { break };
                    let r = (|| {
                        let x = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
                        let y = std::fs::read(q).map_err(|e| format!("{}: {e}", q.display()))?;
                        compare_bytes(k, &x, &y)
                    })();
                    match r {
                        Ok(Some(c)) => mine.push(c),
                        Ok(None) => {}
                        Err(e) => errors.lock().expect("замок").push(e),
                    }
                }
                found.lock().expect("замок").extend(mine);
            });
        }
    });
    let errors = errors.into_inner().expect("замок");
    if let Some(e) = errors.first() {
        return Err(format!("{e} (ошибок: {})", errors.len()));
    }
    let mut changed = found.into_inner().expect("замок");
    changed.sort_by(|x, y| x.path.cmp(&y.path));
    Ok(DumpDiff { a_name: dir_label(a), b_name: dir_label(b), a_count: fa.len(), b_count: fb.len(), added, removed, changed })
}

fn type_of(path: &str) -> &str {
    path.split('/').next().unwrap_or(path)
}

fn by_type<'a>(paths: impl Iterator<Item = &'a String>) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for p in paths {
        *m.entry(type_of(p).to_string()).or_insert(0) += 1;
    }
    m
}

fn js(s: &str) -> String {
    serde_json::to_string(s).expect("строка")
}

fn json_list(items: &[&String], pad: &str) -> String {
    if items.is_empty() {
        return "[]".into();
    }
    let inner: Vec<String> = items.iter().map(|s| format!("{pad} {}", js(s))).collect();
    format!("[\n{}\n{pad}]", inner.join(",\n"))
}

fn json_counts(m: &BTreeMap<String, usize>, pad: &str) -> String {
    if m.is_empty() {
        return "{}".into();
    }
    let inner: Vec<String> = m.iter().map(|(k, v)| format!("{pad} {}: {v}", js(k))).collect();
    format!("{{\n{}\n{pad}}}", inner.join(",\n"))
}

impl DumpDiff {
    /// `diff.json`: тот же вид, что у `данные-игры/diff-27054636-27063612.json`
    /// (отступ в один пробел, без перевода строки в конце).
    pub fn to_json(&self) -> String {
        let changed: Vec<&String> = self.changed.iter().map(|c| &c.path).collect();
        let (added, removed): (Vec<&String>, Vec<&String>) = (self.added.iter().collect(), self.removed.iter().collect());
        let ba = by_type(self.added.iter());
        let br = by_type(self.removed.iter());
        let bc = by_type(self.changed.iter().map(|c| &c.path));
        format!(
            "{{\n \"a\": {},\n \"b\": {},\n \"counts\": {{\n  \"a\": {},\n  \"b\": {},\n  \"added\": {},\n  \"removed\": {},\n  \"changed\": {}\n }},\n \"byType\": {{\n  \"added\": {},\n  \"removed\": {},\n  \"changed\": {}\n }},\n \"added\": {},\n \"removed\": {},\n \"changed\": {}\n}}",
            js(&self.a_name),
            js(&self.b_name),
            self.a_count,
            self.b_count,
            self.added.len(),
            self.removed.len(),
            self.changed.len(),
            json_counts(&ba, "  "),
            json_counts(&br, "  "),
            json_counts(&bc, "  "),
            json_list(&added, " "),
            json_list(&removed, " "),
            json_list(&changed, " "),
        )
    }

    /// `diff.md`: счётчики по типам и, для изменённых ресурсов, поля со старым → новым значением.
    /// `max_resources` — сколько изменённых ресурсов описать подробно.
    pub fn to_markdown(&self, max_resources: usize, strings: Option<&[StringsDiff]>) -> String {
        let mut s = String::new();
        s.push_str(&format!("# Отличия выгрузок\n\n- было: `{}` ({} файлов)\n- стало: `{}` ({} файлов)\n", self.a_name, self.a_count, self.b_name, self.b_count));
        s.push_str(&format!("- добавлено: {}, убрано: {}, изменено: {}\n\n", self.added.len(), self.removed.len(), self.changed.len()));
        let ba = by_type(self.added.iter());
        let br = by_type(self.removed.iter());
        let bc = by_type(self.changed.iter().map(|c| &c.path));
        let mut types: Vec<&String> = ba.keys().chain(br.keys()).chain(bc.keys()).collect();
        types.sort();
        types.dedup();
        if types.is_empty() {
            s.push_str("Отличий нет.\n");
        } else {
            s.push_str("## По типам ресурсов\n\n| Тип | добавлено | убрано | изменено |\n|---|---:|---:|---:|\n");
            for t in types {
                s.push_str(&format!("| {t} | {} | {} | {} |\n", ba.get(t).unwrap_or(&0), br.get(t).unwrap_or(&0), bc.get(t).unwrap_or(&0)));
            }
        }
        let list = |title: &str, v: &[String], s: &mut String| {
            if !v.is_empty() {
                s.push_str(&format!("\n## {title} ({})\n\n", v.len()));
                for p in v.iter().take(max_resources) {
                    s.push_str(&format!("- `{p}`\n"));
                }
                if v.len() > max_resources {
                    s.push_str(&format!("- … и ещё {}\n", v.len() - max_resources));
                }
            }
        };
        list("Добавлено", &self.added, &mut s);
        list("Убрано", &self.removed, &mut s);
        if !self.changed.is_empty() {
            s.push_str(&format!("\n## Изменённые ресурсы ({})\n", self.changed.len()));
            let mut last_type = "";
            for c in self.changed.iter().take(max_resources) {
                if type_of(&c.path) != last_type {
                    last_type = type_of(&c.path);
                    s.push_str(&format!("\n### {last_type}\n\n"));
                }
                s.push_str(&format!("- `{}`: полей изменено {}\n", c.path, c.fields));
                for f in &c.shown {
                    s.push_str(&format!("  - `{}`: {} → {}\n", if f.path.is_empty() { "(значение)" } else { &f.path }, f.old, f.new));
                }
                if c.fields > c.shown.len() {
                    s.push_str(&format!("  - … и ещё {}\n", c.fields - c.shown.len()));
                }
            }
            if self.changed.len() > max_resources {
                s.push_str(&format!("\n… и ещё {} изменённых ресурсов (полный список — в diff.json).\n", self.changed.len() - max_resources));
            }
        }
        if let Some(strs) = strings {
            s.push_str("\n## Таблицы строк (локализация)\n\n");
            for d in strs {
                s.push_str(&d.to_markdown());
            }
        }
        s
    }
}

/// Отличия таблицы строк одного языка (`<Язык>.json`: идентификатор → текст).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StringsDiff {
    pub lang: String,
    pub added: Vec<(String, String)>,
    pub removed: Vec<(String, String)>,
    pub changed: Vec<(String, String, String)>,
    /// Сколько строк показывать в отчёте.
    pub show: usize,
}

/// Сравнение двух таблиц строк (объекты `{"id": "текст"}`).
pub fn compare_strings(lang: &str, a: &Value, b: &Value, show: usize) -> Result<StringsDiff, String> {
    let (Some(x), Some(y)) = (a.as_object(), b.as_object()) else { return Err(format!("{lang}: таблица строк не объект")) };
    let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_string);
    let mut d = StringsDiff { lang: lang.to_string(), show, ..Default::default() };
    let mut ids: Vec<&String> = x.keys().chain(y.keys()).collect();
    ids.sort_by(|p, q| match (p.parse::<u64>(), q.parse::<u64>()) {
        (Ok(p), Ok(q)) => p.cmp(&q),
        _ => p.cmp(q),
    });
    ids.dedup();
    for id in ids {
        match (x.get(id), y.get(id)) {
            (Some(p), Some(q)) if p != q => d.changed.push((id.clone(), text(p), text(q))),
            (None, Some(q)) => d.added.push((id.clone(), text(q))),
            (Some(p), None) => d.removed.push((id.clone(), text(p))),
            _ => {}
        }
    }
    Ok(d)
}

fn clip(s: &str) -> String {
    let one: String = s.replace('\n', "\\n");
    if one.chars().count() > VALUE_CHARS {
        format!("{}…", one.chars().take(VALUE_CHARS).collect::<String>())
    } else {
        one
    }
}

impl StringsDiff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }

    pub fn to_markdown(&self) -> String {
        let mut s = format!("### {}: добавлено {}, убрано {}, изменено {}\n\n", self.lang, self.added.len(), self.removed.len(), self.changed.len());
        for (id, t) in self.added.iter().take(self.show) {
            s.push_str(&format!("- + `{id}`: {}\n", clip(t)));
        }
        for (id, t) in self.removed.iter().take(self.show) {
            s.push_str(&format!("- − `{id}`: {}\n", clip(t)));
        }
        for (id, o, n) in self.changed.iter().take(self.show) {
            s.push_str(&format!("- ~ `{id}`: {} → {}\n", clip(o), clip(n)));
        }
        s.push('\n');
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn json_diff_paths_and_limit() {
        let a = json!({"x": 1, "y": [1, 2, 3], "z": {"k": "a"}, "gone": 1});
        let b = json!({"x": 2, "y": [1, 5], "z": {"k": "a"}, "new": true});
        let mut out = Vec::new();
        let n = json_diff(&a, &b, "", &mut out, 100);
        let paths: Vec<&str> = out.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(paths, ["gone", "new", "x", "y.1", "y.2"]);
        assert_eq!(n, 5);
        assert_eq!((out[0].old.as_str(), out[0].new.as_str()), ("1", "(нет)"));
        let mut few = Vec::new();
        assert_eq!(json_diff(&a, &b, "", &mut few, 2), 5);
        assert_eq!(few.len(), 2);
    }

    #[test]
    fn long_values_are_cut() {
        let long = "я".repeat(200);
        let r = render(&json!(long));
        assert_eq!(r.chars().count(), VALUE_CHARS + 1);
        assert!(r.ends_with('…'));
        assert_eq!(render(&json!({"a": 1, "b": 2})), "{2 ключей}");
    }

    #[test]
    fn equal_bytes_or_equal_json_is_not_changed() {
        assert_eq!(compare_bytes("p", b"{\"a\":1}", b"{\"a\":1}").unwrap(), None);
        assert_eq!(compare_bytes("p", b"{\"a\":1,\"b\":2}", b"{ \"b\": 2,\n \"a\": 1 }").unwrap(), None);
        let c = compare_bytes("p", b"{\"a\":1}", b"{\"a\":2}").unwrap().unwrap();
        assert_eq!((c.fields, c.shown[0].path.as_str()), (1, "a"));
        assert!(compare_bytes("p", b"{", b"{}").is_err());
    }

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ens-pipeline-diff-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn dirs_added_removed_changed_and_json_shape() {
        let t = temp_dir("dirs");
        let (a, b) = (t.join("а"), t.join("б"));
        for d in [&a, &b] {
            std::fs::create_dir_all(d.join("T1")).unwrap();
            std::fs::create_dir_all(d.join("T2")).unwrap();
        }
        std::fs::write(a.join("T1/same.json"), "{\"v\":1}").unwrap();
        std::fs::write(b.join("T1/same.json"), "{\"v\": 1}").unwrap();
        std::fs::write(a.join("T1/chg.json"), "{\"v\":1}").unwrap();
        std::fs::write(b.join("T1/chg.json"), "{\"v\":2}").unwrap();
        std::fs::write(a.join("T2/old.json"), "{}").unwrap();
        std::fs::write(b.join("T2/new.json"), "{}").unwrap();
        std::fs::write(b.join(".ens-build"), "1
").unwrap(); // служебная метка — не ресурс
        let d = compare_dirs(&a, &b, 3).unwrap();
        assert_eq!((d.a_count, d.b_count), (3, 3));
        assert_eq!(d.added, ["T2/new.json"]);
        assert_eq!(d.removed, ["T2/old.json"]);
        assert_eq!(d.changed.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["T1/chg.json"]);
        let j = d.to_json();
        let v: Value = serde_json::from_str(&j).unwrap();
        assert_eq!(v["counts"]["changed"], 1);
        assert_eq!(v["byType"]["added"]["T2"], 1);
        assert_eq!(v["a"], "а");
        assert!(j.starts_with("{\n \"a\": \"а\",\n \"b\": \"б\",\n \"counts\": {\n  \"a\": 3,"));
        assert!(!j.ends_with('\n'));
        let md = d.to_markdown(10, None);
        assert!(md.contains("`v`: 1 → 2"), "{md}");
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn empty_diff_json_matches_old_style() {
        let d = DumpDiff { a_name: "x".into(), b_name: "y".into(), a_count: 2, b_count: 2, ..Default::default() };
        assert_eq!(
            d.to_json(),
            "{\n \"a\": \"x\",\n \"b\": \"y\",\n \"counts\": {\n  \"a\": 2,\n  \"b\": 2,\n  \"added\": 0,\n  \"removed\": 0,\n  \"changed\": 0\n },\n \"byType\": {\n  \"added\": {},\n  \"removed\": {},\n  \"changed\": {}\n },\n \"added\": [],\n \"removed\": [],\n \"changed\": []\n}"
        );
        assert!(d.to_markdown(5, None).contains("Отличий нет"));
    }

    #[test]
    fn strings_diff() {
        let a = json!({"1": "a", "2": "b", "10": "c"});
        let b = json!({"1": "a", "2": "B", "11": "d"});
        let d = compare_strings("En_Us", &a, &b, 5).unwrap();
        assert_eq!(d.added, [("11".to_string(), "d".to_string())]);
        assert_eq!(d.removed, [("10".to_string(), "c".to_string())]);
        assert_eq!(d.changed, [("2".to_string(), "b".to_string(), "B".to_string())]);
        assert!(d.to_markdown().contains("~ `2`: b → B"));
    }

    fn data(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../данные-игры").join(name)
    }

    /// Сверка с готовыми файлами: одинаковые по содержимому JSON (пути с `\` и `/` считаются равными).
    fn same_lists(a: &Value, b: &Value) -> bool {
        let norm = |v: &Value| -> Vec<String> {
            let mut x: Vec<String> = v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().replace('\\', "/")).collect();
            x.sort();
            x
        };
        norm(a) == norm(b)
    }

    #[test]
    #[ignore = "нужны выгрузки 27054636 и 27063612 (5 ГБ) и diff-27054636-27063612.json"]
    fn real_27054636_to_27063612() {
        let want: Value = serde_json::from_str(&std::fs::read_to_string(data("diff-27054636-27063612.json")).unwrap()).unwrap();
        let d = compare_dirs(&data("выгрузка-полная-build27054636"), &data("выгрузка-полная-build27063612"), 8).unwrap();
        let got: Value = serde_json::from_str(&d.to_json()).unwrap();
        assert_eq!(got, want);
    }

    #[test]
    #[ignore = "нужны выгрузки 26430625 и 27054636 и diff-26430625-27054636.json"]
    fn real_26430625_to_27054636() {
        let want: Value = serde_json::from_str(&std::fs::read_to_string(data("diff-26430625-27054636.json")).unwrap()).unwrap();
        let d = compare_dirs(&data("выгрузка-полная-build26430625"), &data("выгрузка-полная-build27054636"), 8).unwrap();
        let got: Value = serde_json::from_str(&d.to_json()).unwrap();
        for k in ["added", "removed", "changed"] {
            assert!(same_lists(&got[k], &want[k]), "{k}: {} против {}", got[k].as_array().unwrap().len(), want[k].as_array().unwrap().len());
        }
    }
}
