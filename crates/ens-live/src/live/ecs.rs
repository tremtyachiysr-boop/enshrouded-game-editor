// Чистая логика ECS поверх MemRead: скан миров по самоссылкам, хеш-таблицы движка, синглтоны,
// запись сущности, адрес компонента. Раскладки выведены из кода нашего exe
// и сверяются тестом по файлу exe (profile.rs, раздел derive).
// Все чтения ограничены: ёмкости, счётчики, число проб и индексы проверяются до чтения,
// мусор в памяти даёт ошибку, а не панику или бесконечный цикл.
use super::mem::{MemError, MemRead, Region};
use super::profile::EcsLayout;

/// Наибольшая ёмкость хеш-таблицы, которой верим (у карты сущностей реально сотни тысяч не бывает).
pub const MAX_HASH_CAPACITY: u64 = 1 << 22;
/// Наибольшее число проб при линейном поиске. Таблица без свободных ячеек или зацикленная — ошибка.
pub const MAX_PROBES: u64 = 4096;
/// Наибольшее число синглтонов в массиве мира.
pub const MAX_SINGLETONS: u64 = 4096;
/// Наибольший индекс сущности в чанке.
pub const MAX_CHUNK_INDEX: u32 = 1 << 16;
/// Наибольшее число миров, которое вернёт скан (ожидается 1–3).
pub const MAX_WORLDS: usize = 8;
/// Кусок чтения при скане по умолчанию.
pub const SCAN_CHUNK: usize = 2 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EcsError {
    Mem(MemError),
    /// Указатель не похож на адрес пользовательской памяти.
    BadPointer(u64),
    /// Заголовок хеш-таблицы не правдоподобен (ёмкость, счётчик, указатели).
    BadTable,
    /// Перебор проб без свободной ячейки (полная или испорченная таблица).
    ProbeLimit,
    /// Самоссылки мира не сходятся (мир пропал или это не мир).
    BadWorld,
    NotFound,
    /// Найдено больше одного, а ожидался один.
    Ambiguous,
    /// Индекс типа вне раскладки архетипа.
    BadTypeIndex(u16),
    /// Шаг компонента меньше его размера (или ноль).
    BadStride(u16),
    BadChunkIndex(u32),
    /// Переполнение при вычислении адреса.
    Overflow,
    /// Серверного мира нет (присоединились к чужому миру).
    NoServerWorld,
    /// Данные двух миров не сходятся (не одна сессия).
    Mismatch,
    /// Данные изменились между чтениями.
    Torn,
    /// Скан нашёл больше MAX_WORLDS миров — не доверяем ни одному.
    TooManyWorlds,
}

impl From<MemError> for EcsError {
    fn from(e: MemError) -> Self {
        EcsError::Mem(e)
    }
}

pub type Result<T> = std::result::Result<T, EcsError>;

/// FNV-1a-32 — им движок хеширует имена типов и синглтонов.
pub fn fnv1a32(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811C_9DC5u32, |h, &b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

/// Перемешивание id сущности перед поиском в карте сущностей (как в коде игры, +9B4DC0).
pub fn mix_entity_id(id: u32, c: u32) -> u32 {
    let mut x = ((id >> 16) ^ id).wrapping_mul(c);
    x = ((x >> 16) ^ x).wrapping_mul(c);
    (x >> 16) ^ x
}

/// Похоже ли значение на адрес пользовательской памяти x64 Windows.
pub fn plausible_ptr(p: u64) -> bool {
    (0x10000..0x7FFF_FFFF_0000).contains(&p)
}

fn add(a: u64, b: u64) -> Result<u64> {
    a.checked_add(b).ok_or(EcsError::Overflow)
}

fn ptr(p: u64) -> Result<u64> {
    if plausible_ptr(p) {
        Ok(p)
    } else {
        Err(EcsError::BadPointer(p))
    }
}

/// Заголовок хеш-таблицы движка: битовая карта занятости, ёмкость (степень двойки),
/// ключи `u32`, значения, число элементов. Поиск — `i = hash & (cap−1)`, линейные пробы
/// с переходом через конец, остановка на свободной ячейке.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HashTable {
    pub occupancy: u64,
    pub capacity: u64,
    pub keys: u64,
    pub values: u64,
    pub count: u32,
}

impl HashTable {
    /// Заголовок читается по полям (не одним куском): в фикстуру попадают только сами поля.
    pub fn read(mem: &dyn MemRead, lay: &EcsLayout, at: u64) -> Result<HashTable> {
        let h = &lay.hash_map;
        let count = mem.read_u32(add(at, h.count)?)?;
        if count == 0 {
            // Пустая таблица — указатели могут быть любыми, читать не будем.
            return Ok(HashTable { occupancy: 0, capacity: 0, keys: 0, values: 0, count: 0 });
        }
        let t = HashTable {
            occupancy: mem.read_u64(add(at, h.occupancy)?)?,
            capacity: mem.read_u64(add(at, h.capacity)?)?,
            keys: mem.read_u64(add(at, h.keys)?)?,
            values: mem.read_u64(add(at, h.values)?)?,
            count,
        };
        if !t.capacity.is_power_of_two() || t.capacity > MAX_HASH_CAPACITY || t.count as u64 > t.capacity {
            return Err(EcsError::BadTable);
        }
        for p in [t.occupancy, t.keys, t.values] {
            if !plausible_ptr(p) {
                return Err(EcsError::BadTable);
            }
        }
        Ok(t)
    }
    /// Номер ячейки с ключом `key`, поиск с позиции `start` (до маски). None — ключа нет.
    pub fn find(&self, mem: &dyn MemRead, start: u64, key: u32) -> Result<Option<u64>> {
        if self.count == 0 {
            return Ok(None);
        }
        let mask = self.capacity - 1;
        let mut i = start & mask;
        for _ in 0..self.capacity.min(MAX_PROBES) {
            let word = mem.read_u64(add(self.occupancy, (i >> 6) * 8)?)?;
            if (word >> (i & 63)) & 1 == 0 {
                return Ok(None);
            }
            if mem.read_u32(add(self.keys, i * 4)?)? == key {
                return Ok(Some(i));
            }
            i = (i + 1) & mask;
        }
        Err(EcsError::ProbeLimit)
    }
}

/// Найденный мир: начало блока и вид (0 сервер, 1 предсказание, 2 клиент).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct World {
    pub base: u64,
    pub kind: u8,
}

pub const KIND_SERVER: u8 = 0;
pub const KIND_CLIENT: u8 = 2;

/// Дешёвая проверка на каждом тике: все самоссылки сходятся и вид мира равен ожидаемому.
pub fn check_world(mem: &dyn MemRead, lay: &EcsLayout, w: u64, kind: u8) -> Result<()> {
    for &(at, to) in &lay.self_pointers {
        if mem.read_u64(add(w, at)?)? != add(w, to)? {
            return Err(EcsError::BadWorld);
        }
    }
    if mem.read_u8(add(w, lay.kind)?)? != kind {
        return Err(EcsError::BadWorld);
    }
    Ok(())
}

/// Проверить, что по адресу `w` лежит мир: все самоссылки сходятся, байт вида 0…2,
/// в реестре типов есть `CurrentTransform`.
pub fn confirm_world(mem: &dyn MemRead, lay: &EcsLayout, w: u64) -> Result<World> {
    for &(at, to) in &lay.self_pointers {
        if mem.read_u64(add(w, at)?)? != add(w, to)? {
            return Err(EcsError::BadWorld);
        }
    }
    let kind = mem.read_u8(add(w, lay.kind)?)?;
    if kind > 2 {
        return Err(EcsError::BadWorld);
    }
    type_index(mem, lay, w, lay.current_transform.hash)?;
    Ok(World { base: w, kind })
}

/// Размер страницы для повторного чтения куска, который целиком не прочитался.
pub const PAGE: u64 = 0x1000;

/// Проверить слова одного прочитанного участка `[pos, pos+buf.len())`.
fn scan_buf(mem: &dyn MemRead, lay: &EcsLayout, buf: &[u8], pos: u64, last: u64, delta: u64, sp_at: u64, out: &mut Vec<World>) {
    for (i, word) in buf.chunks_exact(8).enumerate() {
        let a = pos + i as u64 * 8;
        if a > last {
            break;
        }
        let v = u64::from_le_bytes(word.try_into().unwrap_or([0; 8]));
        if a.checked_sub(delta) != Some(v) {
            continue;
        }
        let w = a - sp_at;
        if out.iter().any(|x| x.base == w) {
            continue;
        }
        if let Ok(world) = confirm_world(mem, lay, w) {
            out.push(world);
        }
    }
}

/// Участок `[from, to)` кусками; кусок, не прочитавшийся целиком, — по страницам.
#[allow(clippy::too_many_arguments)]
fn scan_range(mem: &dyn MemRead, lay: &EcsLayout, from: u64, to: u64, chunk: u64, last: u64, delta: u64, sp_at: u64, out: &mut Vec<World>) -> Result<()> {
    let mut pos = from;
    while pos < to {
        // Куски кончаются на границе страницы, чтобы повтор по страницам их покрывал.
        let end = (pos / PAGE * PAGE).saturating_add(chunk).min(to);
        let len = end - pos;
        match mem.read_vec(pos, len as usize) {
            Ok(buf) => scan_buf(mem, lay, &buf, pos, last, delta, sp_at, out),
            Err(_) => {
                let mut p = pos;
                while p < pos + len {
                    let l = (PAGE - (p % PAGE)).min(pos + len - p);
                    if let Ok(buf) = mem.read_vec(p, l as usize) {
                        scan_buf(mem, lay, &buf, p, last, delta, sp_at, out);
                    }
                    p += l;
                }
            }
        }
        if out.len() > MAX_WORLDS {
            return Err(EcsError::TooManyWorlds);
        }
        pos += len;
    }
    Ok(())
}

/// Скан областей памяти: в каждой области не меньше мира ищем 8-байтное слово по адресу `A`,
/// равное `A − (at − to)` первой самоссылки; кандидат `W = A − at` подтверждаем `confirm_world`.
/// Читаем кусками `chunk` байт; кусок, который не прочитался целиком, перечитываем по страницам
/// (нечитаемые страницы пропускаются). Больше MAX_WORLDS миров — ошибка, а не обрезанный список.
/// Для записи фикстуры скан нужно вести мимо RecordingMem (`RecordingMem::inner`).
pub fn scan_worlds(mem: &dyn MemRead, lay: &EcsLayout, chunk: usize) -> Result<Vec<World>> {
    let Some(&(sp_at, sp_to)) = lay.self_pointers.first() else { return Ok(Vec::new()) };
    let Some(delta) = sp_at.checked_sub(sp_to) else { return Ok(Vec::new()) };
    let chunk = (chunk.max(PAGE as usize) as u64) / PAGE * PAGE;
    let mut out: Vec<World> = Vec::new();
    for r in mem.regions() {
        if r.size < lay.world_size {
            continue;
        }
        // Слово самоссылки лежит в [base + sp_at, end − world_size + sp_at].
        let (Some(first), Some(last)) = (
            r.base.checked_add(sp_at),
            r.end().checked_sub(lay.world_size).and_then(|x| x.checked_add(sp_at)),
        ) else {
            continue;
        };
        // Читаем только то, что источник считает читаемым, в пределах окна первой самоссылки.
        let window_end = last.saturating_add(8);
        let window = Region { base: first, size: window_end.saturating_sub(first) };
        for part in mem.readable(window) {
            let (from, to) = (part.base.max(first), part.end().min(window_end));
            let Some(from) = from.checked_add(7).map(|x| x & !7) else { continue };
            scan_range(mem, lay, from, to, chunk, last, delta, sp_at, &mut out)?;
        }
    }
    Ok(out)
}

/// Номер записи и указатель на объект синглтона по имени. Перебор массива записей мира;
/// из каждой записи читаются только хеш имени и указатель (имя лежит в самой записи — не читаем).
pub fn find_singleton_entry(mem: &dyn MemRead, lay: &EcsLayout, w: u64, name: &str) -> Result<(usize, u64)> {
    let arr = mem.read_u64(add(w, lay.singleton_array)?)?;
    let count = mem.read_u64(add(w, lay.singleton_count)?)?;
    if count == 0 {
        return Err(EcsError::NotFound);
    }
    if count > MAX_SINGLETONS {
        return Err(EcsError::BadTable);
    }
    let arr = ptr(arr)?;
    let want = fnv1a32(name.as_bytes());
    let mut found = None;
    for i in 0..count {
        let e = add(arr, i * lay.singleton_stride)?;
        if mem.read_u32(add(e, lay.singleton_hash)?)? != want {
            continue;
        }
        if found.is_some() {
            return Err(EcsError::Ambiguous);
        }
        found = Some((i as usize, mem.read_u64(add(e, lay.singleton_ptr)?)?));
    }
    let (i, p) = found.ok_or(EcsError::NotFound)?;
    Ok((i, ptr(p)?))
}

/// Указатель на объект синглтона по имени.
pub fn find_singleton(mem: &dyn MemRead, lay: &EcsLayout, w: u64, name: &str) -> Result<u64> {
    find_singleton_entry(mem, lay, w, name).map(|x| x.1)
}

/// Запись `idx` массива синглтонов всё ещё та же: номер в пределах счётчика, хеш имени и указатель.
pub fn singleton_entry_is(mem: &dyn MemRead, lay: &EcsLayout, w: u64, idx: usize, name: &str, p: u64) -> Result<bool> {
    let arr = ptr(mem.read_u64(add(w, lay.singleton_array)?)?)?;
    let count = mem.read_u64(add(w, lay.singleton_count)?)?;
    if idx as u64 >= count.min(MAX_SINGLETONS) {
        return Ok(false);
    }
    let e = add(arr, idx as u64 * lay.singleton_stride)?;
    Ok(mem.read_u32(add(e, lay.singleton_hash)?)? == fnv1a32(name.as_bytes()) && mem.read_u64(add(e, lay.singleton_ptr)?)? == p)
}
/// Наибольший индекс типа, который помещается в раскладку архетипа
/// (битовая карта до `offsets`, массивы offsets/strides по 2 байта).
pub fn max_types(lay: &EcsLayout) -> u64 {
    let by_bitmap = (lay.arch_offsets / 8) * 64;
    let by_arrays = lay.arch_strides.saturating_sub(lay.arch_offsets) / 2;
    by_bitmap.min(by_arrays)
}

/// Индекс типа компонента по хешу имени: реестр `[W + storage]` (должен быть самоссылкой),
/// карты «хеш → u16» в реестре по очереди. Ключ без перемешивания.
pub fn type_index(mem: &dyn MemRead, lay: &EcsLayout, w: u64, hash: u32) -> Result<u16> {
    let registry = mem.read_u64(add(w, lay.storage)?)?;
    if registry != add(w, lay.self_pointers[0].1)? {
        return Err(EcsError::BadWorld);
    }
    for &m in &lay.type_maps {
        let t = HashTable::read(mem, lay, add(registry, m)?)?;
        if let Some(slot) = t.find(mem, hash as u64, hash)? {
            let v = mem.read_u16(add(t.values, slot * 2)?)?;
            if v as u64 >= max_types(lay) {
                return Err(EcsError::BadTypeIndex(v));
            }
            return Ok(v);
        }
    }
    Err(EcsError::NotFound)
}

/// Указатель на запись сущности по id (карта сущностей мира, ключ перемешан).
pub fn entity_record_ptr(mem: &dyn MemRead, lay: &EcsLayout, w: u64, id: u32) -> Result<u64> {
    let t = HashTable::read(mem, lay, add(w, lay.entity_map)?)?;
    let slot = t.find(mem, mix_entity_id(id, lay.entity_id_mix) as u64, id)?.ok_or(EcsError::NotFound)?;
    ptr(mem.read_u64(add(t.values, slot * 8)?)?)
}

/// Запись сущности: раскладка архетипа, база чанка, индекс в чанке.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityRecord {
    pub layout: u64,
    pub chunk: u64,
    pub index: u32,
}

/// Запись читается по полям.
pub fn read_record(mem: &dyn MemRead, lay: &EcsLayout, rec: u64) -> Result<EntityRecord> {
    let r = EntityRecord {
        layout: ptr(mem.read_u64(add(rec, lay.record_layout)?)?)?,
        chunk: ptr(mem.read_u64(add(rec, lay.record_chunk)?)?)?,
        index: mem.read_u32(add(rec, lay.record_index)?)?,
    };
    if r.index >= MAX_CHUNK_INDEX {
        return Err(EcsError::BadChunkIndex(r.index));
    }
    Ok(r)
}
/// Есть ли у архетипа компонент типа `t`.
pub fn has_component(mem: &dyn MemRead, lay: &EcsLayout, rec: &EntityRecord, t: u16) -> Result<bool> {
    if t as u64 >= max_types(lay) {
        return Err(EcsError::BadTypeIndex(t));
    }
    let word = mem.read_u64(add(rec.layout, (t as u64 >> 6) * 8)?)?;
    Ok((word >> (t & 63)) & 1 == 1)
}

/// Адрес компонента: `база чанка + offset[t] + индекс × stride[t]`. None — у сущности нет компонента.
/// `size` — размер компонента: шаг меньше него считается мусором.
pub fn component_addr(mem: &dyn MemRead, lay: &EcsLayout, rec: &EntityRecord, t: u16, size: u64) -> Result<Option<u64>> {
    if !has_component(mem, lay, rec, t)? {
        return Ok(None);
    }
    let off = mem.read_u16(add(rec.layout, lay.arch_offsets + 2 * t as u64)?)?;
    let stride = mem.read_u16(add(rec.layout, lay.arch_strides + 2 * t as u64)?)?;
    // На подстроенном профиле (новая версия игры) размер обязан совпасть с шагом: добавили слот — размер вырос.
    if stride == 0 || (stride as u64) < size || (lay.exact_sizes && stride as u64 != size) {
        return Err(EcsError::BadStride(stride));
    }
    let a = add(add(rec.chunk, off as u64)?, (rec.index as u64).checked_mul(stride as u64).ok_or(EcsError::Overflow)?)?;
    Ok(Some(a))
}

/// Наибольший id сущности-игрока (id игроков — 1…mask+1).
pub fn max_player_id(lay: &EcsLayout) -> u32 {
    (lay.player_id_mask as u32).saturating_add(1)
}

/// Id сущностей-игроков в мире: 1…64, у которых есть запись и компонент `PlayerState`.
pub fn player_ids(mem: &dyn MemRead, lay: &EcsLayout, w: u64) -> Result<Vec<u32>> {
    let t = type_index(mem, lay, w, lay.player_state.hash)?;
    let mut out = Vec::new();
    for id in 1..=max_player_id(lay) {
        match entity_record_ptr(mem, lay, w, id) {
            Ok(p) => {
                let rec = read_record(mem, lay, p)?;
                if has_component(mem, lay, &rec, t)? {
                    out.push(id);
                }
            }
            Err(EcsError::NotFound) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(out)
}

/// Кусок таблицы (ячеек), который читается одним вызовом при обходе всех сущностей.
const SWEEP_SLOTS: u64 = 1 << 16;
/// Записи сущностей ближе друг к другу, чем на столько байт, читаются одним вызовом.
const SWEEP_GAP: u64 = 4096;
/// Один вызов при чтении записей — не больше стольких байт.
const SWEEP_SPAN: u64 = 1 << 20;

/// Все сущности мира `w`, у которых есть компонент типа `t` (18.12, станции и растения): (id, запись).
/// Обход всей карты сущностей крупными чтениями: битовая карта занятости, ключи и значения кусками,
/// записи сущностей — пачками соседних адресов; наличие компонента — по архетипу (один раз на архетип).
/// Сущность, чья запись не читается или не похожа на запись, пропускается.
pub fn entities_with(mem: &dyn MemRead, lay: &EcsLayout, w: u64, t: u16) -> Result<Vec<(u32, EntityRecord)>> {
    if t as u64 >= max_types(lay) {
        return Err(EcsError::BadTypeIndex(t));
    }
    let table = HashTable::read(mem, lay, add(w, lay.entity_map)?)?;
    if table.count == 0 {
        return Ok(Vec::new());
    }
    let occ = mem.read_vec(table.occupancy, table.capacity.div_ceil(64) as usize * 8)?;
    let bit = |i: u64| (occ[(i / 8) as usize] >> (i % 8)) & 1 == 1;
    // (id, указатель на запись) занятых ячеек.
    let mut live: Vec<(u32, u64)> = Vec::with_capacity(table.count as usize);
    let mut start = 0u64;
    while start < table.capacity {
        let n = SWEEP_SLOTS.min(table.capacity - start);
        if (start..start + n).any(bit) {
            let keys = mem.read_vec(add(table.keys, start * 4)?, n as usize * 4)?;
            let vals = mem.read_vec(add(table.values, start * 8)?, n as usize * 8)?;
            for i in 0..n {
                if bit(start + i) {
                    let k = i as usize;
                    let id = u32::from_le_bytes(keys[k * 4..k * 4 + 4].try_into().unwrap());
                    let p = u64::from_le_bytes(vals[k * 8..k * 8 + 8].try_into().unwrap());
                    if plausible_ptr(p) {
                        live.push((id, p));
                    }
                }
            }
        }
        start += n;
    }
    if live.len() > table.count as usize {
        return Err(EcsError::BadTable);
    }
    live.sort_by_key(|x| x.1);
    let rec_len = lay.record_layout.max(lay.record_chunk).max(lay.record_index) + 8;
    let mut has: std::collections::HashMap<u64, bool> = std::collections::HashMap::new();
    let mut out = Vec::new();
    let mut i = 0;
    while i < live.len() {
        // Пачка соседних записей: [i, j).
        let first = live[i].1;
        let mut j = i + 1;
        while j < live.len() && live[j].1 - live[j - 1].1 <= SWEEP_GAP && live[j].1 + rec_len - first <= SWEEP_SPAN {
            j += 1;
        }
        let end = live[j - 1].1 + rec_len;
        // Пачка не читается целиком (запись на краю освобождённой памяти) — читаем записи по одной.
        let whole = mem.read_vec(first, (end - first) as usize).ok();
        for &(id, p) in &live[i..j] {
            let one;
            let (buf, o) = match &whole {
                Some(b) => (b, (p - first) as usize),
                None => match mem.read_vec(p, rec_len as usize) {
                    Ok(b) => {
                        one = b;
                        (&one, 0)
                    }
                    Err(_) => continue,
                },
            };
            let at = |f: u64| u64::from_le_bytes(buf[o + f as usize..o + f as usize + 8].try_into().unwrap());
            let r = EntityRecord { layout: at(lay.record_layout), chunk: at(lay.record_chunk), index: at(lay.record_index) as u32 };
            if !plausible_ptr(r.layout) || !plausible_ptr(r.chunk) || r.index >= MAX_CHUNK_INDEX {
                continue;
            }
            let yes = match has.get(&r.layout) {
                Some(&y) => y,
                None => {
                    let y = has_component(mem, lay, &r, t).unwrap_or(false);
                    has.insert(r.layout, y);
                    y
                }
            };
            if yes {
                out.push((id, r));
            }
        }
        i = j;
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::live::mem::{Region, SnapshotMem};
    use crate::live::profile;

    pub fn layout() -> EcsLayout {
        profile::select("5d9ef2f140b8ed49e30dbee655841b89d08baec20f799a1817e171a18a850c77").unwrap().ecs
    }

    #[test]
    fn adapted_profile_demands_stride_equal_to_size() {
        use crate::live::synth::{Synth, WorldSpec};
        let mut s = Synth::new(layout());
        s.exact = true;
        let ws = s.lay.world_size;
        let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, entities: vec![(2, [1.0, 1.0, 1.0], true)], local_player: None });
        s.attach(sv.w, &sv.records[0], "stamina", &[0u8; 40]);
        let mut lay = s.lay.clone();
        let hash = lay.attributes.iter().find(|a| a.id == "stamina").unwrap().ty.hash;
        let t = type_index(&s.mem, &lay, sv.w, hash).unwrap();
        let rec = read_record(&s.mem, &lay, sv.records[0].1).unwrap();
        // Шаг 40: обычный профиль принимает размер не больше шага, подстроенный — только равный.
        assert!(component_addr(&s.mem, &lay, &rec, t, 36).unwrap().is_some());
        lay.exact_sizes = true;
        assert_eq!(component_addr(&s.mem, &lay, &rec, t, 36), Err(EcsError::BadStride(40)));
        assert!(component_addr(&s.mem, &lay, &rec, t, 40).unwrap().is_some());
        assert_eq!(component_addr(&s.mem, &lay, &rec, t, 48), Err(EcsError::BadStride(40)));
    }

    #[test]
    fn hashes() {
        assert_eq!(fnv1a32(b"keen::ecs::CurrentTransform"), 0x027AC564);
        assert_eq!(fnv1a32(b"keen::ecs::PlayerState"), 0x6FF967BB);
        // Значения, посчитанные вручную по коду +9B4DC0.
        assert_eq!(mix_entity_id(0, 0x45D9F3B), 0);
        let x1 = 1u32.wrapping_mul(0x45D9F3B);
        let x2 = ((x1 >> 16) ^ x1).wrapping_mul(0x45D9F3B);
        assert_eq!(mix_entity_id(1, 0x45D9F3B), (x2 >> 16) ^ x2);
    }

    #[test]
    fn layout_limits() {
        let l = layout();
        assert_eq!(max_types(&l), 1024);
        assert_eq!(max_player_id(&l), 64);
    }

    #[test]
    fn empty_and_garbage_tables() {
        let l = layout();
        let mut m = SnapshotMem::new();
        // Пустая таблица: count = 0, указатели мусорные — не читаем.
        m.put(0x10_0000, &[0xFF; 0x60]);
        m.put_u32(0x10_0000 + l.hash_map.count, 0);
        let t = HashTable::read(&m, &l, 0x10_0000).unwrap();
        assert_eq!(t.find(&m, 5, 5), Ok(None));
        // Ёмкость не степень двойки.
        m.put_u32(0x10_0000 + l.hash_map.count, 3);
        m.put_u64(0x10_0000 + l.hash_map.capacity, 6);
        assert_eq!(HashTable::read(&m, &l, 0x10_0000), Err(EcsError::BadTable));
        // Огромная ёмкость.
        m.put_u64(0x10_0000 + l.hash_map.capacity, 1 << 40);
        assert_eq!(HashTable::read(&m, &l, 0x10_0000), Err(EcsError::BadTable));
        // Счётчик больше ёмкости.
        m.put_u64(0x10_0000 + l.hash_map.capacity, 4);
        m.put_u32(0x10_0000 + l.hash_map.count, 5);
        assert_eq!(HashTable::read(&m, &l, 0x10_0000), Err(EcsError::BadTable));
        // Нулевой указатель ключей.
        m.put_u32(0x10_0000 + l.hash_map.count, 1);
        m.put_u64(0x10_0000 + l.hash_map.occupancy, 0x20_0000);
        m.put_u64(0x10_0000 + l.hash_map.values, 0x20_0000);
        m.put_u64(0x10_0000 + l.hash_map.keys, 0);
        assert_eq!(HashTable::read(&m, &l, 0x10_0000), Err(EcsError::BadTable));
        // Нечитаемый заголовок.
        assert!(matches!(HashTable::read(&m, &l, 0x90_0000), Err(EcsError::Mem(_))));
    }

    #[test]
    fn full_table_stops() {
        let l = layout();
        let mut m = SnapshotMem::new();
        let t = HashTable { occupancy: 0x20_0000, capacity: 8, keys: 0x21_0000, values: 0x22_0000, count: 8 };
        m.put_u64(t.occupancy, 0xFF); // все 8 ячеек заняты
        for i in 0..8 {
            m.put_u32(t.keys + i * 4, 100 + i as u32);
        }
        assert_eq!(t.find(&m, 3, 105), Ok(Some(5)));
        assert_eq!(t.find(&m, 7, 100), Ok(Some(0))); // переход через конец
        assert_eq!(t.find(&m, 0, 999), Err(EcsError::ProbeLimit));
        let _ = l;
    }

    use crate::live::synth::{Synth, WorldSpec};

    fn spec(kind: u8) -> WorldSpec {
        WorldSpec { kind, entities: vec![(1, [10.0, 20.0, 30.0], true), (5, [1.0, 1.0, 1.0], false)], local_player: Some(1) }
    }

    #[test]
    fn scan_finds_worlds_and_kinds() {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &spec(KIND_CLIENT));
        let sv = s.world(0x20_0000_0000, ws + 0x1000, 0x800, &spec(KIND_SERVER));
        let mut got = scan_worlds(&s.mem, &s.lay, 1 << 20).unwrap();
        got.sort_by_key(|w| w.base);
        assert_eq!(got, vec![World { base: c.w, kind: KIND_CLIENT }, World { base: sv.w, kind: KIND_SERVER }]);
    }

    #[test]
    fn scan_candidate_on_chunk_boundary() {
        let chunk = 1u64 << 20;
        for off in [chunk - 8, chunk, chunk + 8, 3 * chunk - 8, 0x40] {
            let mut s = Synth::new(layout());
            let ws = s.lay.world_size;
            let b = s.world(0x10_0000_0000, ws + 4 * chunk, off, &spec(KIND_CLIENT));
            let got = scan_worlds(&s.mem, &s.lay, chunk as usize).unwrap();
            assert_eq!(got, vec![World { base: b.w, kind: KIND_CLIENT }], "смещение {off:#x}");
            // Мир в самом конце области.
            let mut s = Synth::new(layout());
            let b = s.world(0x10_0000_0000, ws + 4 * chunk, 4 * chunk, &spec(KIND_CLIENT));
            assert_eq!(scan_worlds(&s.mem, &s.lay, chunk as usize).unwrap(), vec![World { base: b.w, kind: KIND_CLIENT }]);
        }
    }

    #[test]
    fn scan_rejects_broken_self_pointers() {
        let l = layout();
        for broken in 0..l.self_pointers.len() {
            let mut s = Synth::new(l.clone());
            let ws = s.lay.world_size;
            let b = s.world(0x10_0000_0000, ws, 0, &spec(KIND_CLIENT));
            let (at, to) = l.self_pointers[broken];
            s.mem.put_u64(b.w + at, b.w + to + 8);
            assert!(scan_worlds(&s.mem, &s.lay, 1 << 20).unwrap().is_empty(), "битая самоссылка {broken}");
            assert_eq!(confirm_world(&s.mem, &s.lay, b.w), Err(EcsError::BadWorld));
        }
        // Неполные: самоссылка не прочитана (нет байтов).
        let mut s = Synth::new(l.clone());
        let mut m2 = SnapshotMem::new();
        let ws = s.lay.world_size;
        let b = s.world(0x10_0000_0000, ws, 0, &spec(KIND_CLIENT));
        let (at0, to0) = l.self_pointers[0];
        m2.add_region(0x10_0000_0000, ws);
        m2.put_u64(b.w + at0, b.w + to0);
        assert!(scan_worlds(&m2, &l, 1 << 20).unwrap().is_empty());
        // Байт вида вне 0…2.
        s.mem.put_u8(b.w + l.kind, 7);
        assert!(scan_worlds(&s.mem, &s.lay, 1 << 20).unwrap().is_empty());
    }

    #[test]
    fn scan_skips_small_and_unreadable_regions() {
        let l = layout();
        let mut m = SnapshotMem::new();
        m.add_region(0x10_0000, 0x1000); // мала
        m.add_region(0x20_0000_0000, l.world_size * 2); // велика, но ничего не прочитать
        m.add_region(u64::MAX - 0x100, 0x1000); // переполнение конца
        assert!(scan_worlds(&m, &l, 1 << 20).unwrap().is_empty());
        assert!(scan_worlds(&m, &l, 0).unwrap().is_empty()); // мусорный размер куска
    }

    #[test]
    fn world_without_transform_type_is_rejected() {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let b = s.world(0x10_0000_0000, ws, 0, &spec(KIND_CLIENT));
        s.mem.put_u32(b.type_map_ct + s.lay.hash_map.count, 0);
        assert!(scan_worlds(&s.mem, &s.lay, 1 << 20).unwrap().is_empty());
    }

    #[test]
    fn unreadable_page_does_not_hide_world() {
        let chunk = 1u64 << 20;
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let b = s.world(0x10_0000_0000, ws + 4 * chunk, chunk + 0x3000, &spec(KIND_CLIENT));
        // Дыра в той же странице-куске, где самоссылка, но на другой странице.
        let a = b.w + s.lay.self_pointers[0].0;
        s.mem.forget((a & !0xFFF) + 0x2000, 0x1000);
        s.mem.forget((a & !0xFFF) - 0x5000, 0x10);
        assert_eq!(scan_worlds(&s.mem, &s.lay, chunk as usize).unwrap(), vec![World { base: b.w, kind: KIND_CLIENT }]);
    }

    /// Память, которая сама знает свои нечитаемые дыры (как живой процесс) и считает чтения.
    struct Holey {
        inner: SnapshotMem,
        hole: (u64, u64),
        hole_reads: std::cell::Cell<u32>,
    }

    impl MemRead for Holey {
        fn read(&self, addr: u64, buf: &mut [u8]) -> std::result::Result<(), MemError> {
            if addr < self.hole.1 && addr + buf.len() as u64 > self.hole.0 {
                self.hole_reads.set(self.hole_reads.get() + 1);
                return Err(MemError::Unmapped(addr));
            }
            self.inner.read(addr, buf)
        }
        fn regions(&self) -> Vec<Region> {
            self.inner.regions()
        }
        fn readable(&self, r: Region) -> Vec<Region> {
            let (a, b) = self.hole;
            [(r.base, a.min(r.end())), (b.max(r.base), r.end())]
                .into_iter()
                .filter(|(x, y)| y > x)
                .map(|(x, y)| Region { base: x, size: y - x })
                .collect()
        }
    }

    #[test]
    fn scan_does_not_touch_known_holes() {
        let chunk = 1u64 << 20;
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let base = 0x10_0000_0000;
        let b = s.world(base, ws + 8 * chunk, 6 * chunk, &spec(KIND_CLIENT));
        let sp = s.lay.self_pointers[0].0;
        let m = Holey { inner: s.mem.clone(), hole: (base + sp + chunk, base + sp + 5 * chunk), hole_reads: 0.into() };
        assert_eq!(scan_worlds(&m, &s.lay, chunk as usize).unwrap(), vec![World { base: b.w, kind: KIND_CLIENT }]);
        assert_eq!(m.hole_reads.get(), 0);
    }

    #[test]
    fn too_many_worlds_is_refusal() {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        for i in 0..MAX_WORLDS as u64 {
            s.world(0x10_0000_0000 + i * 0x1_0000_0000, ws, 0, &spec(KIND_CLIENT));
        }
        assert_eq!(scan_worlds(&s.mem, &s.lay, 1 << 20).unwrap().len(), MAX_WORLDS);
        s.world(0x10_0000_0000 + 0x40_0000_0000, ws, 0, &spec(KIND_CLIENT));
        assert_eq!(scan_worlds(&s.mem, &s.lay, 1 << 20), Err(EcsError::TooManyWorlds));
    }

    #[test]
    fn singleton_garbage() {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let b = s.world(0x10_0000_0000, ws, 0, &spec(KIND_CLIENT));
        let l = s.lay.clone();
        assert_eq!(find_singleton(&s.mem, &l, b.w, &l.local_player_data), Ok(b.lpd));
        s.mem.put_u64(b.w + l.singleton_count, 1 << 40);
        assert_eq!(find_singleton(&s.mem, &l, b.w, &l.local_player_data), Err(EcsError::BadTable));
        s.mem.put_u64(b.w + l.singleton_count, 0);
        assert_eq!(find_singleton(&s.mem, &l, b.w, &l.local_player_data), Err(EcsError::NotFound));
        s.mem.put_u64(b.w + l.singleton_count, 3);
        s.mem.put_u64(b.w + l.singleton_array, 8);
        assert_eq!(find_singleton(&s.mem, &l, b.w, &l.local_player_data), Err(EcsError::BadPointer(8)));
    }

    #[test]
    fn plausible_pointers() {
        assert!(!plausible_ptr(0));
        assert!(!plausible_ptr(0xFFFF));
        assert!(plausible_ptr(0x1_0000));
        assert!(plausible_ptr(0x7FF6_0000_0000));
        assert!(!plausible_ptr(0xFFFF_8000_0000_0000));
    }
}
