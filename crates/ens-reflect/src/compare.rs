//! Сравнение двух значений по правилам проекта (п. 4.2): объекты — по набору ключей (порядок
//! считается отдельно), массивы — поэлементно, целые — точно, дробные — по битам после
//! приведения к типу поля.

use crate::value::Value;

/// Одно расхождение: путь внутри документа и описание.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diff {
    pub path: String,
    pub what: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comparison {
    /// Расхождения по содержимому (не больше `max_diffs`).
    pub diffs: Vec<Diff>,
    /// Всего расхождений по содержимому, включая не записанные в `diffs`.
    pub diff_count: usize,
    /// Были объекты с одинаковым набором ключей, но в другом порядке.
    pub key_order_differs: bool,
}

impl Comparison {
    /// Содержимое равно (порядок ключей не учитывается).
    pub fn is_equal(&self) -> bool {
        self.diff_count == 0
    }
}

/// Краткая запись значения для сообщений.
pub fn brief(v: &Value) -> String {
    let s = match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Int(n) => n.to_string(),
        Value::UInt(n) => n.to_string(),
        Value::F32(x) => format!("{x:?} (f32)"),
        Value::Float(x) => format!("{x:?}"),
        Value::Str(s) => format!("{s:?}"),
        Value::Array(_) | Value::Prims(_) => format!("массив из {}", v.array_len().unwrap_or(0)),
        Value::Object(o) => format!("объект из {} ключей", o.len()),
    };
    if s.chars().count() > 80 {
        let cut: String = s.chars().take(80).collect();
        format!("{cut}…")
    } else {
        s
    }
}

fn float_equal_bits(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits()
}

/// Равны ли два простых значения (не массивы и не объекты); `None` — значения разного рода.
fn scalar_equal(a: &Value, b: &Value) -> Option<bool> {
    use Value::*;
    let int = |v: &Value| match v {
        Int(n) => Some(*n as i128),
        UInt(n) => Some(*n as i128),
        _ => None,
    };
    if let (Some(x), Some(y)) = (int(a), int(b)) {
        return Some(x == y);
    }
    match (a, b) {
        (Null, Null) => Some(true),
        (Bool(x), Bool(y)) => Some(x == y),
        (Str(x), Str(y)) => Some(x == y),
        (F32(x), F32(y)) => Some(float_equal_bits(*x as f64, *y as f64)),
        (Float(x), Float(y)) => Some(float_equal_bits(*x, *y)),
        // Тип поля f32: эталон хранит то же число как f64.
        (F32(x), Float(y)) | (Float(y), F32(x)) => {
            let yy = *y as f32;
            Some((x.is_nan() && yy.is_nan()) || x.to_bits() == yy.to_bits())
        }
        _ => None,
    }
}

struct Cmp {
    out: Comparison,
    max: usize,
    path: String,
}

impl Cmp {
    fn diff(&mut self, what: String) {
        self.out.diff_count += 1;
        if self.out.diffs.len() < self.max {
            self.out.diffs.push(Diff { path: if self.path.is_empty() { "(корень)".into() } else { self.path.clone() }, what });
        }
    }

    fn done(&self) -> bool {
        // Когда расхождений уже много, дальше не смотрим: отчёт всё равно обрезан.
        self.out.diff_count > self.max.max(1) * 4
    }

    fn values(&mut self, a: &Value, b: &Value) {
        if self.done() {
            return;
        }
        match (a, b) {
            (Value::Object(x), Value::Object(y)) => self.objects(x, y),
            _ if a.array_len().is_some() && b.array_len().is_some() => {
                let (la, lb) = (a.array_len().unwrap_or(0), b.array_len().unwrap_or(0));
                if la != lb {
                    self.diff(format!("длина массива {la} против {lb}"));
                    return;
                }
                let base = self.path.len();
                for i in 0..la {
                    if self.done() {
                        break;
                    }
                    let (Some(x), Some(y)) = (a.array_item(i), b.array_item(i)) else { break };
                    if scalar_equal(&x, &y) == Some(true) {
                        continue; // быстрый путь: без построения пути
                    }
                    self.path.push_str(&format!("[{i}]"));
                    self.values(&x, &y);
                    self.path.truncate(base);
                }
            }
            _ => match scalar_equal(a, b) {
                Some(true) => {}
                Some(false) => self.diff(format!("значения различаются: {} против {}", brief(a), brief(b))),
                None => self.diff(format!("разные виды значений: {} против {}", brief(a), brief(b))),
            },
        }
    }

    fn objects(&mut self, x: &[(crate::model::Name, Value)], y: &[(crate::model::Name, Value)]) {
        let only_x: Vec<&str> = x.iter().filter(|(k, _)| !y.iter().any(|(k2, _)| k2 == k)).map(|(k, _)| &**k).collect();
        let only_y: Vec<&str> = y.iter().filter(|(k, _)| !x.iter().any(|(k2, _)| k2 == k)).map(|(k, _)| &**k).collect();
        if !only_x.is_empty() || !only_y.is_empty() {
            self.diff(format!("ключи различаются: только у нас {only_x:?}, только в эталоне {only_y:?}"));
            return;
        }
        if x.iter().map(|(k, _)| k).ne(y.iter().map(|(k, _)| k)) {
            self.out.key_order_differs = true;
        }
        let base = self.path.len();
        for (k, va) in x {
            let Some((_, vb)) = y.iter().find(|(k2, _)| k2 == k) else { continue };
            self.path.push('.');
            self.path.push_str(k);
            self.values(va, vb);
            self.path.truncate(base);
        }
    }
}

/// Сравнивает `mine` (наш разбор) с `reference` (эталон). `max_diffs` — сколько расхождений записать.
pub fn compare_values(mine: &Value, reference: &Value, max_diffs: usize) -> Comparison {
    let mut c = Cmp { out: Comparison::default(), max: max_diffs, path: String::new() };
    c.values(mine, reference);
    c.out
}
