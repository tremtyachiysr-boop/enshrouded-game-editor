//! Описания типов как JSON (`ens types extract`) и сверка с эталонным `reflection_data.json`.

use std::collections::{BTreeMap, HashMap};

use crate::compare::compare_values;
use crate::error::{ReflectError, Result};
use crate::model::{flags_text, Attribute, TypeDef};
use crate::registry::TypeRegistry;
use crate::value::Value;

fn strings(v: &[String]) -> Value {
    Value::Array(v.iter().map(|s| Value::str(s)).collect())
}

fn attribute_json(reg: &TypeRegistry, a: &Attribute) -> Value {
    let mut o = Value::object();
    o.push("name", Value::str(&a.name));
    o.push("namespace", strings(&a.namespace));
    if let Some(t) = a.value_type {
        o.push("type", Value::str(&reg.get(t).qualified_name));
        if let Some(v) = &a.value {
            o.push("value", Value::str(v));
        }
    }
    o
}

fn attributes_json(reg: &TypeRegistry, list: &[Attribute]) -> Value {
    Value::Array(list.iter().map(|a| attribute_json(reg, a)).collect())
}

/// Один тип в нашем JSON. Ссылки на типы — полные имена; атрибуты — списком (в exe имя
/// атрибута у поля бывает дважды, словарь эталона одно вхождение теряет).
pub fn type_json(reg: &TypeRegistry, t: &TypeDef) -> Value {
    let mut o = Value::object();
    o.push("name", Value::str(&t.name));
    o.push("impactName", Value::str(&t.impact_name));
    o.push("qualifiedName", Value::str(&t.qualified_name));
    o.push("namespace", strings(&t.namespace));
    if let Some(i) = t.inner {
        o.push("innerType", Value::str(&reg.get(i).qualified_name));
    }
    o.push("size", Value::UInt(t.size as u64));
    o.push("alignment", Value::UInt(t.alignment as u64));
    o.push("elementAlignment", Value::UInt(t.element_alignment as u64));
    o.push("fieldCount", Value::UInt(t.field_count as u64));
    o.push("primitiveType", Value::str(t.kind.name()));
    o.push("flags", Value::str(&flags_text(t.flags)));
    o.push("nameHash", Value::UInt(t.name_hash() as u64));
    o.push("impactHash", Value::UInt(t.impact_hash() as u64));
    o.push("qualifiedHash", Value::UInt(t.qualified_hash as u64));
    o.push("internalHash", Value::UInt(t.internal_hash as u64));
    if !t.fields.is_empty() {
        o.push(
            "structFields",
            Value::Array(
                t.fields
                    .iter()
                    .map(|f| {
                        let mut fo = Value::object();
                        fo.push("name", Value::str(&f.name));
                        fo.push("type", Value::str(&reg.get(f.ty).qualified_name));
                        fo.push("dataOffset", Value::UInt(f.offset));
                        if !f.attributes.is_empty() {
                            fo.push("attributes", attributes_json(reg, &f.attributes));
                        }
                        fo
                    })
                    .collect(),
            ),
        );
    }
    if !t.enum_values.is_empty() {
        o.push(
            "enumFields",
            Value::Array(
                t.enum_values
                    .iter()
                    .map(|e| {
                        let mut eo = Value::object();
                        eo.push("name", Value::str(&e.name));
                        eo.push("value", if e.value >= 0 { Value::UInt(e.value as u64) } else { Value::Int(e.value) });
                        eo
                    })
                    .collect(),
            ),
        );
    }
    if !t.variant_types.is_empty() {
        o.push(
            "variantTypes",
            Value::Array(t.variant_types.iter().map(|&v| Value::str(&reg.get(v).qualified_name)).collect()),
        );
    }
    if let Some(d) = &t.default_value {
        o.push("defaultValue", Value::Prims(crate::value::PrimArray::U8(d.clone())));
    }
    if !t.attributes.is_empty() {
        o.push("attributes", attributes_json(reg, &t.attributes));
    }
    o
}

/// Все типы в JSON: `{"version", "typeCount", "types": [...]}` в порядке записей в exe.
pub fn registry_json(reg: &TypeRegistry, version: Option<&str>) -> Value {
    let mut o = Value::object();
    o.push("version", version.map_or(Value::Null, Value::str));
    o.push("typeCount", Value::UInt(reg.len() as u64));
    o.push("types", Value::Array(reg.types().iter().map(|t| type_json(reg, t)).collect()));
    o
}

/// Итог сверки типов с эталоном.
#[derive(Debug, Default)]
pub struct TypesComparison {
    pub mine: usize,
    pub reference: usize,
    /// Типы, у которых совпало всё сравниваемое.
    pub matched: usize,
    /// Типы без пары в эталоне (по хешу) и наоборот.
    pub only_mine: Vec<String>,
    pub only_reference: Vec<String>,
    /// (полное имя типа, вид расхождения, подробности) — не больше `max_listed`.
    pub mismatches: Vec<(String, String, String)>,
    /// Число расхождений по видам.
    pub mismatch_counts: BTreeMap<String, u64>,
    /// Сколько элементов сравнено (поля, значения перечислений, атрибуты…).
    pub compared: BTreeMap<&'static str, u64>,
}

impl TypesComparison {
    pub fn is_equal(&self) -> bool {
        self.mine == self.reference
            && self.matched == self.mine
            && self.only_mine.is_empty()
            && self.only_reference.is_empty()
    }
}

struct Ctx<'a> {
    ref_types: &'a [Value],
}

impl<'a> Ctx<'a> {
    fn rq(&self, idx: &Value) -> Option<&'a str> {
        self.ref_types.get(idx.as_u64()? as usize)?.get("qualifiedName")?.as_str()
    }

    /// Атрибуты эталона (словарь по имени) с типом по полному имени.
    fn ref_attrs(&self, obj: Option<&Value>) -> Vec<(String, Value)> {
        let Some(items) = obj.and_then(|o| o.as_object()) else { return Vec::new() };
        items
            .iter()
            .map(|(k, v)| {
                let mut n = Value::object();
                for (kk, vv) in v.as_object().unwrap_or(&[]) {
                    if &**kk == "type" {
                        n.push("type", self.rq(vv).map_or(Value::Null, Value::str));
                    } else {
                        n.push(kk, vv.clone());
                    }
                }
                (k.to_string(), n)
            })
            .collect()
    }
}

/// Атрибуты как словарь эталона: место первого вхождения имени, значение последнего.
fn expected_attrs(reg: &TypeRegistry, list: &[Attribute]) -> Vec<(String, Value)> {
    let mut out: Vec<(String, Value)> = Vec::new();
    for a in list {
        let v = attribute_json(reg, a);
        match out.iter_mut().find(|(k, _)| *k == a.name) {
            Some(slot) => slot.1 = v,
            None => out.push((a.name.clone(), v)),
        }
    }
    out
}

/// Сравнивает наши типы с `reflection_data.json` по ключу `qualifiedHash`; ссылки на типы — через
/// полные имена; номера (`index`, `type`, `innerType` в эталоне) и значения по умолчанию рядом с
/// атрибутами редактора учитываются так же, как в описании `типы-в-exe.md`.
pub fn compare_types(reg: &TypeRegistry, reference: &Value, max_listed: usize) -> Result<TypesComparison> {
    let ref_types = match reference.get("types") {
        Some(Value::Array(a)) => a.as_slice(),
        _ => return Err(ReflectError::Inconsistent("в эталоне нет массива types".into())),
    };
    let cx = Ctx { ref_types };
    let mut by_hash: HashMap<u64, &Value> = HashMap::with_capacity(ref_types.len());
    for t in ref_types {
        if let Some(h) = t.get("qualifiedHash").and_then(Value::as_u64) {
            by_hash.insert(h, t);
        }
    }
    let mut res = TypesComparison { mine: reg.len(), reference: ref_types.len(), ..Default::default() };
    let count = |res: &mut TypesComparison, k: &'static str, n: u64| *res.compared.entry(k).or_insert(0) += n;
    let mut seen = std::collections::HashSet::new();

    for t in reg.types() {
        seen.insert(t.qualified_hash as u64);
        let Some(r) = by_hash.get(&(t.qualified_hash as u64)) else {
            res.only_mine.push(t.qualified_name.clone());
            continue;
        };
        let mut kinds: Vec<(&'static str, String)> = Vec::new();
        let num = |k: &str| r.get(k).and_then(Value::as_u64);
        let text = |k: &str| r.get(k).and_then(Value::as_str);
        let same_str = |k: &str, mine: &str| text(k) == Some(mine);

        if !same_str("name", &t.name) {
            kinds.push(("name", String::new()));
        }
        if !same_str("impactName", &t.impact_name) {
            kinds.push(("impactName", String::new()));
        }
        if !same_str("qualifiedName", &t.qualified_name) {
            kinds.push(("qualifiedName", format!("{:?} против {:?}", t.qualified_name, text("qualifiedName"))));
        }
        let ns: Vec<String> = match r.get("namespace") {
            Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
            _ => Vec::new(),
        };
        if ns != t.namespace {
            kinds.push(("namespace", String::new()));
        }
        for (k, mine) in [
            ("size", t.size as u64),
            ("alignment", t.alignment as u64),
            ("elementAlignment", t.element_alignment as u64),
            ("fieldCount", t.field_count as u64),
            ("nameHash", t.name_hash() as u64),
            ("impactHash", t.impact_hash() as u64),
            ("qualifiedHash", t.qualified_hash as u64),
            ("internalHash", t.internal_hash as u64),
        ] {
            if num(k) != Some(mine) {
                kinds.push((k, format!("{mine} против {:?}", num(k))));
            }
        }
        if !same_str("primitiveType", t.kind.name()) {
            kinds.push(("primitiveType", format!("{} против {:?}", t.kind.name(), text("primitiveType"))));
        }
        if !same_str("flags", &flags_text(t.flags)) {
            kinds.push(("flags", String::new()));
        }
        let mine_inner = t.inner.map(|i| reg.get(i).qualified_name.as_str());
        let ref_inner = r.get("innerType").map(|v| cx.rq(v));
        match (mine_inner, ref_inner) {
            (None, None) => {}
            (Some(a), Some(Some(b))) if a == b => {}
            _ => kinds.push(("innerType", format!("{:?} против {:?}", mine_inner, ref_inner))),
        }

        // Поля структуры.
        let ref_fields = r.get("structFields").and_then(|v| v.as_object());
        match (t.fields.is_empty(), ref_fields) {
            (true, None) => {}
            (true, Some(f)) if f.is_empty() => {}
            (_, None) => kinds.push(("structFields-наличие", String::new())),
            (_, Some(rf)) if rf.len() != t.fields.len() => {
                kinds.push(("structFields-число", format!("{} против {}", t.fields.len(), rf.len())))
            }
            (_, Some(rf)) => {
                for (f, (_, b)) in t.fields.iter().zip(rf.iter()) {
                    count(&mut res, "полей", 1);
                    let ok = b.get("name").and_then(Value::as_str) == Some(&f.name)
                        && b.get("dataOffset").and_then(Value::as_u64) == Some(f.offset)
                        && b.get("type").and_then(|x| cx.rq(x)) == Some(reg.get(f.ty).qualified_name.as_str());
                    if !ok {
                        kinds.push(("поле", format!("{}.{}", t.qualified_name, f.name)));
                    }
                    count(&mut res, "атрибутов полей", f.attributes.len() as u64);
                    if let Some(d) = attrs_diff(reg, &cx, &f.attributes, b.get("attributes")) {
                        kinds.push(("атрибуты поля", format!("{}.{}: {d}", t.qualified_name, f.name)));
                    }
                }
            }
        }
        // Значения перечисления: имя, значение, порядок.
        let ref_enum = r.get("enumFields").and_then(|v| v.as_object());
        match (t.enum_values.is_empty(), ref_enum) {
            (true, None) => {}
            (true, Some(f)) if f.is_empty() => {}
            (_, None) => kinds.push(("enumFields-наличие", String::new())),
            (_, Some(re)) => {
                count(&mut res, "значений перечислений", re.len() as u64);
                let mine: Vec<(&str, i64)> = t.enum_values.iter().map(|e| (&*e.name, e.value)).collect();
                let theirs: Vec<(&str, Option<i64>)> = re
                    .iter()
                    .map(|(_, v)| (v.get("name").and_then(Value::as_str).unwrap_or(""), v.get("value").and_then(Value::as_i64)))
                    .collect();
                if mine.len() != theirs.len() || mine.iter().zip(&theirs).any(|(a, b)| (a.0, Some(a.1)) != *b) {
                    kinds.push(("значения перечисления", String::new()));
                }
            }
        }
        // Значение по умолчанию.
        let ref_default = r.get("defaultValue");
        match (&t.default_value, ref_default) {
            (None, None) => {}
            (Some(d), Some(rd)) => {
                count(&mut res, "значений по умолчанию", 1);
                let mine = Value::Prims(crate::value::PrimArray::U8(d.clone()));
                if !compare_values(&mine, rd, 1).is_equal() {
                    kinds.push(("defaultValue", String::new()));
                }
            }
            _ => kinds.push(("defaultValue-наличие", String::new())),
        }
        // Атрибуты типа.
        count(&mut res, "атрибутов типов", t.attributes.len() as u64);
        if let Some(d) = attrs_diff(reg, &cx, &t.attributes, r.get("attributes")) {
            kinds.push(("атрибуты типа", d));
        }
        if !t.variant_types.is_empty() {
            count(&mut res, "типов с таблицей вариантов (в эталоне её нет)", 1);
        }

        if kinds.is_empty() {
            res.matched += 1;
        } else {
            for (kind, detail) in kinds {
                *res.mismatch_counts.entry(kind.to_string()).or_insert(0) += 1;
                if res.mismatches.len() < max_listed {
                    res.mismatches.push((t.qualified_name.clone(), kind.to_string(), detail));
                }
            }
        }
    }
    for (h, r) in &by_hash {
        if !seen.contains(h) {
            res.only_reference.push(r.get("qualifiedName").and_then(Value::as_str).unwrap_or("?").to_string());
        }
    }
    res.only_reference.sort();
    Ok(res)
}

/// Сравнение списка атрибутов с эталонным словарём; `Some(описание)` при расхождении.
fn attrs_diff(reg: &TypeRegistry, cx: &Ctx<'_>, mine: &[Attribute], reference: Option<&Value>) -> Option<String> {
    let exp = expected_attrs(reg, mine);
    let got = cx.ref_attrs(reference);
    if exp.iter().map(|(k, _)| k).ne(got.iter().map(|(k, _)| k)) {
        return Some("имена или порядок атрибутов".into());
    }
    for ((k, a), (_, b)) in exp.iter().zip(&got) {
        if !compare_values(a, b, 1).is_equal() {
            return Some(format!("атрибут {k}"));
        }
    }
    None
}
