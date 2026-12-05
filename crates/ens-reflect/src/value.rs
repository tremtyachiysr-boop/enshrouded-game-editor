//! Дерево значений: результат разбора ресурса и разобранный JSON эталона.

use crate::model::Name;

/// Массив простых чисел одним куском (миллионы элементов не раскладываются по `Value`).
#[derive(Clone, Debug, PartialEq)]
pub enum PrimArray {
    U8(Vec<u8>),
    I8(Vec<i8>),
    U16(Vec<u16>),
    I16(Vec<i16>),
    U32(Vec<u32>),
    I32(Vec<i32>),
    U64(Vec<u64>),
    I64(Vec<i64>),
    F32(Vec<f32>),
}

impl PrimArray {
    pub fn len(&self) -> usize {
        match self {
            PrimArray::U8(v) => v.len(),
            PrimArray::I8(v) => v.len(),
            PrimArray::U16(v) => v.len(),
            PrimArray::I16(v) => v.len(),
            PrimArray::U32(v) => v.len(),
            PrimArray::I32(v) => v.len(),
            PrimArray::U64(v) => v.len(),
            PrimArray::I64(v) => v.len(),
            PrimArray::F32(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Элемент `i` как обычное значение.
    pub fn get(&self, i: usize) -> Value {
        match self {
            PrimArray::U8(v) => Value::UInt(v[i] as u64),
            PrimArray::I8(v) => Value::Int(v[i] as i64),
            PrimArray::U16(v) => Value::UInt(v[i] as u64),
            PrimArray::I16(v) => Value::Int(v[i] as i64),
            PrimArray::U32(v) => Value::UInt(v[i] as u64),
            PrimArray::I32(v) => Value::Int(v[i] as i64),
            PrimArray::U64(v) => Value::UInt(v[i]),
            PrimArray::I64(v) => Value::Int(v[i]),
            PrimArray::F32(v) => Value::F32(v[i]),
        }
    }
}

/// Значение в виде JSON. Целые хранятся точно (до 64 бит), дробные — как `f32` (по типу поля)
/// или `f64` (разобранный JSON).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    F32(f32),
    Float(f64),
    Str(Name),
    Array(Vec<Value>),
    Prims(PrimArray),
    /// Ключи в порядке полей; порядок значим для вывода.
    Object(Vec<(Name, Value)>),
}

impl Value {
    pub fn str(s: &str) -> Value {
        Value::Str(Name::from(s))
    }

    pub fn object() -> Value {
        Value::Object(Vec::new())
    }

    /// Добавляет ключ в конец объекта (для не-объекта ничего не делает).
    pub fn push(&mut self, key: &str, v: Value) {
        if let Value::Object(o) = self {
            o.push((Name::from(key), v));
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(o) => o.iter().find(|(k, _)| &**k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Value::UInt(n) => Some(*n),
            Value::Int(n) => u64::try_from(*n).ok(),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            Value::UInt(n) => i64::try_from(*n).ok(),
            _ => None,
        }
    }

    /// Число элементов массива любого вида.
    pub fn array_len(&self) -> Option<usize> {
        match self {
            Value::Array(a) => Some(a.len()),
            Value::Prims(p) => Some(p.len()),
            _ => None,
        }
    }

    /// Элемент массива любого вида (простые числа создаются на лету).
    pub fn array_item(&self, i: usize) -> Option<std::borrow::Cow<'_, Value>> {
        match self {
            Value::Array(a) => a.get(i).map(std::borrow::Cow::Borrowed),
            Value::Prims(p) if i < p.len() => Some(std::borrow::Cow::Owned(p.get(i))),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&[(Name, Value)]> {
        match self {
            Value::Object(o) => Some(o),
            _ => None,
        }
    }
}
