// Разбор заголовков PE (x64): секции, таблица функций .pdata, SHA-256 файла, TimeDateStamp, SizeOfImage.
// Только чтение байтов; все смещения проверяются, мусорный файл даёт ошибку, а не панику.
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub rva: u32,
    pub virtual_size: u32,
    pub raw_offset: u32,
    pub raw_size: u32,
}

pub struct PeFile {
    pub bytes: Vec<u8>,
    pub image_base: u64,
    pub time_date_stamp: u32,
    pub size_of_image: u32,
    pub dll_characteristics: u16,
    pub sections: Vec<Section>,
    /// Каталог 3 (исключения, `.pdata`): rva и размер.
    pub exception_dir: (u32, u32),
}

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o.checked_add(2)?)?.try_into().ok()?))
}
fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o.checked_add(4)?)?.try_into().ok()?))
}
fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(o..o.checked_add(8)?)?.try_into().ok()?))
}

impl PeFile {
    pub fn parse(bytes: Vec<u8>) -> Result<PeFile, String> {
        let bad = |w: &str| format!("не PE x64: {w}");
        if bytes.get(0..2) != Some(b"MZ") {
            return Err(bad("нет MZ"));
        }
        let pe = u32_at(&bytes, 0x3C).ok_or_else(|| bad("короткий файл"))? as usize;
        if bytes.get(pe..pe + 4) != Some(b"PE\0\0") {
            return Err(bad("нет подписи PE"));
        }
        let fh = pe + 4;
        let nsec = u16_at(&bytes, fh + 2).ok_or_else(|| bad("заголовок"))? as usize;
        let time_date_stamp = u32_at(&bytes, fh + 4).ok_or_else(|| bad("заголовок"))?;
        let opt_size = u16_at(&bytes, fh + 16).ok_or_else(|| bad("заголовок"))? as usize;
        let opt = fh + 20;
        if u16_at(&bytes, opt) != Some(0x20B) {
            return Err(bad("не PE32+"));
        }
        let image_base = u64_at(&bytes, opt + 24).ok_or_else(|| bad("opt"))?;
        let size_of_image = u32_at(&bytes, opt + 56).ok_or_else(|| bad("opt"))?;
        let dll_characteristics = u16_at(&bytes, opt + 70).ok_or_else(|| bad("opt"))?;
        let ndirs = u32_at(&bytes, opt + 108).ok_or_else(|| bad("opt"))?;
        let exception_dir = if ndirs > 3 {
            (
                u32_at(&bytes, opt + 112 + 3 * 8).ok_or_else(|| bad("каталоги"))?,
                u32_at(&bytes, opt + 112 + 3 * 8 + 4).ok_or_else(|| bad("каталоги"))?,
            )
        } else {
            (0, 0)
        };
        if nsec > 96 {
            return Err(bad("слишком много секций"));
        }
        let mut sections = Vec::with_capacity(nsec);
        let mut s = opt + opt_size;
        for _ in 0..nsec {
            let raw = bytes.get(s..s + 40).ok_or_else(|| bad("таблица секций"))?;
            let name = String::from_utf8_lossy(&raw[..8]).trim_end_matches('\0').to_string();
            sections.push(Section {
                name,
                virtual_size: u32_at(raw, 8).unwrap_or(0),
                rva: u32_at(raw, 12).unwrap_or(0),
                raw_size: u32_at(raw, 16).unwrap_or(0),
                raw_offset: u32_at(raw, 20).unwrap_or(0),
            });
            s += 40;
        }
        Ok(PeFile { bytes, image_base, time_date_stamp, size_of_image, dll_characteristics, sections, exception_dir })
    }

    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == name)
    }

    /// Байты секции из файла (обрезано по концу файла).
    pub fn section_data(&self, s: &Section) -> &[u8] {
        let start = (s.raw_offset as usize).min(self.bytes.len());
        let end = start.saturating_add(s.raw_size as usize).min(self.bytes.len());
        &self.bytes[start..end]
    }

    /// Смещение в файле для RVA, если оно попадает в данные какой-то секции.
    pub fn rva_to_offset(&self, rva: u32) -> Option<usize> {
        self.sections.iter().find_map(|s| {
            let d = rva.checked_sub(s.rva)?;
            (d < s.raw_size).then(|| s.raw_offset as usize + d as usize)
        })
    }

    pub fn read_at_rva(&self, rva: u32, len: usize) -> Option<&[u8]> {
        let o = self.rva_to_offset(rva)?;
        self.bytes.get(o..o.checked_add(len)?)
    }

    /// Записи `.pdata`: (начало, конец) функций в RVA.
    pub fn functions(&self) -> Vec<(u32, u32)> {
        let (rva, size) = self.exception_dir;
        let Some(o) = self.rva_to_offset(rva) else { return Vec::new() };
        let n = (size / 12) as usize;
        (0..n)
            .filter_map(|i| Some((u32_at(&self.bytes, o + i * 12)?, u32_at(&self.bytes, o + i * 12 + 4)?)))
            .collect()
    }

    /// Функция из `.pdata`, в которую попадает RVA.
    pub fn function_containing(&self, rva: u32) -> Option<(u32, u32)> {
        let f = self.functions();
        let i = f.partition_point(|(b, _)| *b <= rva);
        let (b, e) = *f.get(i.checked_sub(1)?)?;
        (rva < e).then_some((b, e))
    }
}

/// SHA-256 байтов, строкой hex в нижнем регистре.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Минимальный PE32+ с одной секцией `.text` — для тестов без игры.
    pub fn tiny_pe(text: &[u8]) -> Vec<u8> {
        let mut b = vec![0u8; 0x400];
        b[0..2].copy_from_slice(b"MZ");
        b[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        let fh = 0x84;
        b[fh..fh + 2].copy_from_slice(&0x8664u16.to_le_bytes());
        b[fh + 2..fh + 4].copy_from_slice(&1u16.to_le_bytes());
        b[fh + 4..fh + 8].copy_from_slice(&1234u32.to_le_bytes());
        b[fh + 16..fh + 18].copy_from_slice(&0xF0u16.to_le_bytes());
        let opt = fh + 20;
        b[opt..opt + 2].copy_from_slice(&0x20Bu16.to_le_bytes());
        b[opt + 24..opt + 32].copy_from_slice(&0x1_4000_0000u64.to_le_bytes());
        b[opt + 56..opt + 60].copy_from_slice(&0x3000u32.to_le_bytes());
        b[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes());
        let s = opt + 0xF0;
        b[s..s + 5].copy_from_slice(b".text");
        b[s + 8..s + 12].copy_from_slice(&0x1000u32.to_le_bytes()); // vsize
        b[s + 12..s + 16].copy_from_slice(&0x1000u32.to_le_bytes()); // rva
        b[s + 16..s + 20].copy_from_slice(&(text.len() as u32).to_le_bytes());
        b[s + 20..s + 24].copy_from_slice(&0x400u32.to_le_bytes());
        b.extend_from_slice(text);
        b
    }

    #[test]
    fn parses_tiny_pe() {
        let pe = PeFile::parse(tiny_pe(&[0x90, 0xC3])).unwrap();
        assert_eq!(pe.time_date_stamp, 1234);
        assert_eq!(pe.size_of_image, 0x3000);
        assert_eq!(pe.image_base, 0x1_4000_0000);
        let t = pe.section(".text").unwrap();
        assert_eq!(pe.section_data(t), &[0x90, 0xC3]);
        assert_eq!(pe.rva_to_offset(0x1001), Some(0x401));
        assert_eq!(pe.rva_to_offset(0x1002), None);
        assert!(pe.functions().is_empty());
    }

    #[test]
    fn garbage_is_error_not_panic() {
        assert!(PeFile::parse(vec![]).is_err());
        assert!(PeFile::parse(b"MZ".to_vec()).is_err());
        let mut b = tiny_pe(&[]);
        b[0x3C..0x40].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        assert!(PeFile::parse(b).is_err());
        let mut c = tiny_pe(&[]);
        c.truncate(0x100);
        assert!(PeFile::parse(c).is_err());
    }

    #[test]
    fn sha256_known_value() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
