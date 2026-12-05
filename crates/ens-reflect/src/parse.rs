//! Разбор блоба ресурса по описанию типа (`форматы/ресурс.md`) с маской покрытия байтов.

use std::collections::BTreeMap;

use crate::error::{ReflectError, Result};
use crate::hash::guid_text;
use crate::model::{Kind, Name, TypeId};
use crate::registry::TypeRegistry;
use crate::value::{PrimArray, Value};

const MAX_DEPTH: usize = 256;

/// Покрытие байтов блоба разбором.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    pub total: u64,
    /// Байты, прочитанные полями (помеченные хотя бы раз).
    pub read: u64,
    /// Непрочитанные нулевые байты (набивка структур, выравнивание блоков).
    pub unread_zero: u64,
    /// Непрочитанные ненулевые байты: должно быть 0.
    pub unread_nonzero: u64,
    /// Байты, прочитанные повторно (блоки пересеклись): должно быть 0.
    pub overlap: u64,
}

impl Coverage {
    /// Все байты прочитаны или нулевые, и ничего не прочитано дважды.
    pub fn is_complete(&self) -> bool {
        self.unread_nonzero == 0 && self.overlap == 0
    }

    pub fn add(&mut self, o: &Coverage) {
        self.total += o.total;
        self.read += o.read;
        self.unread_zero += o.unread_zero;
        self.unread_nonzero += o.unread_nonzero;
        self.overlap += o.overlap;
    }
}

/// Результат разбора.
#[derive(Debug)]
pub struct ParsedResource {
    pub root: TypeId,
    /// Объект корневой структуры (без служебных ключей `$type`, `$guid`, `$part`).
    pub value: Value,
    pub coverage: Coverage,
    /// Необычное, но не ошибочное: случаи, которых в данных этой сборки не было
    /// (значение перечисления без имени, NaN, не UTF-8 и т.п.), по числу.
    pub notes: BTreeMap<&'static str, u64>,
}

impl ParsedResource {
    /// Документ как в выгрузке: поля корня и в конце `$type`, `$guid`, `$part`.
    pub fn into_document(self, reg: &TypeRegistry, guid: &str, part: u32) -> Value {
        let mut v = self.value;
        v.push("$type", Value::str(&reg.get(self.root).qualified_name));
        v.push("$guid", Value::str(guid));
        v.push("$part", Value::UInt(part as u64));
        v
    }
}

/// Разборщик ресурсов. Держит буфер маски между вызовами.
pub struct ResourceParser<'a> {
    reg: &'a TypeRegistry,
    mask: Vec<u8>,
}

impl<'a> ResourceParser<'a> {
    pub fn new(reg: &'a TypeRegistry) -> Self {
        ResourceParser { reg, mask: Vec::new() }
    }

    /// Разбирает блоб ресурса корневого типа с хешем `type_hash`.
    pub fn parse(&mut self, type_hash: u32, blob: &[u8]) -> Result<ParsedResource> {
        let reg = self.reg;
        let root = reg.by_hash(type_hash).ok_or(ReflectError::UnknownType(type_hash))?;
        let rid = reg.resolve(root);
        let rt = reg.get(rid);
        if rt.kind != Kind::Struct {
            return Err(ReflectError::Parse(format!("корневой тип {} не структура", rt.qualified_name)));
        }
        if (blob.len() as u64) < rt.size as u64 {
            return Err(ReflectError::Parse(format!(
                "блоб ({} байт) короче типа {} ({} байт)",
                blob.len(),
                rt.qualified_name,
                rt.size
            )));
        }
        self.mask.clear();
        self.mask.resize(blob.len(), 0);
        let mut run = Run { reg, buf: blob, mask: &mut self.mask, overlap: 0, notes: BTreeMap::new() };
        let value = run.read(rid, 0, 0).map_err(|e| match e {
            ReflectError::Parse(s) => ReflectError::Parse(format!("{}: {s}", rt.qualified_name)),
            e => e,
        })?;
        let read = run.mask.iter().filter(|&&m| m != 0).count() as u64;
        let unread_nonzero =
            blob.iter().zip(run.mask.iter()).filter(|(&b, &m)| m == 0 && b != 0).count() as u64;
        let total = blob.len() as u64;
        let coverage = Coverage {
            total,
            read,
            unread_zero: total - read - unread_nonzero,
            unread_nonzero,
            overlap: run.overlap,
        };
        Ok(ParsedResource { root, value, coverage, notes: run.notes })
    }
}

struct Run<'r> {
    reg: &'r TypeRegistry,
    buf: &'r [u8],
    mask: &'r mut Vec<u8>,
    overlap: u64,
    notes: BTreeMap<&'static str, u64>,
}

fn perr<T>(s: String) -> Result<T> {
    Err(ReflectError::Parse(s))
}

impl<'r> Run<'r> {
    fn note(&mut self, what: &'static str) {
        *self.notes.entry(what).or_insert(0) += 1;
    }

    /// Помечает байты прочитанными; выход за блоб — ошибка.
    fn mark(&mut self, off: u64, n: u64) -> Result<()> {
        let end = off.checked_add(n).filter(|&e| e <= self.buf.len() as u64);
        let Some(end) = end else {
            return perr(format!("чтение {n} байт с {off} выходит за блоб длиной {}", self.buf.len()));
        };
        if n > 0 {
            let sl = &mut self.mask[off as usize..end as usize];
            self.overlap += sl.iter().filter(|&&m| m != 0).count() as u64;
            sl.fill(1);
        }
        Ok(())
    }

    fn bytes(&mut self, off: u64, n: u64) -> Result<&'r [u8]> {
        self.mark(off, n)?;
        let buf: &'r [u8] = self.buf;
        Ok(&buf[off as usize..(off + n) as usize])
    }

    fn u32_at(&mut self, off: u64) -> Result<u32> {
        let b = self.bytes(off, 4)?;
        Ok(u32::from_le_bytes(b.try_into().expect("длина 4")))
    }

    /// Адрес `p + rel`; выход за u64 или блоб ловит следующая проверка границ.
    fn target(&self, p: u64, rel: u32) -> u64 {
        p + rel as u64
    }

    fn read(&mut self, id: TypeId, off: u64, depth: usize) -> Result<Value> {
        if depth > MAX_DEPTH {
            return perr("слишком глубокая вложенность".into());
        }
        let reg = self.reg;
        let t = reg.get(id);
        match t.kind {
            Kind::Bool => {
                let b = self.bytes(off, 1)?[0];
                if b > 1 {
                    self.note("BOOL не 0 и не 1");
                }
                Ok(Value::Bool(b != 0))
            }
            Kind::UInt8 | Kind::SInt8 | Kind::UInt16 | Kind::SInt16 | Kind::UInt32 | Kind::SInt32 | Kind::UInt64
            | Kind::SInt64 | Kind::Float32 => self.number(t.kind, off),
            Kind::Typedef => {
                let inner = t.inner.expect("TYPEDEF проверен реестром");
                self.read(reg.resolve(inner), off, depth)
            }
            Kind::Enum => {
                let base = reg.get(reg.resolve(t.inner.ok_or_else(|| ReflectError::Parse(format!("{}: нет базового типа", t.qualified_name)))?));
                if !base.kind.is_primitive() || base.kind == Kind::Bool || base.kind == Kind::Float32 {
                    return perr(format!("{}: базовый тип перечисления не целое", t.qualified_name));
                }
                let v = match self.number(base.kind, off)? {
                    Value::Int(n) => n,
                    Value::UInt(n) => n as i64,
                    _ => unreachable!("целое"),
                };
                match reg.enum_name(id, v) {
                    Some(name) => Ok(Value::Str(name.clone())),
                    None => {
                        self.note("значение перечисления без имени");
                        Ok(if v >= 0 { Value::UInt(v as u64) } else { Value::Int(v) })
                    }
                }
            }
            Kind::Bitmask8 | Kind::Bitmask16 | Kind::Bitmask32 | Kind::Bitmask64 => {
                let size = t.size as u64;
                if !matches!(size, 1 | 2 | 4 | 8) {
                    return perr(format!("{}: размер маски {size}", t.qualified_name));
                }
                let b = self.bytes(off, size)?;
                let mut raw = [0u8; 8];
                raw[..size as usize].copy_from_slice(b);
                let bits = u64::from_le_bytes(raw);
                let en = reg.get(reg.resolve(t.inner.ok_or_else(|| ReflectError::Parse(format!("{}: нет перечисления", t.qualified_name)))?));
                let mut names: Vec<Value> = Vec::new();
                let mut known = 0u64;
                for ev in &en.enum_values {
                    if (0..size as i64 * 8).contains(&ev.value) {
                        known |= 1 << ev.value;
                        if bits >> ev.value & 1 == 1 {
                            names.push(Value::Str(ev.name.clone()));
                        }
                    }
                }
                if bits & !known != 0 {
                    self.note("бит маски без имени");
                }
                Ok(Value::Array(names))
            }
            Kind::Struct => {
                let flat = reg.flat_fields(id);
                let mut out: Vec<(Name, Value)> = Vec::with_capacity(flat.len());
                for f in flat {
                    out.push((f.name.clone(), self.read(f.ty, off + f.offset, depth + 1)?));
                }
                Ok(Value::Object(out))
            }
            Kind::StaticArray => {
                let inner = reg.resolve(t.inner.expect("проверено реестром"));
                self.array(inner, off, t.field_count as u64, depth)
            }
            Kind::BlobArray => {
                let inner = reg.resolve(t.inner.ok_or_else(|| ReflectError::Parse(format!("{}: нет типа элемента", t.qualified_name)))?);
                let h = self.bytes(off, 8)?;
                let rel = u32::from_le_bytes(h[..4].try_into().expect("длина 4"));
                let count = u32::from_le_bytes(h[4..].try_into().expect("длина 4")) as u64;
                if count == 0 {
                    if rel != 0 {
                        self.note("пустой массив с ненулевым смещением");
                    }
                    return Ok(Value::Array(Vec::new()));
                }
                if rel == 0 {
                    self.note("массив с rel = 0 при ненулевом числе элементов");
                }
                let base = self.target(off, rel);
                let et = reg.get(inner);
                if et.alignment > 0 && base % et.alignment as u64 != 0 {
                    self.note("блок массива не выровнен");
                }
                self.array(inner, base, count, depth)
            }
            Kind::BlobString => {
                let h = self.bytes(off, 8)?;
                let rel = u32::from_le_bytes(h[..4].try_into().expect("длина 4"));
                let len = u32::from_le_bytes(h[4..].try_into().expect("длина 4")) as u64;
                if len == 0 {
                    if rel != 0 {
                        self.note("пустая строка с ненулевым смещением");
                    }
                    return Ok(Value::str(""));
                }
                let base = self.target(off, rel);
                let b = self.bytes(base, len)?;
                match std::str::from_utf8(b) {
                    Ok(s) => Ok(Value::str(s)),
                    Err(_) => {
                        self.note("строка не UTF-8");
                        Ok(Value::str(&String::from_utf8_lossy(b)))
                    }
                }
            }
            Kind::BlobOptional => {
                let rel = self.u32_at(off)?;
                if rel == 0 {
                    return Ok(Value::Null);
                }
                let inner = reg.resolve(t.inner.ok_or_else(|| ReflectError::Parse(format!("{}: нет типа значения", t.qualified_name)))?);
                let base = self.target(off, rel);
                let it = reg.get(inner);
                if it.alignment > 0 && base % it.alignment as u64 != 0 {
                    self.note("значение необязательного поля не выровнено");
                }
                self.read(inner, base, depth + 1)
            }
            Kind::BlobVariant => {
                let h = self.bytes(off, 12)?;
                let hash = u32::from_le_bytes(h[..4].try_into().expect("длина 4"));
                let rel = u32::from_le_bytes(h[4..8].try_into().expect("длина 4"));
                let size = u32::from_le_bytes(h[8..].try_into().expect("длина 4"));
                let base_ty = reg.get(t.inner.ok_or_else(|| ReflectError::Parse(format!("{}: нет базового типа", t.qualified_name)))?);
                let mut obj = Value::object();
                if hash == 0 {
                    if rel != 0 || size != 0 {
                        self.note("пустой вариант с ненулевыми rel или size");
                    }
                    if !reg.flat_fields(reg.resolve(t.inner.expect("проверено выше"))).is_empty() {
                        self.note("пустой вариант, у базового типа которого есть поля");
                    }
                    obj.push("$type", Value::str(&base_ty.qualified_name));
                    obj.push("$value", Value::object());
                    return Ok(obj);
                }
                let vid = reg.by_hash(hash).ok_or(ReflectError::UnknownType(hash))?;
                let vt = reg.get(vid);
                if !t.variant_types.contains(&vid) {
                    self.note("тип варианта вне таблицы вариантов");
                }
                if size != vt.size {
                    self.note("размер в варианте не равен размеру типа");
                }
                let base = self.target(off + 4, rel);
                if vt.alignment > 0 && base % vt.alignment as u64 != 0 {
                    self.note("значение варианта не выровнено");
                }
                let vres = reg.resolve(vid);
                if reg.get(vres).kind != Kind::Struct {
                    return perr(format!("тип варианта {} не структура", vt.qualified_name));
                }
                let value = self.read(vres, base, depth + 1)?;
                obj.push("$type", Value::str(&vt.qualified_name));
                obj.push("$value", value);
                Ok(obj)
            }
            Kind::ObjectReference | Kind::Guid => {
                let b = self.bytes(off, 16)?;
                if b.iter().all(|&x| x == 0) {
                    Ok(Value::Null)
                } else {
                    Ok(Value::str(&guid_text(b)))
                }
            }
            Kind::DsArray | Kind::DsString | Kind::DsOptional | Kind::DsVariant => {
                perr(format!("{}: виды DS_* в ресурсах не встречаются", t.qualified_name))
            }
        }
    }

    /// Простое число одного из видов.
    fn number(&mut self, kind: Kind, off: u64) -> Result<Value> {
        Ok(match kind {
            Kind::UInt8 => Value::UInt(self.bytes(off, 1)?[0] as u64),
            Kind::SInt8 => Value::Int(self.bytes(off, 1)?[0] as i8 as i64),
            Kind::UInt16 => Value::UInt(u16::from_le_bytes(self.bytes(off, 2)?.try_into().expect("2")) as u64),
            Kind::SInt16 => Value::Int(i16::from_le_bytes(self.bytes(off, 2)?.try_into().expect("2")) as i64),
            Kind::UInt32 => Value::UInt(u32::from_le_bytes(self.bytes(off, 4)?.try_into().expect("4")) as u64),
            Kind::SInt32 => Value::Int(i32::from_le_bytes(self.bytes(off, 4)?.try_into().expect("4")) as i64),
            Kind::UInt64 => Value::UInt(u64::from_le_bytes(self.bytes(off, 8)?.try_into().expect("8"))),
            Kind::SInt64 => Value::Int(i64::from_le_bytes(self.bytes(off, 8)?.try_into().expect("8"))),
            Kind::Float32 => {
                let x = f32::from_le_bytes(self.bytes(off, 4)?.try_into().expect("4"));
                if !x.is_finite() {
                    self.note("NaN или бесконечность");
                }
                Value::F32(x)
            }
            _ => unreachable!("не простое число"),
        })
    }

    /// `count` элементов типа `inner` подряд с адреса `base`.
    fn array(&mut self, inner: TypeId, base: u64, count: u64, depth: usize) -> Result<Value> {
        let reg = self.reg;
        let et = reg.get(inner);
        let esz = et.size as u64;
        let total = count.checked_mul(esz);
        if total.and_then(|n| base.checked_add(n)).map_or(true, |e| e > self.buf.len() as u64) {
            return perr(format!(
                "массив из {count} элементов {} с адреса {base} выходит за блоб длиной {}",
                et.qualified_name,
                self.buf.len()
            ));
        }
        let total = total.expect("проверено выше");
        if et.kind.is_primitive() && et.kind != Kind::Bool {
            let b = self.bytes(base, total)?;
            macro_rules! decode {
                ($t:ty, $n:expr, $var:ident) => {
                    PrimArray::$var(b.chunks_exact($n).map(|c| <$t>::from_le_bytes(c.try_into().expect("шаг"))).collect())
                };
            }
            let p = match et.kind {
                Kind::UInt8 => PrimArray::U8(b.to_vec()),
                Kind::SInt8 => PrimArray::I8(b.iter().map(|&x| x as i8).collect()),
                Kind::UInt16 => decode!(u16, 2, U16),
                Kind::SInt16 => decode!(i16, 2, I16),
                Kind::UInt32 => decode!(u32, 4, U32),
                Kind::SInt32 => decode!(i32, 4, I32),
                Kind::UInt64 => decode!(u64, 8, U64),
                Kind::SInt64 => decode!(i64, 8, I64),
                Kind::Float32 => decode!(f32, 4, F32),
                _ => unreachable!("простые числа без BOOL"),
            };
            if let PrimArray::F32(v) = &p {
                if v.iter().any(|x| !x.is_finite()) {
                    self.note("NaN или бесконечность");
                }
            }
            return Ok(Value::Prims(p));
        }
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count {
            out.push(self.read(inner, base + i * esz, depth + 1)?);
        }
        Ok(Value::Array(out))
    }
}
