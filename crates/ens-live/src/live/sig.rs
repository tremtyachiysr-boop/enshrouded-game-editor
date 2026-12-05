// Поиск байтов с пропусками (`48 8D ?? ?? ?? ?? 00`) и извлечение чисел из найденного кода:
// непосредственные значения и смещения (disp8/disp32), адрес по rip-относительному смещению.
// Только для теста по файлу exe и разбора профиля; в рабочем режиме из кода ничего не выводится.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern(pub Vec<Option<u8>>);

impl Pattern {
    pub fn parse(s: &str) -> Result<Pattern, String> {
        let v: Result<Vec<Option<u8>>, String> = s
            .split_whitespace()
            .map(|t| {
                if t == "??" || t == "?" {
                    Ok(None)
                } else {
                    u8::from_str_radix(t, 16).map(Some).map_err(|_| format!("плохой байт `{t}` в сигнатуре"))
                }
            })
            .collect();
        let v = v?;
        if v.iter().all(|x| x.is_none()) {
            return Err("сигнатура без единого известного байта".into());
        }
        Ok(Pattern(v))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Совпадает ли образец с `hay` начиная с `at`.
    pub fn matches_at(&self, hay: &[u8], at: usize) -> bool {
        match hay.get(at..at.saturating_add(self.0.len())) {
            Some(w) if w.len() == self.0.len() => self.0.iter().zip(w).all(|(p, b)| p.map_or(true, |p| p == *b)),
            _ => false,
        }
    }

    /// Все совпадения (начала) в `hay`. Ищем по самому длинному участку известных байтов.
    pub fn find_all(&self, hay: &[u8]) -> Vec<usize> {
        let (mut best_s, mut best_e) = (0, 0);
        let mut i = 0;
        while i < self.0.len() {
            if self.0[i].is_none() {
                i += 1;
                continue;
            }
            let s = i;
            while i < self.0.len() && self.0[i].is_some() {
                i += 1;
            }
            if i - s > best_e - best_s {
                best_s = s;
                best_e = i;
            }
        }
        let anchor: Vec<u8> = self.0[best_s..best_e].iter().map(|x| x.unwrap_or(0)).collect();
        let mut out = Vec::new();
        if anchor.is_empty() || hay.len() < self.0.len() {
            return out;
        }
        let first = anchor[0];
        let last_start = hay.len() - self.0.len() + best_s;
        let mut p = best_s;
        while p <= last_start {
            match hay[p..=last_start].iter().position(|&b| b == first) {
                None => break,
                Some(d) => {
                    let q = p + d;
                    if hay[q..].starts_with(&anchor) && self.matches_at(hay, q - best_s) {
                        out.push(q - best_s);
                    }
                    p = q + 1;
                }
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extract {
    U8,
    U32,
    /// rel32 в конце инструкции: цель = адрес поля + 4 + rel32. Возвращает RVA цели.
    Rip,
}

/// Число из кода по смещению `at` (RVA начала участка `base_rva`, байты участка `code`).
pub fn extract(code: &[u8], at: usize, how: Extract, base_rva: u32) -> Option<u64> {
    match how {
        Extract::U8 => code.get(at).map(|b| *b as u64),
        Extract::U32 => Some(u32::from_le_bytes(code.get(at..at + 4)?.try_into().ok()?) as u64),
        Extract::Rip => {
            let rel = i32::from_le_bytes(code.get(at..at + 4)?.try_into().ok()?);
            let next = (base_rva as i64) + at as i64 + 4;
            u32::try_from(next + rel as i64).ok().map(|v| v as u64)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_find() {
        let p = Pattern::parse("48 8D ?? 10").unwrap();
        let hay = [0x00, 0x48, 0x8D, 0x05, 0x10, 0x48, 0x8D, 0xFF, 0x10, 0x48, 0x8D];
        assert_eq!(p.find_all(&hay), vec![1, 5]);
        assert!(Pattern::parse("?? ??").is_err());
        assert!(Pattern::parse("4G").is_err());
        assert!(p.find_all(&[0x48]).is_empty());
        // Совпадение в самом конце.
        assert_eq!(Pattern::parse("8D").unwrap().find_all(&hay), vec![2, 6, 10]);
    }

    #[test]
    fn wildcard_prefix() {
        let p = Pattern::parse("?? ?? C3").unwrap();
        assert_eq!(p.find_all(&[0xC3, 0x01, 0x02, 0xC3]), vec![1]);
    }

    #[test]
    fn extract_numbers() {
        let code = [0x48, 0x8D, 0x05, 0x10, 0x00, 0x00, 0x00, 0xBA, 0xC0, 0xD3, 0x5F, 0x01];
        assert_eq!(extract(&code, 8, Extract::U32, 0x1000), Some(0x15FD3C0));
        assert_eq!(extract(&code, 3, Extract::U8, 0x1000), Some(0x10));
        // lea rax,[rip+0x10] по RVA 0x1000: поле на 0x1003, конец 0x1007, цель 0x1017.
        assert_eq!(extract(&code, 3, Extract::Rip, 0x1000), Some(0x1017));
        assert_eq!(extract(&code, 10, Extract::U32, 0), None);
    }
}
