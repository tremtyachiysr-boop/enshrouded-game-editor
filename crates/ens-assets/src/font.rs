//! Шрифты: файлы `.otf`/`.ttf` лежат в содержимом целиком (`форматы/шрифты.md`).

use ens_kfc::ContentKey;
use ens_reflect::Value;

use crate::error::{AssetError, Result};
use crate::value::{content_key, get, items};

/// Ключи содержимого шрифтов из `keen::UiFontResource`, в порядке массива `fonts`.
pub fn font_keys(resource: &Value) -> Result<Vec<ContentKey>> {
    items(resource, "fonts")?.iter().map(|f| content_key(get(f, "fontFileData")?)).collect()
}

/// Расширение файла по подписи: `OTTO` → `otf`, `00 01 00 00` → `ttf`. Иное — ошибка.
pub fn font_extension(file: &[u8]) -> Result<&'static str> {
    match file.get(..4) {
        Some(b"OTTO") => Ok("otf"),
        Some([0, 1, 0, 0]) => Ok("ttf"),
        Some(sig) => Err(AssetError::Font(format!(
            "неизвестная подпись файла {:02x} {:02x} {:02x} {:02x}",
            sig[0], sig[1], sig[2], sig[3]
        ))),
        None => Err(AssetError::Font("файл короче 4 байт".into())),
    }
}

fn outside() -> AssetError {
    AssetError::Font("таблица name выходит за конец файла".into())
}

fn be16(bytes: &[u8], at: usize) -> Result<usize> {
    bytes.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize).ok_or_else(outside)
}

fn be32(bytes: &[u8], at: usize) -> Result<usize> {
    bytes.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize).ok_or_else(outside)
}

/// PostScript-имя шрифта: таблица `name`, запись 6 для платформы 3 и языка 0x409 (UTF-16 BE).
/// По этому имени шрифт выбирают надёжнее, чем по номеру или размеру.
pub fn postscript_name(file: &[u8]) -> Result<String> {
    font_extension(file)?;
    let tables = be16(file, 4)?;
    let mut name_table = None;
    for i in 0..tables {
        let rec = 12 + i * 16;
        if file.get(rec..rec + 4) == Some(b"name") {
            name_table = Some((be32(file, rec + 8)?, be32(file, rec + 12)?));
        }
    }
    let (start, len) = name_table.ok_or_else(|| AssetError::Font("в файле нет таблицы name".into()))?;
    let table = start.checked_add(len).and_then(|end| file.get(start..end)).ok_or_else(outside)?;
    let count = be16(table, 2)?;
    let strings = be16(table, 4)?;
    for i in 0..count {
        let rec = 6 + i * 12;
        let (platform, language, id) = (be16(table, rec)?, be16(table, rec + 4)?, be16(table, rec + 6)?);
        if (platform, language, id) != (3, 0x409, 6) {
            continue;
        }
        let from = strings + be16(table, rec + 10)?;
        let raw = table.get(from..from + be16(table, rec + 8)?).ok_or_else(outside)?;
        let units: Vec<u16> = raw.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect();
        return String::from_utf16(&units).map_err(|_| AssetError::Font("PostScript-имя — не UTF-16".into()));
    }
    Err(AssetError::Font("в таблице name нет PostScript-имени (платформа 3, язык 0x409, запись 6)".into()))
}
