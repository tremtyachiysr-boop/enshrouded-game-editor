//! Туман войны персонажа (блок `fogofwar` в `character*.ksd`): «Открыть всю карту».
//!
//! Тело блока (после распаковки) — заголовок [`HEADER`] байт и карта [`SIDE`]×[`SIDE`] байт:
//! 0 — закрыто, 255 — открыто (так читает карта программы, `src/core/save/map-save.ts`).
//! [`reveal`] ставит 255 во всю карту; заголовок тела, заголовок блока, вид кадра zstd и все
//! остальные блоки файла остаются как были (проверка — [`crate::world::verify_patched`]).
use crate::world::{repack, unpack, verify_patched};
use crate::{container, Codec, Result, SaveError};
use std::collections::HashMap;

/// Имя блока тумана войны.
pub const BLOCK: &str = "fogofwar";
/// Заголовок тела блока (байт), перед картой.
pub const HEADER: usize = 13;
/// Сторона карты тумана.
pub const SIDE: usize = 1280;
/// «Открыто».
pub const OPEN: u8 = 255;

fn err(reason: &str) -> SaveError {
    SaveError::Block { block: BLOCK.into(), reason: reason.into() }
}

/// Тело блока тумана из файла: номер блока, сырые байты блока, распакованное тело.
fn find<'a>(layout: &container::Layout<'a>, codec: &dyn Codec) -> Result<(usize, &'a [u8], Vec<u8>)> {
    let mut hits = layout.blocks.iter().enumerate().filter(|(_, (n, _))| n == BLOCK);
    let (i, (_, raw)) = hits.next().ok_or_else(|| err("блока нет в файле"))?;
    if hits.next().is_some() {
        return Err(err("блок встречается в файле больше одного раза"));
    }
    let head = raw.get(..crate::body::HEAD_LEN).ok_or_else(|| err("блок короче заголовка"))?;
    if crate::body::packed_flag(head).is_none() {
        return Err(err("заголовок блока не того вида, который описан"));
    }
    let body = unpack(raw, codec)?;
    if body.len() != HEADER + SIDE * SIDE {
        return Err(err("размер тела не тот, что описан"));
    }
    Ok((i, raw, body))
}

/// Карта тумана файла (без заголовка тела): `SIDE`×`SIDE` байт.
pub fn read(file: &[u8], codec: &dyn Codec) -> Result<Vec<u8>> {
    let layout = container::read(file)?;
    let (_, _, body) = find(&layout, codec)?;
    Ok(body[HEADER..].to_vec())
}

/// Открыть туман войны целиком. Уже открыт везде — возвращаются те же байты файла.
pub fn reveal(file: &[u8], codec: &dyn Codec) -> Result<Vec<u8>> {
    let layout = container::read(file)?;
    let (i, raw, body) = find(&layout, codec)?;
    if body[HEADER..].iter().all(|&b| b == OPEN) {
        return Ok(file.to_vec());
    }
    let mut open = body;
    open[HEADER..].fill(OPEN);
    let new_raw = repack(raw, &open, codec, BLOCK)?;
    let blocks: Vec<(&str, &[u8])> = layout
        .blocks
        .iter()
        .enumerate()
        .map(|(k, (n, r))| (n.as_str(), if k == i { new_raw.as_slice() } else { *r }))
        .collect();
    let built = container::write(layout.header, &blocks, None)?;
    verify_patched(file, &built, &HashMap::from([(i, open)]), codec)?;
    Ok(built)
}
