//! Блок `character_data` (тип 10, версии 3 и 4).
//!
//! Версия 4 (патч 27063612) — та же раскладка и один байт после завершающего числа.

use crate::bytes::Bytes;
use crate::model::CharacterData;
use crate::wire::{len_u32, put_u32, Cursor, Parsed};

const GUID_LEN: usize = 16;
const RESERVED_LEN: usize = 24;
/// Секция бита 0 — список меток: `u32` число меток, затем у каждой метки 29 байт,
/// байт длины названия и само название (UTF-8). Байты секции хранятся как есть.
const PLACE_COUNT: usize = 4;
/// Длина метки до байта длины названия.
const MARK_FIXED: usize = 29;
const MASK_KNOWN: u8 = 0x0F;

pub(crate) const V3: u32 = 3;
pub(crate) const V4: u32 = 4;

/// Сколько байт идёт после завершающего числа.
fn extra_len(version: u32) -> Parsed<usize> {
    match version {
        V3 => Ok(0),
        V4 => Ok(1),
        _ => Err(format!("версия содержимого {version} не описана")),
    }
}

pub(crate) fn decode(data: &[u8], version: u32) -> Parsed<CharacterData> {
    let extra_len = extra_len(version)?;
    let mut c = Cursor::new(data);
    let variant = c.u8()?;
    let k1 = c.u32()?;
    let name_len = c.count(1)?;
    let name = std::str::from_utf8(c.take(name_len)?)
        .map_err(|_| "имя персонажа — не UTF-8".to_string())?
        .to_string();
    let guid = Bytes::from(c.take(GUID_LEN)?);
    let reserved = Bytes::from(c.take(RESERVED_LEN)?);
    let time = c.u32()?;
    let flag_a = c.u32()?;
    let flag_b = c.u8()?;
    let mask = c.u8()?;
    if mask & !MASK_KNOWN != 0 {
        return Err(format!("неизвестные биты маски секций 0x{mask:02X}"));
    }
    let place = if mask & 1 != 0 {
        let len = place_len(c.rest())?;
        Some(Bytes::from(c.take(len)?))
    } else {
        None
    };
    let mut lists: [Option<Vec<u32>>; 3] = [None, None, None];
    for (i, list) in lists.iter_mut().enumerate() {
        if mask & (2 << i) != 0 {
            let n = c.count(4)?;
            let mut ids = Vec::with_capacity(n);
            for _ in 0..n {
                ids.push(c.u32()?);
            }
            *list = Some(ids);
        }
    }
    let last = c.u32()?;
    // Байты после завершающего числа хранятся как есть и не меняются. Их может стать больше
    // известного (игра дописала поле, не сменив версию блока): имя и остальное читаются всё равно.
    if c.rest().len() < extra_len {
        c.take(extra_len)?;
    }
    let extra = Bytes::from(c.rest());
    let [list1, list2, list3] = lists;
    Ok(CharacterData {
        variant,
        k1,
        name,
        guid,
        reserved,
        time,
        flag_a,
        flag_b,
        place,
        list1,
        list2,
        list3,
        last,
        extra,
    })
}

/// Длина секции меток в начале `data`; секция не помещается — ошибка.
fn place_len(data: &[u8]) -> Parsed<usize> {
    let head = data.get(..PLACE_COUNT).ok_or("секция места обрывается")?;
    let count = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
    let mut at = PLACE_COUNT;
    for _ in 0..count {
        let text_len = *data.get(at + MARK_FIXED).ok_or("секция места обрывается")? as usize;
        at += MARK_FIXED + 1 + text_len;
        if at > data.len() {
            return Err("секция места обрывается".into());
        }
    }
    Ok(at)
}

pub(crate) fn encode(cd: &CharacterData) -> Parsed<Vec<u8>> {
    let mut out = Vec::with_capacity(128);
    out.push(cd.variant);
    put_u32(&mut out, cd.k1);
    put_u32(&mut out, len_u32(cd.name.len(), "имя")?);
    out.extend_from_slice(cd.name.as_bytes());
    out.extend_from_slice(cd.guid.as_slice());
    out.extend_from_slice(cd.reserved.as_slice());
    put_u32(&mut out, cd.time);
    put_u32(&mut out, cd.flag_a);
    out.push(cd.flag_b);
    let lists = [&cd.list1, &cd.list2, &cd.list3];
    let mut mask = u8::from(cd.place.is_some());
    for (i, list) in lists.iter().enumerate() {
        if list.is_some() {
            mask |= 2 << i;
        }
    }
    out.push(mask);
    if let Some(place) = &cd.place {
        out.extend_from_slice(place.as_slice());
    }
    for ids in lists.into_iter().flatten() {
        put_u32(&mut out, len_u32(ids.len(), "список id")?);
        for &id in ids {
            put_u32(&mut out, id);
        }
    }
    put_u32(&mut out, cd.last);
    out.extend_from_slice(cd.extra.as_slice());
    Ok(out)
}

/// Предел длины имени в байтах. Описание формата предела не даёт (длина — u32);
/// в известных файлах имя не длиннее 18 байт, предел взят с запасом.
const NAME_MAX: usize = 64;

pub(crate) fn validate(cd: &CharacterData, orig: &CharacterData) -> Parsed<()> {
    if cd.guid != orig.guid {
        return Err("GUID персонажа менять нельзя".into());
    }
    if cd.reserved != orig.reserved {
        return Err("поле reserved менять нельзя".into());
    }
    if cd.extra != orig.extra {
        return Err("байты после завершающего числа менять нельзя".into());
    }
    if cd.place != orig.place {
        return Err("секция места: менять, добавлять и убирать нельзя".into());
    }
    let lists = [
        (&cd.list1, &orig.list1),
        (&cd.list2, &orig.list2),
        (&cd.list3, &orig.list3),
    ];
    for (i, (new, old)) in lists.into_iter().enumerate() {
        if new.is_some() != old.is_some() {
            return Err(format!(
                "список {}: добавлять и убирать списки нельзя",
                i + 1
            ));
        }
    }
    if cd.name != orig.name && (cd.name.is_empty() || cd.name.len() > NAME_MAX) {
        return Err(format!(
            "имя: длина {} байт, допустимо от 1 до {NAME_MAX}",
            cd.name.len()
        ));
    }
    if cd.guid.len() != GUID_LEN {
        return Err(format!(
            "GUID: нужно {GUID_LEN} байт, получено {}",
            cd.guid.len()
        ));
    }
    if cd.reserved.len() != RESERVED_LEN {
        return Err(format!(
            "поле reserved: нужно {RESERVED_LEN} байт, получено {}",
            cd.reserved.len()
        ));
    }
    if let Some(place) = &cd.place {
        let p = place.as_slice();
        if place_len(p).ok() != Some(p.len()) {
            return Err("секция места: длина не совпадает с числом меток и длинами названий".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(d: &mut Vec<u8>, text: &str) {
        d.extend_from_slice(&[0, 0, 0x80, 0x06, 0x97, 0x20]);
        d.extend_from_slice(&[0; 12]);
        d.extend_from_slice(&[0xE0, 0x9C, 0x22, 0x08, 0, 0, 3, 0x2D, 0xD0, 0x2F, 0xFE]);
        d.push(text.len() as u8);
        d.extend_from_slice(text.as_bytes());
    }

    /// Блок версии 4 с `marks` метками карты (у игрока две свои метки — 19.12.2026).
    fn body(marks: &[&str]) -> Vec<u8> {
        let mut d = vec![0u8];
        d.extend_from_slice(&0xB640_7B93u32.to_le_bytes());
        d.extend_from_slice(&4u32.to_le_bytes());
        d.extend_from_slice(b"Hero");
        d.extend_from_slice(&[7; GUID_LEN]);
        d.extend_from_slice(&[0; RESERVED_LEN]);
        d.extend_from_slice(&123u32.to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes());
        d.push(0);
        d.push(0x0F);
        d.extend_from_slice(&(marks.len() as u32).to_le_bytes());
        for m in marks {
            mark(&mut d, m);
        }
        for ids in [&[11u32, 12][..], &[21], &[]] {
            d.extend_from_slice(&(ids.len() as u32).to_le_bytes());
            for id in ids {
                d.extend_from_slice(&id.to_le_bytes());
            }
        }
        d.extend_from_slice(&5u32.to_le_bytes());
        d.push(0);
        d
    }

    #[test]
    fn reads_any_number_of_map_marks_and_writes_same_bytes() {
        for marks in [&[][..], &["Озеро/Кремний"], &["Пользовательский маркер", "Пользовательский маркер"]] {
            let data = body(marks);
            let cd = decode(&data, V4).unwrap();
            assert_eq!(cd.name, "Hero");
            assert_eq!(cd.list1, Some(vec![11, 12]));
            assert_eq!(cd.list2, Some(vec![21]));
            assert_eq!(cd.last, 5);
            assert_eq!(encode(&cd).unwrap(), data);
            validate(&cd, &cd).unwrap();
        }
    }

    #[test]
    fn cut_marks_section_is_an_error() {
        let data = body(&["Пользовательский маркер", "Пользовательский маркер"]);
        let cut_at = data.len() - 60;
        assert!(decode(&data[..cut_at], V4).is_err());
    }
}
