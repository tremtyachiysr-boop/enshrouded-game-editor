//! Мини-читатель PE64: секции и перевод адресов. Только чтение.

use crate::error::{ReflectError, Result};

#[derive(Clone, Debug)]
pub struct Section {
    pub name: String,
    pub rva: u32,
    pub virtual_size: u32,
    pub raw_offset: u32,
    pub raw_size: u32,
}

pub struct Pe<'a> {
    pub data: &'a [u8],
    pub image_base: u64,
    pub sections: Vec<Section>,
}

fn u16_at(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?))
}
fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
}
fn u64_at(d: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(d.get(o..o + 8)?.try_into().ok()?))
}

impl<'a> Pe<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self> {
        let bad = |s: &str| ReflectError::BadPe(s.to_string());
        if data.get(..2) != Some(b"MZ") {
            return Err(bad("нет подписи MZ"));
        }
        let pe = u32_at(data, 0x3C).ok_or_else(|| bad("файл обрезан"))? as usize;
        if data.get(pe..pe + 4) != Some(b"PE\0\0") {
            return Err(bad("нет подписи PE"));
        }
        let nsec = u16_at(data, pe + 6).ok_or_else(|| bad("файл обрезан"))? as usize;
        let opt_size = u16_at(data, pe + 20).ok_or_else(|| bad("файл обрезан"))? as usize;
        let opt = pe + 24;
        if u16_at(data, opt) != Some(0x20B) {
            return Err(bad("не PE32+ (64 бита)"));
        }
        let image_base = u64_at(data, opt + 24).ok_or_else(|| bad("файл обрезан"))?;
        let mut sections = Vec::with_capacity(nsec);
        let mut so = opt + opt_size;
        for _ in 0..nsec {
            let raw = data.get(so..so + 40).ok_or_else(|| bad("таблица секций обрезана"))?;
            let end = raw[..8].iter().position(|&b| b == 0).unwrap_or(8);
            sections.push(Section {
                name: String::from_utf8_lossy(&raw[..end]).into_owned(),
                virtual_size: u32_at(raw, 8).unwrap_or(0),
                rva: u32_at(raw, 12).unwrap_or(0),
                raw_size: u32_at(raw, 16).unwrap_or(0),
                raw_offset: u32_at(raw, 20).unwrap_or(0),
            });
            so += 40;
        }
        Ok(Pe { data, image_base, sections })
    }

    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == name)
    }

    /// Смещение в файле по виртуальному адресу; `None`, если адрес не в файловой части секции.
    pub fn va_to_offset(&self, va: u64) -> Option<usize> {
        let rva = va.checked_sub(self.image_base)?;
        for s in &self.sections {
            let start = s.rva as u64;
            let len = s.virtual_size.max(s.raw_size) as u64;
            if rva >= start && rva < start + len {
                let o = rva - start;
                return (o < s.raw_size as u64).then(|| s.raw_offset as usize + o as usize);
            }
        }
        None
    }

    pub fn offset_to_va(&self, off: usize) -> Option<u64> {
        let off = off as u64;
        self.sections.iter().find_map(|s| {
            let ro = s.raw_offset as u64;
            (off >= ro && off < ro + s.raw_size as u64).then(|| self.image_base + s.rva as u64 + off - ro)
        })
    }
}
