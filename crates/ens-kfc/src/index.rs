//! Разбор `enshrouded.kfc`: заголовок и таблицы (п. 1 описания формата).

use std::collections::HashMap;
use std::path::Path;

use crate::{
    Archive, BuildInfo, ChunkInfo, ContentInfo, ContentKey, DatInfo, Guid, KfcError, ResourceInfo,
    ResourceKey, TableCheck,
};

const HEADER_LEN: usize = 144;
/// Предел распакованного размера одного чанка: защита от порченой таблицы.
const MAX_CHUNK_LEN: u64 = 1 << 30;
const MAX_PROBLEMS: usize = 20;

fn u32_at(d: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([d[off], d[off + 1], d[off + 2], d[off + 3]])
}

fn u64_at(d: &[u8], off: usize) -> u64 {
    u32_at(d, off) as u64 | (u32_at(d, off + 4) as u64) << 32
}

/// Таблица, на которую указывает поле заголовка.
struct Table<'a> {
    name: &'static str,
    start: u64,
    data: &'a [u8],
    rec: usize,
    count: usize,
}

impl<'a> Table<'a> {
    fn rows(&self) -> impl Iterator<Item = &'a [u8]> {
        self.data.chunks_exact(self.rec)
    }
}

/// Читает поле-указатель в позиции `pos`: `u32 rel, u32 count`; таблица лежит по `pos + rel`.
fn table<'a>(kfc: &'a [u8], pos: usize, rec: usize, name: &'static str) -> Result<Table<'a>, KfcError> {
    let rel = u32_at(kfc, pos) as u64;
    let count = u32_at(kfc, pos + 4) as u64;
    let start = pos as u64 + rel;
    if count == 0 {
        return Ok(Table { name, start, data: &[], rec, count: 0 });
    }
    let end = start + count * rec as u64;
    if end > kfc.len() as u64 {
        return Err(KfcError::Truncated { what: name });
    }
    Ok(Table { name, start, data: &kfc[start as usize..end as usize], rec, count: count as usize })
}

fn inconsistent(what: String) -> KfcError {
    KfcError::Inconsistent { what }
}

fn pairs(t: &Table<'_>) -> Vec<(u32, u32)> {
    t.rows().map(|r| (u32_at(r, 0), u32_at(r, 4))).collect()
}

fn parse_build(raw: String, warnings: &mut Vec<String>) -> BuildInfo {
    let mut it = raw.splitn(3, '|');
    let first = it.next().unwrap_or("");
    let branch = it.next().unwrap_or("").to_string();
    let timestamp = it.next().unwrap_or("").to_string();
    let game_build = first.parse().unwrap_or_else(|_| {
        warnings.push(format!("строка версии не начинается с номера сборки: «{raw}»"));
        0
    });
    BuildInfo { game_build, branch, timestamp, raw }
}

pub(crate) fn parse(game_dir: &Path, kfc: &[u8]) -> Result<Archive, KfcError> {
    if kfc.len() < 4 {
        return Err(if b"KFC4".starts_with(kfc) && !kfc.is_empty() {
            KfcError::Truncated { what: "заголовок индекса" }
        } else {
            KfcError::NotKfc4
        });
    }
    if &kfc[..4] != b"KFC4" {
        return Err(KfcError::NotKfc4);
    }
    if kfc.len() < HEADER_LEN {
        return Err(KfcError::Truncated { what: "заголовок индекса" });
    }
    let mut warnings = Vec::new();

    // Таблицы читаются в том порядке, в каком они лежат в файле игры.
    let t_version = table(kfc, 16, 1, "строка версии")?;
    let t_dats = table(kfc, 24, 16, "таблица файлов .dat")?;
    let t_summary = table(kfc, 48, 20, "сводная запись")?;
    let t_chunks = table(kfc, 136, 20, "таблица чанков")?;
    let t_order = table(kfc, 56, 4, "порядок типов")?;
    let t_cbuckets = table(kfc, 64, 8, "корзины содержимого")?;
    let t_ckeys = table(kfc, 72, 16, "ключи содержимого")?;
    let t_cvals = table(kfc, 80, 16, "значения содержимого")?;
    let t_rbuckets = table(kfc, 88, 8, "корзины ресурсов")?;
    let t_rkeys = table(kfc, 96, 32, "ключи ресурсов")?;
    let t_rvals = table(kfc, 104, 8, "значения ресурсов")?;
    let t_tbuckets = table(kfc, 112, 8, "корзины типов")?;
    let t_thashes = table(kfc, 120, 4, "хеши типов")?;
    let t_tinfos = table(kfc, 128, 12, "сведения о типах")?;

    let index_end = u32_at(kfc, 4) as u64;
    if index_end > kfc.len() as u64 {
        return Err(KfcError::Truncated { what: "конец данных индекса" });
    }

    if (u32_at(kfc, 8), u32_at(kfc, 12)) != (12, 0) {
        warnings.push(format!(
            "поле заголовка по смещению 8 изменилось: ({}, {}) вместо (12, 0)",
            u32_at(kfc, 8),
            u32_at(kfc, 12)
        ));
    }
    for pos in [32usize, 40] {
        let count = u32_at(kfc, pos + 4);
        if count != 0 {
            warnings.push(format!(
                "в поле заголовка {pos} появилась неизвестная таблица ({count} записей): формат расширен"
            ));
        }
    }

    // Размещение таблиц: не должны перекрываться; подряд и до u32@4 — иначе предупреждение.
    let mut layout: Vec<(u64, u64, &'static str)> = [
        &t_version, &t_dats, &t_summary, &t_chunks, &t_order, &t_cbuckets, &t_ckeys, &t_cvals,
        &t_rbuckets, &t_rkeys, &t_rvals, &t_tbuckets, &t_thashes, &t_tinfos,
    ]
    .iter()
    .filter(|t| t.count > 0)
    .map(|t| (t.start, t.start + t.data.len() as u64, t.name))
    .collect();
    layout.sort();
    for w in layout.windows(2) {
        let (a, b) = (w[0], w[1]);
        if b.0 < a.1 {
            return Err(inconsistent(format!(
                "таблицы «{}» и «{}» перекрываются: размер записи или число записей не те",
                a.2, b.2
            )));
        }
        if b.0 - a.1 >= 8 {
            warnings.push(format!(
                "между таблицами «{}» и «{}» промежуток {} байт: возможно, изменился размер записи",
                a.2,
                b.2,
                b.0 - a.1
            ));
        }
    }
    if let Some(last) = layout.last() {
        if last.1 != index_end {
            warnings.push(format!(
                "конец последней таблицы ({}) не равен концу данных индекса из заголовка ({index_end})",
                last.1
            ));
        }
    }

    let build = parse_build(String::from_utf8_lossy(t_version.data).into_owned(), &mut warnings);

    let dats: Vec<DatInfo> =
        t_dats.rows().map(|r| DatInfo { size: u64_at(r, 0), entries: u64_at(r, 8) }).collect();
    if dats.len() > u16::MAX as usize + 1 {
        return Err(inconsistent(format!("файлов .dat слишком много: {}", dats.len())));
    }

    // Сводная запись.
    if t_summary.count != 1 {
        return Err(inconsistent(format!("сводных записей {}, ожидалась одна", t_summary.count)));
    }
    let summary_id = u64_at(t_summary.data, 0);
    let summary_resources = u64_at(t_summary.data, 8);
    let summary_chunks = u32_at(t_summary.data, 16) as usize;

    // Чанки.
    let mut chunks = Vec::with_capacity(t_chunks.count);
    let mut stream_size = 0u64;
    let mut file_pos: Option<u64> = None;
    for (i, r) in t_chunks.rows().enumerate() {
        let c = ChunkInfo {
            file_offset: u32_at(r, 0) as u64,
            file_len: u32_at(r, 4) as u64,
            frame_len: u32_at(r, 8) as u64,
            stream_offset: u32_at(r, 12) as u64,
            stream_len: u32_at(r, 16) as u64,
        };
        if c.stream_offset != stream_size {
            return Err(inconsistent(format!(
                "чанк {i}: распакованные данные начинаются с {}, а предыдущий чанк кончился на {stream_size}",
                c.stream_offset
            )));
        }
        if c.frame_len > c.file_len {
            return Err(inconsistent(format!(
                "чанк {i}: длина кадра {} больше места в файле {}",
                c.frame_len, c.file_len
            )));
        }
        if c.stream_len > MAX_CHUNK_LEN {
            return Err(inconsistent(format!("чанк {i}: распакованный размер {} слишком велик", c.stream_len)));
        }
        if let Some(p) = file_pos {
            if p != c.file_offset && warnings.len() < MAX_PROBLEMS {
                warnings.push(format!("чанк {i}: кадры в .kfc_resources идут не подряд"));
            }
        }
        file_pos = Some(c.file_offset + c.file_len);
        stream_size += c.stream_len;
        chunks.push(c);
    }
    if summary_chunks != chunks.len() {
        return Err(inconsistent(format!(
            "число чанков в сводной записи ({summary_chunks}) не равно числу записей таблицы чанков ({})",
            chunks.len()
        )));
    }

    // Ресурсы.
    if t_rkeys.count != t_rvals.count {
        return Err(inconsistent(format!(
            "ключей ресурсов {}, значений {}",
            t_rkeys.count, t_rvals.count
        )));
    }
    if summary_resources != t_rkeys.count as u64 {
        return Err(inconsistent(format!(
            "число ресурсов в сводной записи ({summary_resources}) не равно числу ключей ({})",
            t_rkeys.count
        )));
    }
    let mut resources = Vec::with_capacity(t_rkeys.count);
    let mut resource_index = HashMap::with_capacity(t_rkeys.count);
    let mut odd_tail = 0usize;
    let mut unaligned = 0usize;
    for (i, (k, v)) in t_rkeys.rows().zip(t_rvals.rows()).enumerate() {
        let mut guid = [0u8; 16];
        guid.copy_from_slice(&k[..16]);
        let key = ResourceKey { guid: Guid(guid), type_hash: u32_at(k, 16), part: u32_at(k, 20) };
        if k[24..32] != [0u8; 8] {
            odd_tail += 1;
        }
        let table_size = u32_at(v, 4) as u64;
        let info = ResourceInfo { key, offset: u32_at(v, 0) as u64, size: table_size, table_size };
        if info.offset + info.size > stream_size {
            return Err(inconsistent(format!(
                "ресурс {key} выходит за конец распакованного потока ({} + {} > {stream_size})",
                info.offset, info.size
            )));
        }
        if info.offset % 16 != 0 {
            unaligned += 1;
        }
        if resource_index.insert(key, i as u32).is_some() {
            return Err(inconsistent(format!("ключ ресурса {key} встречается дважды")));
        }
        resources.push(info);
    }
    extend_oversized(&mut resources, stream_size);
    if odd_tail > 0 {
        warnings.push(format!("у {odd_tail} ключей ресурсов последние 8 байт не нулевые"));
    }
    if unaligned > 0 {
        warnings.push(format!("у {unaligned} ресурсов смещение не кратно 16"));
    }

    // Содержимое.
    if t_ckeys.count != t_cvals.count {
        return Err(inconsistent(format!(
            "ключей содержимого {}, значений {}",
            t_ckeys.count, t_cvals.count
        )));
    }
    let dat_entries: u64 = dats.iter().map(|d| d.entries).sum();
    if dat_entries != t_ckeys.count as u64 {
        return Err(inconsistent(format!(
            "сумма записей по файлам .dat ({dat_entries}) не равна числу ключей содержимого ({})",
            t_ckeys.count
        )));
    }
    let mut contents = Vec::with_capacity(t_ckeys.count);
    let mut content_index = HashMap::with_capacity(t_ckeys.count);
    let mut odd_values = 0usize;
    for (i, (k, v)) in t_ckeys.rows().zip(t_cvals.rows()).enumerate() {
        let key = ContentKey { size: u32_at(k, 0), hash: [u32_at(k, 4), u32_at(k, 8), u32_at(k, 12)] };
        // Значение: u64 = смещение | (номер .dat << 48), затем u64 = 0.
        let place = u64_at(v, 0);
        let container = (place >> 48) as u16;
        let offset = place & 0x0000_FFFF_FFFF_FFFF;
        if u64_at(v, 8) != 0 || (place >> 32) & 0xFFFF != 0 {
            odd_values += 1;
        }
        let Some(dat) = dats.get(container as usize) else {
            return Err(inconsistent(format!(
                "{key}: номер файла .dat {container} за пределами списка ({} файлов)",
                dats.len()
            )));
        };
        if offset + key.size as u64 > dat.size {
            return Err(inconsistent(format!(
                "{key}: запись выходит за конец enshrouded_{container:03}.dat ({offset} + {} > {})",
                key.size, dat.size
            )));
        }
        if content_index.insert(key, i as u32).is_some() {
            return Err(inconsistent(format!("ключ «{key}» встречается дважды")));
        }
        contents.push(ContentInfo { key, container, offset });
    }
    if odd_values > 0 {
        warnings.push(format!("у {odd_values} значений содержимого непустые поля, которые раньше были нулевыми"));
    }

    // Типы.
    if t_thashes.count != t_tinfos.count {
        return Err(inconsistent(format!(
            "хешей типов {}, записей сведений о типах {}",
            t_thashes.count, t_tinfos.count
        )));
    }
    if t_order.count != resources.len() {
        return Err(inconsistent(format!(
            "в таблице порядка типов {} записей, ресурсов {}",
            t_order.count,
            resources.len()
        )));
    }
    let type_hashes: Vec<u32> = t_thashes.rows().map(|r| u32_at(r, 0)).collect();
    let type_infos: Vec<(u32, u32, u32)> =
        t_tinfos.rows().map(|r| (u32_at(r, 0), u32_at(r, 4), u32_at(r, 8))).collect();
    let type_order: Vec<u32> = t_order.rows().map(|r| u32_at(r, 0)).collect();

    Ok(Archive {
        game_dir: game_dir.to_path_buf(),
        build,
        summary_id,
        dats,
        chunks,
        stream_size,
        resources,
        contents,
        resource_index,
        content_index,
        type_hashes,
        type_infos,
        type_order,
        content_buckets: pairs(&t_cbuckets),
        resource_buckets: pairs(&t_rbuckets),
        type_buckets: pairs(&t_tbuckets),
        warnings,
    })
}

/// Шаг, на который размер в таблице может быть меньше настоящего: 2^25.
const SIZE_WRAP: u64 = 1 << 25;

/// Настоящая длина ресурса по правилу из `ресурс.md`, п. 9: поле размера в таблице хранит
/// длину по модулю 2^25. `next` — начало следующего по смещению ресурса (или конец потока).
/// Если между концом по таблице и `next` остаётся 16 байт и больше (обычное выравнивание —
/// меньше 16), длина растёт на наибольшее число раз по 2^25, при котором ресурс не заходит
/// за `next`.
pub(crate) fn full_size(offset: u64, table_size: u64, next: u64) -> u64 {
    let gap = next.saturating_sub(offset + table_size);
    if gap < 16 {
        return table_size;
    }
    table_size + (gap / SIZE_WRAP) * SIZE_WRAP
}

/// Применяет `full_size` ко всем ресурсам. Отличие от таблицы видно по `table_size != size`.
fn extend_oversized(resources: &mut [ResourceInfo], stream_size: u64) {
    let mut order: Vec<usize> = (0..resources.len()).collect();
    order.sort_by_key(|&i| resources[i].offset);
    for (n, &i) in order.iter().enumerate() {
        let next = order.get(n + 1).map_or(stream_size, |&j| resources[j].offset);
        let r = &mut resources[i];
        let full = full_size(r.offset, r.table_size, next);
        r.size = full;
    }
}

#[cfg(test)]
mod tests {
    use super::full_size;

    #[test]
    fn size_rule() {
        // Обычное выравнивание до 16 и конец потока — без изменений.
        assert_eq!(full_size(0, 10, 16), 10);
        assert_eq!(full_size(0, 16, 16), 16);
        assert_eq!(full_size(0, 10, 10), 10);
        assert_eq!(full_size(0, 10, 25), 10);
        // Промежуток от 16 байт, но меньше 2^25 — без изменений.
        assert_eq!(full_size(0, 10, 26), 10);
        assert_eq!(full_size(0, 10, (1 << 25) + 5), 10);
        // Настоящий случай: 11 105 420 в таблице, 44 659 852 на деле, следом 4 байта выравнивания.
        assert_eq!(full_size(100, 11_105_420, 100 + 44_659_852 + 4), 44_659_852);
        // Два шага.
        assert_eq!(full_size(0, 7, 7 + 2 * (1 << 25) + 3), 7 + 2 * (1 << 25));
        // Следующий ресурс раньше конца по таблице — не падаем.
        assert_eq!(full_size(0, 10, 4), 10);
    }
}

fn note(problems: &mut Vec<String>, text: impl FnOnce() -> String) {
    if problems.len() < MAX_PROBLEMS {
        problems.push(text());
    }
}

/// Корзины идут подряд с нуля и покрывают ровно `keys` записей.
fn buckets_cover(buckets: &[(u32, u32)], keys: usize, name: &str, problems: &mut Vec<String>) -> bool {
    let mut next = 0u64;
    for (i, &(start, count)) in buckets.iter().enumerate() {
        if start as u64 != next {
            note(problems, || format!("{name}: корзина {i} начинается с {start}, ожидалось {next}"));
            return false;
        }
        next += count as u64;
    }
    if next != keys as u64 {
        note(problems, || format!("{name}: корзины покрывают {next} записей из {keys}"));
        return false;
    }
    true
}

/// Сколько из `hashes` лежит в корзине `hash & (число корзин − 1)`.
fn count_in_bucket(
    buckets: &[(u32, u32)],
    hashes: impl Iterator<Item = u32>,
    name: &str,
    problems: &mut Vec<String>,
) -> usize {
    if !buckets.len().is_power_of_two() {
        note(problems, || format!("{name}: число корзин {} не степень двойки, правило корзины неизвестно", buckets.len()));
        return 0;
    }
    let mask = buckets.len() as u32 - 1;
    let mut ok = 0;
    for (i, h) in hashes.enumerate() {
        let (start, count) = buckets[(h & mask) as usize];
        let i = i as u64;
        if i >= start as u64 && i < start as u64 + count as u64 {
            ok += 1;
        } else {
            note(problems, || format!("{name}: запись {i} (хеш {h:08x}) лежит вне своей корзины"));
        }
    }
    ok
}

pub(crate) fn check_tables(a: &Archive) -> TableCheck {
    let mut problems = Vec::new();
    let content_buckets_cover =
        buckets_cover(&a.content_buckets, a.contents.len(), "содержимое", &mut problems);
    let content_in_bucket = count_in_bucket(
        &a.content_buckets,
        a.contents.iter().map(|c| c.key.hash[0]),
        "содержимое",
        &mut problems,
    );
    let resource_buckets_cover =
        buckets_cover(&a.resource_buckets, a.resources.len(), "ресурсы", &mut problems);
    let type_buckets_cover = buckets_cover(&a.type_buckets, a.type_hashes.len(), "типы", &mut problems);
    let type_in_bucket =
        count_in_bucket(&a.type_buckets, a.type_hashes.iter().copied(), "типы", &mut problems);

    let n = a.resources.len();
    let mut seen = vec![false; n];
    let mut order_is_permutation = a.type_order.len() == n;
    for &i in &a.type_order {
        match seen.get_mut(i as usize) {
            Some(s) if !*s => *s = true,
            _ => {
                order_is_permutation = false;
                break;
            }
        }
    }
    if !order_is_permutation {
        note(&mut problems, || "таблица порядка типов не является перестановкой индексов ресурсов".into());
    }

    let mut per_type: HashMap<u32, u32> = HashMap::new();
    for r in &a.resources {
        *per_type.entry(r.key.type_hash).or_default() += 1;
    }
    let mut type_ranges_ok = 0;
    for (&hash, &(_, start, count)) in a.type_hashes.iter().zip(&a.type_infos) {
        let range = (start as usize).checked_add(count as usize).and_then(|end| a.type_order.get(start as usize..end));
        let ok = match range {
            Some(r) => {
                per_type.get(&hash).copied().unwrap_or(0) == count
                    && r.iter().all(|&i| a.resources.get(i as usize).is_some_and(|x| x.key.type_hash == hash))
            }
            None => false,
        };
        if ok {
            type_ranges_ok += 1;
        } else {
            note(&mut problems, || format!("тип {hash:08x}: диапазон в таблице порядка не совпадает с ресурсами типа"));
        }
    }

    TableCheck {
        content_total: a.contents.len(),
        content_in_bucket,
        content_buckets_cover,
        resource_buckets_cover,
        type_total: a.type_hashes.len(),
        type_in_bucket,
        type_buckets_cover,
        order_is_permutation,
        type_ranges_ok,
        problems,
    }
}
