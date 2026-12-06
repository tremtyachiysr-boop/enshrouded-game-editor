//! Блок `character_data` (тип 10, версии 3 и 4).
//!
//! Версия 4 (патч 27063612) — та же раскладка и один байт после завершающего числа.

use crate::bytes::Bytes;
use crate::model::CharacterData;
use crate::wire::{len_u32, put_u32, Cursor, Parsed};

const GUID_LEN: usize = 16;
const RESERVED_LEN: usize = 24;
/// Длина секции бита 0 до байта длины строки.
const PLACE_FIXED: usize = 33;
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
        let rest = c.rest();
        let text_len = *rest.get(PLACE_FIXED).ok_or("секция места обрывается")? as usize;
        Some(Bytes::from(c.take(PLACE_FIXED + 1 + text_len)?))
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
        if p.len() <= PLACE_FIXED || p.len() != PLACE_FIXED + 1 + p[PLACE_FIXED] as usize {
            return Err("секция места: длина не совпадает с байтом длины строки".into());
        }
    }
    Ok(())
}
