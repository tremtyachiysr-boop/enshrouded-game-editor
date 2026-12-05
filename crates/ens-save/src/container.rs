//! Контейнер SV2C: заголовок 48 байт, блоки подряд, заполнение, таблица блоков, имена.

use crate::error::{container, Result};
use crate::wire::{get_u32, put_u32};

pub(crate) const HEADER_LEN: usize = 48;
const MAGIC: &[u8; 4] = b"SV2C";
const FORMAT: u16 = 2;
const ENTRY_LEN: usize = 20;
const ALIGN: usize = 16;
/// Смещение таблицы хранится относительно этого места заголовка.
const TABLE_BASE: usize = 40;

/// Поля заголовка, которые модель вправе менять: счётчик сохранений и время.
pub(crate) const HEADER_FREE: std::ops::Range<usize> = 28..36;
/// Поля заголовка, вычисляемые при сборке: размер файла, смещение таблицы, число блоков.
const HEADER_COMPUTED: [std::ops::Range<usize>; 2] = [8..12, 40..48];

pub(crate) struct Layout<'a> {
    pub header: &'a [u8],
    /// Имя и блок целиком (с заголовком блока).
    pub blocks: Vec<(String, &'a [u8])>,
    /// Байты между последним блоком и таблицей.
    pub padding: &'a [u8],
}

/// Младшие 32 бита XXH3-64 от блока целиком.
pub(crate) fn block_hash(raw: &[u8]) -> u32 {
    xxhash_rust::xxh3::xxh3_64(raw) as u32
}

pub(crate) fn read(data: &[u8]) -> Result<Layout<'_>> {
    if data.len() < HEADER_LEN || &data[..4] != MAGIC {
        return container("нет сигнатуры SV2C");
    }
    let format = u16::from_le_bytes([data[4], data[5]]);
    let header_len = u16::from_le_bytes([data[6], data[7]]);
    if format != FORMAT || usize::from(header_len) != HEADER_LEN {
        return container(format!(
            "неизвестная версия формата {format} или размер заголовка {header_len}"
        ));
    }
    if get_u32(data, 8) as usize != data.len() {
        return container(format!(
            "размер в заголовке {} не равен размеру файла {}",
            get_u32(data, 8),
            data.len()
        ));
    }
    let table = (get_u32(data, 40) as usize).saturating_add(TABLE_BASE);
    let count = get_u32(data, 44) as usize;
    let names_at = count
        .checked_mul(ENTRY_LEN)
        .and_then(|n| n.checked_add(table))
        .filter(|&end| table >= HEADER_LEN && end <= data.len());
    let Some(names_at) = names_at else {
        return container("таблица блоков выходит за пределы файла");
    };

    let mut blocks = Vec::with_capacity(count);
    let mut next_block = HEADER_LEN;
    let mut next_name = names_at;
    for i in 0..count {
        let entry = table + ENTRY_LEN * i;
        let name_at = entry.wrapping_add(get_u32(data, entry) as usize);
        let name_len = get_u32(data, entry + 4) as usize;
        let offset = get_u32(data, entry + 8) as usize;
        let size = get_u32(data, entry + 12) as usize;
        let hash = get_u32(data, entry + 16);
        if name_at != next_name || name_len > data.len() - name_at {
            return container(format!("запись {i} таблицы: имя лежит не по порядку"));
        }
        let name = &data[name_at..name_at + name_len];
        if name.is_empty() || !name.iter().all(|b| b.is_ascii_graphic()) {
            return container(format!("запись {i} таблицы: имя блока не ASCII"));
        }
        next_name = name_at + name_len;
        if offset != next_block || size > table - offset {
            return container(format!("запись {i} таблицы: блоки лежат не подряд"));
        }
        let raw = &data[offset..offset + size];
        if block_hash(raw) != hash {
            return container(format!(
                "запись {i} таблицы: контрольная сумма блока не сходится"
            ));
        }
        next_block = offset + size;
        blocks.push((String::from_utf8_lossy(name).into_owned(), raw));
    }
    if next_name != data.len() {
        return container("после имён блоков остались лишние байты");
    }
    Ok(Layout {
        header: &data[..HEADER_LEN],
        blocks,
        padding: &data[next_block..table],
    })
}

/// Совпадают ли заголовки во всём, кроме вычисляемых и свободных полей.
pub(crate) fn same_fixed_header(a: &[u8], b: &[u8]) -> bool {
    a.len() == HEADER_LEN
        && b.len() == HEADER_LEN
        && (0..HEADER_LEN)
            .filter(|i| !HEADER_FREE.contains(i) && !HEADER_COMPUTED.iter().any(|r| r.contains(i)))
            .all(|i| a[i] == b[i])
}

/// Собрать файл. `padding = None` — нули до границы 16 байт.
pub(crate) fn write(
    header: &[u8],
    blocks: &[(&str, &[u8])],
    padding: Option<&[u8]>,
) -> Result<Vec<u8>> {
    let narrow = |n: usize| u32::try_from(n).or_else(|_| container("файл больше 4 ГиБ"));
    let body: usize = blocks.iter().map(|(_, raw)| raw.len()).sum();
    let mut out = Vec::with_capacity(HEADER_LEN + body + ALIGN + blocks.len() * 48);
    out.extend_from_slice(header);

    let mut rows = Vec::with_capacity(blocks.len());
    for (_, raw) in blocks {
        rows.push((narrow(out.len())?, narrow(raw.len())?, block_hash(raw)));
        out.extend_from_slice(raw);
    }
    match padding {
        Some(p) => out.extend_from_slice(p),
        None => out.resize(out.len().next_multiple_of(ALIGN), 0),
    }

    let table = out.len();
    let mut names_len = 0usize;
    for (i, ((name, _), (offset, size, hash))) in blocks.iter().zip(&rows).enumerate() {
        put_u32(
            &mut out,
            narrow(ENTRY_LEN * (blocks.len() - i) + names_len)?,
        );
        put_u32(&mut out, narrow(name.len())?);
        put_u32(&mut out, *offset);
        put_u32(&mut out, *size);
        put_u32(&mut out, *hash);
        names_len += name.len();
    }
    for (name, _) in blocks {
        out.extend_from_slice(name.as_bytes());
    }

    let total = narrow(out.len())?;
    out[8..12].copy_from_slice(&total.to_le_bytes());
    out[40..44].copy_from_slice(&narrow(table - TABLE_BASE)?.to_le_bytes());
    out[44..48].copy_from_slice(&narrow(blocks.len())?.to_le_bytes());
    Ok(out)
}
