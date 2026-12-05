//! Чтение и запись чисел little-endian.

pub(crate) type Parsed<T> = std::result::Result<T, String>;

pub(crate) struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Cursor { data, pos: 0 }
    }
    pub fn left(&self) -> usize {
        self.data.len() - self.pos
    }
    pub fn rest(&self) -> &'a [u8] {
        &self.data[self.pos..]
    }
    pub fn take(&mut self, n: usize) -> Parsed<&'a [u8]> {
        if n > self.left() {
            return Err(format!(
                "данные обрываются на смещении {} (нужно {} байт, есть {})",
                self.pos,
                n,
                self.left()
            ));
        }
        let out = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(out)
    }
    pub fn u8(&mut self) -> Parsed<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> Parsed<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    pub fn u32(&mut self) -> Parsed<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    /// Счётчик записей: `u32 n`; n записей по `unit` байт должны помещаться в остаток.
    pub fn count(&mut self, unit: usize) -> Parsed<usize> {
        let n = self.u32()? as usize;
        match n.checked_mul(unit) {
            Some(need) if need <= self.left() => Ok(n),
            _ => Err(format!("счётчик {n} не помещается в блок")),
        }
    }
    pub fn finish(self) -> Parsed<()> {
        if self.left() != 0 {
            return Err(format!("после разбора осталось {} байт", self.left()));
        }
        Ok(())
    }
}

pub(crate) fn get_u32(data: &[u8], pos: usize) -> u32 {
    u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]])
}

pub(crate) fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub(crate) fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// Длина списка как u32 для записи счётчика.
pub(crate) fn len_u32(n: usize, what: &str) -> Parsed<u32> {
    u32::try_from(n).map_err(|_| format!("{what}: слишком много записей ({n})"))
}
