//! Локализация: блоки языков и сборка `<Язык>.json` (`форматы/локализация.md`).

use ens_kfc::ContentKey;
use ens_reflect::Value;

use crate::error::{AssetError, Result};
use crate::value::{content_key, get, items, text};

/// Строка локализации. `arguments` — пары `(id, тип)`, где тип — `keen::LocaArgumentType`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LocaTag {
    pub id: u32,
    pub text: String,
    pub arguments: Vec<(u32, u32)>,
    pub generic_arguments: u32,
}

/// Языки из `keen::LocaTagCollectionResource`: имя (`keen::LanguageId`) и ключ блока, в порядке игры.
pub fn languages(collection: &Value) -> Result<Vec<(String, ContentKey)>> {
    items(collection, "languages")?
        .iter()
        .map(|l| Ok((text(l, "language")?.to_string(), content_key(get(l, "data")?)?)))
        .collect()
}

/// Ключ блока рабочих текстов разработчика (`keenglishData`).
pub fn keenglish(collection: &Value) -> Result<ContentKey> {
    content_key(get(collection, "keenglishData")?)
}

fn bad<T>(what: impl Into<String>) -> Result<T> {
    Err(AssetError::Loca(what.into()))
}

/// Блок с маской прочитанных байт.
struct Block<'a> {
    bytes: &'a [u8],
    seen: Vec<bool>,
}

impl<'a> Block<'a> {
    /// Отмечает и отдаёт `len` байт с адреса `at`; выход за блок и повторное чтение — ошибка.
    fn take(&mut self, at: u64, len: u64, what: &str) -> Result<&'a [u8]> {
        let end = at.checked_add(len).filter(|&e| e <= self.bytes.len() as u64);
        let Some(end) = end else {
            return bad(format!("{what}: {len} байт с адреса {at} выходят за блок в {} байт", self.bytes.len()));
        };
        let range = at as usize..end as usize;
        if self.seen[range.clone()].iter().any(|&s| s) {
            return bad(format!("{what}: байты с адреса {at} прочитаны дважды"));
        }
        self.seen[range.clone()].fill(true);
        Ok(&self.bytes[range])
    }
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Разбирает блок языка (`keen::LocaTagCollectionResourceData`). Записи — в порядке блока.
/// Ошибка, если что-то лежит вне блока, текст не UTF-8, байты читаются дважды
/// или среди непрочитанных байт есть ненулевые.
pub fn parse_language(block: &[u8]) -> Result<Vec<LocaTag>> {
    const RECORD: u64 = 24;
    let mut b = Block { bytes: block, seen: vec![false; block.len()] };
    let head = b.take(0, 8, "заголовок")?;
    let (rel, count) = (le32(head, 0) as u64, le32(head, 4) as u64);
    let table = b.take(rel, count * RECORD, "таблица строк")?;
    let mut tags = Vec::with_capacity(count as usize);
    for (i, rec) in table.chunks_exact(RECORD as usize).enumerate() {
        let at = rel + i as u64 * RECORD;
        let id = le32(rec, 0);
        let raw = b.take(at + 4 + le32(rec, 4) as u64, le32(rec, 8) as u64, "текст")?;
        let Ok(string) = std::str::from_utf8(raw) else {
            return bad(format!("текст строки {id} — не UTF-8"));
        };
        let args = b.take(at + 12 + le32(rec, 12) as u64, le32(rec, 16) as u64 * 8, "аргументы")?;
        tags.push(LocaTag {
            id,
            text: string.to_string(),
            arguments: args.chunks_exact(8).map(|a| (le32(a, 0), le32(a, 4))).collect(),
            generic_arguments: le32(rec, 20),
        });
    }
    if let Some(at) = block.iter().zip(&b.seen).position(|(&byte, &seen)| !seen && byte != 0) {
        return bad(format!("непрочитанный ненулевой байт по адресу {at}"));
    }
    Ok(tags)
}

/// `<Язык>.json` как в эталоне: объект в одну строку, ключ — `id` десятичным числом, порядок —
/// по числу; при повторе `id` остаётся последняя запись; в конце перевод строки.
pub fn write_json(tags: &[LocaTag]) -> Vec<u8> {
    let mut order: Vec<&LocaTag> = tags.iter().collect();
    order.sort_by_key(|t| t.id); // устойчивая: равные id остаются в порядке блока
    let mut out = Vec::with_capacity(tags.iter().map(|t| t.text.len() + 16).sum::<usize>() + 3);
    out.push(b'{');
    let mut first = true;
    for (i, tag) in order.iter().enumerate() {
        if order.get(i + 1).is_some_and(|next| next.id == tag.id) {
            continue;
        }
        if !first {
            out.push(b',');
        }
        first = false;
        ens_reflect::push_string(&mut out, &tag.id.to_string());
        out.push(b':');
        ens_reflect::push_string(&mut out, &tag.text);
    }
    out.extend_from_slice(b"}\n");
    out
}

/// `id` строки по GUID тега локализации: FNV-1a 32 от 16 байт GUID в порядке ресурса.
pub fn loca_id(guid_bytes_le: &[u8; 16]) -> u32 {
    ens_kfc::fnv1a32(guid_bytes_le)
}
