//! Чтение полей из разобранного ресурса (`ens_reflect::Value`).

use std::borrow::Cow;

use ens_kfc::ContentKey;
use ens_reflect::Value;

use crate::error::{AssetError, Result};

pub(crate) fn get<'a>(v: &'a Value, key: &str) -> Result<&'a Value> {
    v.get(key).ok_or_else(|| AssetError::Shape(format!("нет поля «{key}»")))
}

pub(crate) fn uint(v: &Value, key: &str) -> Result<u64> {
    get(v, key)?.as_u64().ok_or_else(|| AssetError::Shape(format!("поле «{key}» не целое число без знака")))
}

pub(crate) fn uint32(v: &Value, key: &str) -> Result<u32> {
    u32::try_from(uint(v, key)?).map_err(|_| AssetError::Shape(format!("поле «{key}» не помещается в 32 бита")))
}

/// Строка или имя значения перечисления. Пустая строка игры может прийти как `null`.
pub(crate) fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    match get(v, key)? {
        Value::Str(s) => Ok(s),
        Value::Null => Ok(""),
        _ => Err(AssetError::Shape(format!("поле «{key}» не строка и не имя из перечисления"))),
    }
}

pub(crate) fn boolean(v: &Value, key: &str) -> Result<bool> {
    match get(v, key)? {
        Value::Bool(b) => Ok(*b),
        _ => Err(AssetError::Shape(format!("поле «{key}» не логическое"))),
    }
}

pub(crate) fn items<'a>(v: &'a Value, key: &str) -> Result<Vec<Cow<'a, Value>>> {
    let a = get(v, key)?;
    let n = a.array_len().ok_or_else(|| AssetError::Shape(format!("поле «{key}» не массив")))?;
    Ok((0..n).map(|i| a.array_item(i).expect("индекс в пределах массива")).collect())
}

/// Ключ записи содержимого из `keen::ResourceContentReference` (нужно только поле `hash`).
pub fn content_key(reference: &Value) -> Result<ContentKey> {
    let h = get(reference, "hash")?;
    Ok(ContentKey { size: uint32(h, "size")?, hash: [uint32(h, "hash0")?, uint32(h, "hash1")?, uint32(h, "hash2")?] })
}
