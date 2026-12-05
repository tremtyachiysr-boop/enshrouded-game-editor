// Чтение памяти через один интерфейс: живой процесс (этап 1), файл exe, разложенный по секциям,
// снимок-фикстура и обёртка, которая запоминает прочитанное. Интерфейса записи здесь нет и не будет:
// «живой» режим этапа 0 только читает.
use std::cell::RefCell;
use std::collections::BTreeMap;

use super::pe::PeFile;

/// Область памяти: начало и размер в байтах.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Region {
    pub base: u64,
    pub size: u64,
}

impl Region {
    pub fn end(&self) -> u64 {
        self.base.saturating_add(self.size)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemError {
    /// Адрес (или часть диапазона) не отображён / не прочитан.
    Unmapped(u64),
    /// Запрошено больше, чем разрешено за одно чтение.
    TooLarge(usize),
}

/// Больше за одно чтение не просим: защита от мусорных размеров.
pub const MAX_READ: usize = 16 << 20;

pub trait MemRead {
    /// Прочитать ровно `buf.len()` байт с адреса `addr`. Частичное чтение — ошибка.
    fn read(&self, addr: u64, buf: &mut [u8]) -> Result<(), MemError>;
    /// Области, которые можно перебирать при поиске мира.
    fn regions(&self) -> Vec<Region>;
    /// Куски области, которые имеет смысл читать. Живой процесс знает свои дыры и страницы-сторожа
    /// и не даёт скану их трогать; остальные источники читают область целиком.
    fn readable(&self, r: Region) -> Vec<Region> {
        vec![r]
    }

    fn read_vec(&self, addr: u64, len: usize) -> Result<Vec<u8>, MemError> {
        if len > MAX_READ {
            return Err(MemError::TooLarge(len));
        }
        let mut v = vec![0u8; len];
        self.read(addr, &mut v)?;
        Ok(v)
    }
    fn read_u8(&self, addr: u64) -> Result<u8, MemError> {
        let mut b = [0u8; 1];
        self.read(addr, &mut b)?;
        Ok(b[0])
    }
    fn read_u16(&self, addr: u64) -> Result<u16, MemError> {
        let mut b = [0u8; 2];
        self.read(addr, &mut b)?;
        Ok(u16::from_le_bytes(b))
    }
    fn read_u32(&self, addr: u64) -> Result<u32, MemError> {
        let mut b = [0u8; 4];
        self.read(addr, &mut b)?;
        Ok(u32::from_le_bytes(b))
    }
    fn read_u64(&self, addr: u64) -> Result<u64, MemError> {
        let mut b = [0u8; 8];
        self.read(addr, &mut b)?;
        Ok(u64::from_le_bytes(b))
    }
}

/// Ссылка на источник — тоже источник (запись фикстуры поверх уже открытого процесса).
impl<M: MemRead + ?Sized> MemRead for &M {
    fn read(&self, addr: u64, buf: &mut [u8]) -> Result<(), MemError> {
        (**self).read(addr, buf)
    }
    fn regions(&self) -> Vec<Region> {
        (**self).regions()
    }
    fn readable(&self, r: Region) -> Vec<Region> {
        (**self).readable(r)
    }
}

/// Файл exe, разложенный по секциям так, как его кладёт загрузчик (адрес = база + RVA).
/// Хвост секции сверх данных файла (`.data` и т. п.) читается нулями.
pub struct ImageMem {
    base: u64,
    sections: Vec<(u64, u64, Vec<u8>)>, // (rva, виртуальный размер, данные из файла)
}

impl ImageMem {
    pub fn new(pe: &PeFile, base: u64) -> ImageMem {
        let sections = pe
            .sections
            .iter()
            .map(|s| {
                let data = pe.section_data(s).to_vec();
                (s.rva as u64, (s.virtual_size.max(s.raw_size)) as u64, data)
            })
            .collect();
        ImageMem { base, sections }
    }
    pub fn base(&self) -> u64 {
        self.base
    }
}

impl MemRead for ImageMem {
    fn read(&self, addr: u64, buf: &mut [u8]) -> Result<(), MemError> {
        let rva = addr.checked_sub(self.base).ok_or(MemError::Unmapped(addr))?;
        let len = buf.len() as u64;
        let (srva, vsize, data) = self
            .sections
            .iter()
            .find(|(r, v, _)| rva >= *r && rva.saturating_add(len) <= r + v)
            .ok_or(MemError::Unmapped(addr))?;
        let _ = vsize;
        let off = (rva - srva) as usize;
        for (i, b) in buf.iter_mut().enumerate() {
            *b = data.get(off + i).copied().unwrap_or(0);
        }
        Ok(())
    }
    fn regions(&self) -> Vec<Region> {
        self.sections
            .iter()
            .map(|(r, v, _)| Region { base: self.base + r, size: *v })
            .collect()
    }
}

/// Снимок памяти: список областей и куски байтов. Читать можно только то, что лежит в кусках
/// (соседние куски склеиваются). Формат файла фикстуры: `{ regions: [{base,size}], blobs: [{addr, bytes}] }`,
/// байты — hex-строкой.
#[derive(Default, Clone, Debug)]
pub struct SnapshotMem {
    regions: Vec<Region>,
    blobs: BTreeMap<u64, Vec<u8>>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SnapshotFile {
    regions: Vec<Region>,
    blobs: Vec<BlobFile>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct BlobFile {
    addr: u64,
    bytes: String,
}

impl SnapshotMem {
    pub fn new() -> SnapshotMem {
        SnapshotMem::default()
    }
    pub fn add_region(&mut self, base: u64, size: u64) {
        self.regions.push(Region { base, size });
    }
    /// Добавить кусок (помощник тестов): кусок за концом адресного пространства молча не кладётся.
    pub fn put(&mut self, addr: u64, bytes: &[u8]) {
        let _ = self.try_put(addr, bytes);
    }

    /// Добавить кусок; пересечения с уже лежащими кусками перезаписываются новым.
    pub fn try_put(&mut self, addr: u64, bytes: &[u8]) -> Result<(), String> {
        if bytes.is_empty() {
            return Ok(());
        }
        let end = addr
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| format!("кусок {addr:#x} выходит за конец адресного пространства"))?;
        // Быстрый путь: целиком внутри уже лежащего куска — пишем на месте.
        if let Some((a, b)) = self.blobs.range_mut(..=addr).next_back() {
            if end <= *a + b.len() as u64 {
                let o = (addr - *a) as usize;
                b[o..o + bytes.len()].copy_from_slice(bytes);
                return Ok(());
            }
        }
        // Слить с соседями и пересечениями в один кусок, чтобы чтение через границу работало.
        let mut start = addr;
        let mut stop = end;
        let touching: Vec<u64> = self
            .blobs
            .range(..=end)
            .filter(|(a, b)| **a + b.len() as u64 >= addr)
            .map(|(a, _)| *a)
            .collect();
        for a in &touching {
            let b = &self.blobs[a];
            start = start.min(*a);
            stop = stop.max(*a + b.len() as u64);
        }
        let mut merged = vec![0u8; (stop - start) as usize];
        for a in touching {
            let b = self.blobs.remove(&a).unwrap_or_default();
            let o = (a - start) as usize;
            merged[o..o + b.len()].copy_from_slice(&b);
        }
        let o = (addr - start) as usize;
        merged[o..o + bytes.len()].copy_from_slice(bytes);
        self.blobs.insert(start, merged);
        Ok(())
    }
    pub fn put_u32(&mut self, addr: u64, v: u32) {
        self.put(addr, &v.to_le_bytes());
    }
    pub fn put_u64(&mut self, addr: u64, v: u64) {
        self.put(addr, &v.to_le_bytes());
    }
    pub fn put_u16(&mut self, addr: u64, v: u16) {
        self.put(addr, &v.to_le_bytes());
    }
    pub fn put_u8(&mut self, addr: u64, v: u8) {
        self.put(addr, &[v]);
    }

    /// Все куски (для тестов, которые переносят синтетику в настоящую память).
    #[cfg(test)]
    pub fn blobs(&self) -> impl Iterator<Item = (u64, &[u8])> {
        self.blobs.iter().map(|(a, b)| (*a, b.as_slice()))
    }

    /// Сделать участок нечитаемым (дыра в снимке; для тестов скана).
    pub fn forget(&mut self, addr: u64, len: u64) {
        let Some(end) = addr.checked_add(len) else { return };
        let hit: Vec<u64> = self.blobs.range(..end).filter(|(a, b)| **a + b.len() as u64 > addr).map(|(a, _)| *a).collect();
        for a in hit {
            let b = self.blobs.remove(&a).unwrap_or_default();
            let bend = a + b.len() as u64;
            if a < addr {
                self.blobs.insert(a, b[..(addr - a) as usize].to_vec());
            }
            if bend > end {
                self.blobs.insert(end, b[(end - a) as usize..].to_vec());
            }
        }
    }

    pub fn blob_count(&self) -> usize {
        self.blobs.len()
    }
    pub fn total_bytes(&self) -> usize {
        self.blobs.values().map(|b| b.len()).sum()
    }

    pub fn from_json(text: &str) -> Result<SnapshotMem, String> {
        let f: SnapshotFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let mut s = SnapshotMem::new();
        s.regions = f.regions;
        for b in f.blobs {
            s.try_put(b.addr, &hex_decode(&b.bytes)?)?;
        }
        Ok(s)
    }

    /// Сохранить фикстуру. Отказ, если в байтах есть похожее на текст (ник и т. п.):
    /// строк из памяти в фикстурах быть не должно. Это второй рубеж: главный — `RecordingMem`
    /// записывает только поля. Короткие (до 6 символов ASCII) строки фильтр не ловит.
    pub fn to_json(&self) -> Result<String, String> {
        for (a, b) in &self.blobs {
            if let Some((o, kind)) = find_text(b) {
                return Err(format!(
                    "в снимке похожий на текст участок по адресу {:#x} ({kind}, кусок {} байт)",
                    a + o as u64,
                    b.len()
                ));
            }
        }
        let f = SnapshotFile {
            regions: self.regions.clone(),
            blobs: self
                .blobs
                .iter()
                .map(|(a, b)| BlobFile { addr: *a, bytes: hex_encode(b) })
                .collect(),
        };
        serde_json::to_string(&f).map_err(|e| e.to_string())
    }
}

impl MemRead for SnapshotMem {
    fn read(&self, addr: u64, buf: &mut [u8]) -> Result<(), MemError> {
        if buf.is_empty() {
            return Ok(());
        }
        let end = addr.checked_add(buf.len() as u64).ok_or(MemError::Unmapped(addr))?;
        let (a, b) = self.blobs.range(..=addr).next_back().ok_or(MemError::Unmapped(addr))?;
        if end > a + b.len() as u64 {
            return Err(MemError::Unmapped(addr));
        }
        let o = (addr - a) as usize;
        buf.copy_from_slice(&b[o..o + buf.len()]);
        Ok(())
    }
    fn regions(&self) -> Vec<Region> {
        self.regions.clone()
    }
}

/// Размер чтения CurrentTransform целиком (три int64, кватернион, масштаб) — единственное
/// чтение крупнее одного поля, которое разрешено записывать в фикстуру.
pub const RECORD_TRANSFORM: usize = 56;

/// Обёртка: читает через `inner` и запоминает прочитанное — но только чтения размером с одно поле
/// (1, 2, 4, 8 байт) и CurrentTransform (56 байт). Читатель ECS читает только числовые поля,
/// поэтому в фикстуру не попадают строки (ники, имена синглтонов) и произвольная куча.
/// Любое другое чтение проходит, но делает фикстуру недействительной (`into_snapshot` — ошибка).
/// Скан миров (куски по мегабайтам) нужно вести через `inner()`, мимо записи.
pub struct RecordingMem<M: MemRead> {
    inner: M,
    log: RefCell<Vec<(u64, Vec<u8>)>>,
    refused: std::cell::Cell<usize>,
}

impl<M: MemRead> RecordingMem<M> {
    pub fn new(inner: M) -> RecordingMem<M> {
        RecordingMem { inner, log: RefCell::new(Vec::new()), refused: 0.into() }
    }
    /// Память без записи — для скана.
    pub fn inner(&self) -> &M {
        &self.inner
    }
    pub fn into_snapshot(self) -> Result<SnapshotMem, String> {
        if self.refused.get() > 0 {
            return Err(format!("читатель сделал {} чтений не по полям — фикстура не собрана", self.refused.get()));
        }
        let mut s = SnapshotMem::new();
        let regions = self.inner.regions();
        for (a, b) in self.log.into_inner() {
            s.try_put(a, &b)?;
        }
        // Только области, где лежит записанное: список всех выделений процесса фикстуре не нужен.
        for r in regions {
            if s.blobs.range(r.base..r.end()).next().is_some() {
                s.add_region(r.base, r.size);
            }
        }
        Ok(s)
    }
}

impl<M: MemRead> MemRead for RecordingMem<M> {
    fn read(&self, addr: u64, buf: &mut [u8]) -> Result<(), MemError> {
        self.inner.read(addr, buf)?;
        if matches!(buf.len(), 1 | 2 | 4 | 8 | RECORD_TRANSFORM) {
            self.log.borrow_mut().push((addr, buf.to_vec()));
        } else {
            self.refused.set(self.refused.get() + 1);
        }
        Ok(())
    }
    fn regions(&self) -> Vec<Region> {
        self.inner.regions()
    }
    fn readable(&self, r: Region) -> Vec<Region> {
        self.inner.readable(r)
    }
}

/// Похожий на текст участок: печатные ASCII подряд (≥7, с пунктуацией), кириллица в UTF-8 (≥3 буквы),
/// UTF-16LE из печатных ASCII или кириллицы (≥4 знака). Пороги выбраны так, чтобы указатели
/// (старшие два байта — нули), координаты и кватернионы не срабатывали. Возвращает начало участка.
fn find_text(b: &[u8]) -> Option<(usize, &'static str)> {
    let ascii = |c: u8| (0x20..0x7F).contains(&c);
    let mut run = 0;
    for (i, &c) in b.iter().enumerate() {
        run = if ascii(c) { run + 1 } else { 0 };
        if run >= 7 {
            return Some((i + 1 - run, "ASCII"));
        }
    }
    // UTF-8 кириллица: D0/D1 + 80…BF.
    let mut run = 0;
    let mut i = 0;
    while i + 1 < b.len() {
        if matches!(b[i], 0xD0 | 0xD1) && (0x80..0xC0).contains(&b[i + 1]) {
            run += 1;
            if run >= 3 {
                return Some((i + 2 - run * 2, "UTF-8"));
            }
            i += 2;
        } else {
            run = 0;
            i += 1;
        }
    }
    // UTF-16LE: печатный ASCII или кириллица U+0400…U+04FF.
    for start in 0..2 {
        let mut run = 0;
        let mut j = start;
        while j + 1 < b.len() {
            let u = u16::from_le_bytes([b[j], b[j + 1]]);
            if (0x20..0x7F).contains(&u) || (0x400..0x500).contains(&u) {
                run += 1;
                if run >= 4 {
                    return Some((j + 2 - run * 2, "UTF-16"));
                }
            } else {
                run = 0;
            }
            j += 2;
        }
    }
    None
}
fn hex_encode(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn hex_decode(s: &str) -> Result<Vec<u8>, String> {
    let b = s.as_bytes();
    if b.len() % 2 != 0 || !b.iter().all(|c| c.is_ascii_hexdigit()) {
        return Err("испорченная hex-строка в фикстуре".into());
    }
    let d = |c: u8| (c as char).to_digit(16).unwrap_or(0) as u8;
    Ok(b.chunks_exact(2).map(|p| d(p[0]) << 4 | d(p[1])).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_reads_only_what_is_there() {
        let mut s = SnapshotMem::new();
        s.put(0x1000, &[1, 2, 3, 4]);
        s.put(0x1004, &[5, 6]); // вплотную — склеивается
        let mut b = [0u8; 6];
        s.read(0x1000, &mut b).unwrap();
        assert_eq!(b, [1, 2, 3, 4, 5, 6]);
        assert_eq!(s.blob_count(), 1);
        assert_eq!(s.read_u8(0x1006), Err(MemError::Unmapped(0x1006)));
        assert!(s.read_u64(0xFFF).is_err());
        assert!(s.read_u64(u64::MAX - 2).is_err()); // переполнение адреса — не паника
        assert_eq!(s.read_vec(0, MAX_READ + 1), Err(MemError::TooLarge(MAX_READ + 1)));
    }

    #[test]
    fn snapshot_overwrite_and_json_roundtrip() {
        let mut s = SnapshotMem::new();
        s.add_region(0x1000, 0x100);
        s.put_u64(0x1000, 0x1122334455667788);
        s.put_u32(0x1002, 0xAABBCCDD);
        assert_eq!(s.read_u64(0x1000).unwrap(), 0x1122_AABB_CCDD_7788);
        let j = s.to_json().unwrap();
        let t = SnapshotMem::from_json(&j).unwrap();
        assert_eq!(t.read_u64(0x1000).unwrap(), 0x1122_AABB_CCDD_7788);
        assert_eq!(t.regions(), vec![Region { base: 0x1000, size: 0x100 }]);
    }

    #[test]
    fn fixture_with_text_is_refused() {
        let mut s = SnapshotMem::new();
        s.put(0x2000, b"\x01\x02PlayerOne\x00");
        assert!(s.to_json().is_err());
        let mut u = SnapshotMem::new();
        u.put(0x2000, &[b'N', 0, b'i', 0, b'c', 0, b'k', 0, b'n', 0, b'm', 0]);
        assert!(u.to_json().is_err());
        let mut ok = SnapshotMem::new();
        ok.put(0x2000, &[0x48, 0x8B, 0x05, 0x10, 0x00, 0x00]);
        assert!(ok.to_json().is_ok());
    }

    #[test]
    fn broken_fixture_is_error_not_panic() {
        let near_end = format!(r#"{{"regions":[],"blobs":[{{"addr":{},"bytes":"00112233"}}]}}"#, u64::MAX - 1);
        assert!(SnapshotMem::from_json(&near_end).is_err());
        assert!(SnapshotMem::from_json(r#"{"regions":[],"blobs":[{"addr":4096,"bytes":"zé"}]}"#).is_err());
        assert!(SnapshotMem::from_json(r#"{"regions":[],"blobs":[{"addr":4096,"bytes":"é0"}]}"#).is_err());
        assert!(SnapshotMem::from_json(r#"{"regions":[],"blobs":[{"addr":4096,"bytes":"0"}]}"#).is_err());
        assert!(SnapshotMem::from_json(r#"{"regions":[],"blobs":[{"addr":4096,"bytes":"+1"}]}"#).is_err());
        assert!(SnapshotMem::from_json("[1,2]").is_err());
        let mut s = SnapshotMem::new();
        assert!(s.try_put(u64::MAX - 1, &[1, 2, 3]).is_err());
        s.put(u64::MAX - 1, &[1, 2, 3]); // тестовый помощник тоже не паникует
        assert_eq!(s.blob_count(), 0);
    }

    #[test]
    fn text_filter_catches_names() {
        let refused = |bytes: &[u8]| {
            let mut s = SnapshotMem::new();
            s.put(0x2000, bytes);
            s.to_json().is_err()
        };
        assert!(refused("Иван".as_bytes())); // UTF-8 кириллица
        assert!(refused("xЖук".as_bytes()));
        let utf16: Vec<u8> = "Пётр".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        assert!(refused(&utf16));
        let utf16a: Vec<u8> = "[Bo.b]".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        assert!(refused(&utf16a));
        assert!(refused(b"\x00Mr.Bob(1)\x00"));
        // Числовые данные (указатели, координаты, кватернион) не считаются текстом.
        let mut nums = Vec::new();
        for p in [0x7FF6_1234_5678u64, 0x0000_01A2_B3C4_D5E6, 0x0000_0E50_4142_4344] {
            nums.extend_from_slice(&p.to_le_bytes());
        }
        for f in [0.0f32, 0.7071068, 0.0, 0.7071068, 1.0] {
            nums.extend_from_slice(&f.to_le_bytes());
        }
        assert!(!refused(&nums));
    }

    #[test]
    fn recording_takes_only_field_sized_reads() {
        let mut s = SnapshotMem::new();
        s.add_region(0x1000, 0x1000);
        s.put(0x1000, &vec![7u8; 0x1000]);
        let r = RecordingMem::new(s.clone());
        r.read_u64(0x1000).unwrap();
        let mut t = [0u8; RECORD_TRANSFORM];
        r.read(0x1100, &mut t).unwrap();
        assert!(r.into_snapshot().is_ok());
        // Большой кусок (как при скане) не записывается, а фикстура становится недействительной.
        let r = RecordingMem::new(s.clone());
        r.read_vec(0x1000, 0x800).unwrap();
        assert!(r.into_snapshot().is_err());
        // Скан идёт мимо записи — через inner().
        let r = RecordingMem::new(s);
        r.inner().read_vec(0x1000, 0x800).unwrap();
        r.read_u32(0x1010).unwrap();
        let snap = r.into_snapshot().unwrap();
        assert_eq!(snap.total_bytes(), 4);
    }

    #[test]
    fn fixture_keeps_only_regions_with_data() {
        let mut s = SnapshotMem::new();
        s.add_region(0x1000, 0x1000);
        for i in 0..100u64 {
            s.add_region(0x10_0000 + i * 0x1000, 0x1000);
        }
        s.put(0x1000, &[1; 16]);
        let r = RecordingMem::new(s);
        r.read_u32(0x1004).unwrap();
        assert_eq!(r.into_snapshot().unwrap().regions(), vec![Region { base: 0x1000, size: 0x1000 }]);
    }

    #[test]
    fn text_refusal_names_the_kind_not_the_text() {
        let mut s = SnapshotMem::new();
        s.put(0x2000, b"\x01PlayerOne\x00");
        let e = s.to_json().unwrap_err();
        assert!(e.contains("ASCII") && e.contains("0x2001") && !e.contains("Player"), "{e}");
    }

    #[test]
    fn recording_keeps_only_read_parts() {
        let mut s = SnapshotMem::new();
        s.add_region(0x1000, 0x1000);
        s.put(0x1000, &vec![7u8; 0x1000]);
        let r = RecordingMem::new(s);
        assert_eq!(r.read_u32(0x1010).unwrap(), 0x07070707);
        assert!(r.read_u32(0x5000).is_err());
        let snap = r.into_snapshot().unwrap();
        assert_eq!(snap.total_bytes(), 4);
        assert_eq!(snap.read_u32(0x1010).unwrap(), 0x07070707);
        assert!(snap.read_u8(0x1014).is_err());
        assert_eq!(snap.regions().len(), 1);
    }
}
