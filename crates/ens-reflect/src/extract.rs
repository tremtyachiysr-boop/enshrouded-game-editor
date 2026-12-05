//! Извлечение описаний типов из `enshrouded.exe` (только чтение байт файла).
//!
//! Раскладка записей — в `форматы/типы-в-exe.md`. Записи находятся просмотром `.rdata`
//! без привязки к адресам: признак записи — совпадение FNV-1a32 полного имени с хешем в записи.

use std::collections::HashMap;
use std::sync::Arc;

use crate::error::{ReflectError, Result};
use crate::hash::fnv1a32;
use crate::model::{Attribute, EnumValue, Field, Kind, TypeDef, TypeId};
use crate::pe::Pe;
use crate::registry::TypeRegistry;

/// Размер записи типа.
const REC: usize = 0xA8;
/// Наименьшее правдоподобное число типов в настоящем exe.
pub const MIN_TYPES: usize = 1000;
/// Предел числа элементов в таблицах: защита от мусора при изменившейся раскладке.
const MAX_COUNT: u64 = 1 << 24;

fn layout(s: impl Into<String>) -> ReflectError {
    ReflectError::Layout(s.into())
}

struct Ctx<'a> {
    pe: &'a Pe<'a>,
    d: &'a [u8],
    addr_to_id: HashMap<u64, u32>,
    ns_cache: HashMap<u64, Vec<String>>,
}

fn u32_at(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(d[o..o + 4].try_into().expect("длина 4"))
}
fn u64_at(d: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(d[o..o + 8].try_into().expect("длина 8"))
}
fn i64_at(d: &[u8], o: usize) -> i64 {
    i64::from_le_bytes(d[o..o + 8].try_into().expect("длина 8"))
}
fn u16_at(d: &[u8], o: usize) -> u16 {
    u16::from_le_bytes(d[o..o + 2].try_into().expect("длина 2"))
}

impl<'a> Ctx<'a> {
    /// Байты по указателю; проверяет границы и NUL после строки.
    fn string(&self, ptr: u64, len: u64) -> Result<String> {
        if len == 0 {
            return Ok(String::new());
        }
        let o = self.pe.va_to_offset(ptr).ok_or_else(|| layout(format!("указатель строки {ptr:#x} вне файла")))?;
        let end = o
            .checked_add(len as usize)
            .filter(|&e| e < self.d.len())
            .ok_or_else(|| layout(format!("строка по {ptr:#x} длиной {len} выходит за файл")))?;
        if self.d[end] != 0 {
            return Err(layout(format!("строка по {ptr:#x} не оканчивается NUL")));
        }
        String::from_utf8(self.d[o..end].to_vec()).map_err(|_| layout(format!("строка по {ptr:#x} не UTF-8")))
    }

    fn at(&self, ptr: u64, need: usize, what: &str) -> Result<usize> {
        let o = self.pe.va_to_offset(ptr).ok_or_else(|| layout(format!("{what}: указатель {ptr:#x} вне файла")))?;
        if o + need > self.d.len() {
            return Err(layout(format!("{what}: таблица по {ptr:#x} выходит за файл")));
        }
        Ok(o)
    }

    fn namespace(&mut self, mut ptr: u64) -> Result<Vec<String>> {
        if let Some(v) = self.ns_cache.get(&ptr) {
            return Ok(v.clone());
        }
        let start = ptr;
        let mut out = Vec::new();
        while ptr != 0 {
            let o = self.at(ptr, 24, "узел пространства имён")?;
            out.push(self.string(u64_at(self.d, o), u64_at(self.d, o + 8))?);
            ptr = u64_at(self.d, o + 16);
            if out.len() > 64 {
                return Err(layout("цепочка пространств имён не кончается"));
            }
        }
        out.reverse();
        self.ns_cache.insert(start, out.clone());
        Ok(out)
    }

    fn type_ref(&self, ptr: u64, what: &str) -> Result<TypeId> {
        self.addr_to_id
            .get(&ptr)
            .map(|&i| TypeId(i))
            .ok_or_else(|| layout(format!("{what}: адрес {ptr:#x} не является записью типа")))
    }

    fn attributes(&mut self, ptr: u64, count: u64) -> Result<Vec<Attribute>> {
        if count == 0 {
            return Ok(Vec::new());
        }
        if count > MAX_COUNT {
            return Err(layout(format!("число атрибутов {count} неправдоподобно")));
        }
        let o = self.at(ptr, count as usize * 24, "таблица атрибутов")?;
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count as usize {
            let p = o + i * 24;
            let (desc, vptr, vlen) = (u64_at(self.d, p), u64_at(self.d, p + 8), u64_at(self.d, p + 16));
            let d = self.at(desc, 32, "описатель атрибута")?;
            let (nsp, nptr, nlen, tptr) =
                (u64_at(self.d, d), u64_at(self.d, d + 8), u64_at(self.d, d + 16), u64_at(self.d, d + 24));
            let name = self.string(nptr, nlen)?;
            let namespace = self.namespace(nsp)?;
            let (value_type, value) = if tptr != 0 {
                let t = self.type_ref(tptr, "тип значения атрибута")?;
                (Some(t), if vlen > 0 { Some(self.string(vptr, vlen)?) } else { None })
            } else {
                if vlen != 0 {
                    return Err(layout(format!("атрибут {name}: есть значение, но нет типа")));
                }
                (None, None)
            };
            out.push(Attribute { name, namespace, value_type, value });
        }
        Ok(out)
    }
}

/// Находит и разбирает все записи типов. `min_types` — наименьшее правдоподобное число.
pub fn extract_types_min(exe: &[u8], min_types: usize) -> Result<Vec<TypeDef>> {
    let pe = Pe::parse(exe)?;
    let rdata = pe.section(".rdata").ok_or_else(|| ReflectError::BadPe("нет секции .rdata".into()))?;
    let lo = pe.image_base + rdata.rva as u64;
    let hi = lo + rdata.raw_size as u64;
    let (ro, rsz) = (rdata.raw_offset as usize, rdata.raw_size as usize);
    if ro + rsz > exe.len() {
        return Err(ReflectError::BadPe("секция .rdata выходит за файл".into()));
    }
    let in_rdata = |p: u64| p >= lo && p < hi;
    let ok_len = |l: u64| l > 0 && l < 4096;

    // 1) Поиск записей: шаг 8 по .rdata.
    let mut recs: Vec<usize> = Vec::new();
    let mut o = ro;
    let end = (ro + rsz).saturating_sub(REC);
    while o < end {
        let (a, al, b, bl, c, cl) = (
            u64_at(exe, o),
            u64_at(exe, o + 8),
            u64_at(exe, o + 16),
            u64_at(exe, o + 24),
            u64_at(exe, o + 32),
            u64_at(exe, o + 40),
        );
        if in_rdata(a) && in_rdata(b) && in_rdata(c) && ok_len(al) && ok_len(bl) && ok_len(cl) {
            let co = (c - lo) as usize + ro;
            let ce = co + cl as usize;
            if ce < exe.len() && exe[ce] == 0 && fnv1a32(&exe[co..ce]) == u32_at(exe, o + 0x50) {
                recs.push(o);
            }
        }
        o += 8;
    }
    if recs.len() < min_types {
        return Err(layout(format!(
            "найдено только {} записей типов (ожидалось не меньше {min_types}): раскладка записи, вероятно, изменилась",
            recs.len()
        )));
    }
    let mut addr_to_id = HashMap::with_capacity(recs.len());
    for (i, &o) in recs.iter().enumerate() {
        let va = pe.offset_to_va(o).ok_or_else(|| layout("запись типа вне секций"))?;
        addr_to_id.insert(va, i as u32);
    }
    let mut cx = Ctx { pe: &pe, d: exe, addr_to_id, ns_cache: HashMap::new() };

    // 2) Разбор записей.
    let mut types = Vec::with_capacity(recs.len());
    for &o in &recs {
        let name = cx.string(u64_at(exe, o), u64_at(exe, o + 8))?;
        let impact_name = cx.string(u64_at(exe, o + 0x10), u64_at(exe, o + 0x18))?;
        let qualified_name = cx.string(u64_at(exe, o + 0x20), u64_at(exe, o + 0x28))?;
        let namespace = cx.namespace(u64_at(exe, o + 0x30))?;
        let inner_ptr = u64_at(exe, o + 0x38);
        let inner = if inner_ptr != 0 { Some(cx.type_ref(inner_ptr, &format!("{qualified_name}: inner"))?) } else { None };
        let size = u32_at(exe, o + 0x40);
        let alignment = u16_at(exe, o + 0x44);
        let element_alignment = u16_at(exe, o + 0x46);
        let field_count = u32_at(exe, o + 0x48);
        let kind_code = exe[o + 0x4C];
        let flags = exe[o + 0x4D];
        let kind = Kind::from_code(kind_code)
            .ok_or_else(|| layout(format!("{qualified_name}: неизвестный код вида {kind_code}")))?;
        if u16_at(exe, o + 0x4E) != 0 {
            return Err(layout(format!("{qualified_name}: слово по +0x4E не равно 0")));
        }
        let qualified_hash = u32_at(exe, o + 0x50);
        let internal_hash = u32_at(exe, o + 0x54);
        let (sf, ef, vf) = (u64_at(exe, o + 0x58), u64_at(exe, o + 0x60), u64_at(exe, o + 0x68));
        let (dv, dvlen) = (u64_at(exe, o + 0x70), u64_at(exe, o + 0x78));
        let (at, atn) = (u64_at(exe, o + 0x80), u64_at(exe, o + 0x88));
        if field_count as u64 > MAX_COUNT {
            return Err(layout(format!("{qualified_name}: fieldCount {field_count} неправдоподобен")));
        }
        let fc = field_count as usize;

        let mut fields = Vec::new();
        if sf != 0 {
            let fo = cx.at(sf, fc * 0x30, &format!("{qualified_name}: таблица полей"))?;
            for i in 0..fc {
                let p = fo + i * 0x30;
                let fname = cx.string(u64_at(exe, p), u64_at(exe, p + 8))?;
                let ty = cx.type_ref(u64_at(exe, p + 0x10), &format!("{qualified_name}.{fname}: тип поля"))?;
                let attributes = cx.attributes(u64_at(exe, p + 0x20), u64_at(exe, p + 0x28))?;
                fields.push(Field { name: Arc::from(fname), ty, offset: u64_at(exe, p + 0x18), attributes });
            }
        }
        let mut enum_values = Vec::new();
        if ef != 0 {
            let eo = cx.at(ef, fc * 0x28, &format!("{qualified_name}: таблица значений"))?;
            for i in 0..fc {
                let p = eo + i * 0x28;
                let vname = cx.string(u64_at(exe, p), u64_at(exe, p + 8))?;
                if u64_at(exe, p + 0x20) != 0 {
                    return Err(layout(format!("{qualified_name}.{vname}: у значения перечисления есть атрибуты")));
                }
                enum_values.push(EnumValue { name: Arc::from(vname), value: i64_at(exe, p + 0x10) });
            }
        }
        let mut variant_types = Vec::new();
        if vf != 0 {
            let vo = cx.at(vf, fc * 8, &format!("{qualified_name}: таблица вариантов"))?;
            for i in 0..fc {
                variant_types.push(cx.type_ref(u64_at(exe, vo + i * 8), &format!("{qualified_name}: элемент таблицы вариантов"))?);
            }
        }
        let default_value = if dv != 0 {
            if dvlen > 1 << 24 {
                return Err(layout(format!("{qualified_name}: длина значения по умолчанию {dvlen} неправдоподобна")));
            }
            let d0 = cx.at(dv, dvlen as usize, &format!("{qualified_name}: значение по умолчанию"))?;
            Some(exe[d0..d0 + dvlen as usize].to_vec())
        } else {
            if dvlen != 0 {
                return Err(layout(format!("{qualified_name}: длина значения по умолчанию без указателя")));
            }
            None
        };
        let attributes = cx.attributes(at, atn)?;
        types.push(TypeDef {
            name,
            impact_name,
            qualified_name,
            namespace,
            inner,
            size,
            alignment,
            element_alignment,
            field_count,
            kind,
            flags,
            qualified_hash,
            internal_hash,
            fields,
            enum_values,
            variant_types,
            default_value,
            attributes,
        });
    }
    Ok(types)
}

/// Все типы из байт exe; меньше тысячи записей — отказ.
pub fn extract_types(exe: &[u8]) -> Result<Vec<TypeDef>> {
    extract_types_min(exe, MIN_TYPES)
}

/// Типы из exe сразу в реестр, с самопроверкой (`TypeRegistry::check`): при нарушениях — отказ.
pub fn load_registry(exe: &[u8]) -> Result<TypeRegistry> {
    let reg = TypeRegistry::new(extract_types(exe)?)?;
    let problems = reg.check();
    if !problems.is_empty() {
        return Err(ReflectError::Inconsistent(format!(
            "самопроверка типов не прошла ({} и далее): {}",
            problems.len(),
            problems.iter().take(5).cloned().collect::<Vec<_>>().join("; ")
        )));
    }
    Ok(reg)
}
