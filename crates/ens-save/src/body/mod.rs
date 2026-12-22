//! Разбор и запись тел блоков.

mod character;
mod chardata;
mod knowledge;
mod voice;

pub(crate) use character::{check_item, read_item, write_known};

use crate::model::Body;
use crate::wire::{get_u32, Parsed};

/// Заголовок блока: `S2BH`, u32 версия формата, u8 тип, u8 признак сжатия, u32 версия содержимого.
pub(crate) const HEAD_LEN: usize = 14;
pub(crate) const HEAD_MAGIC: &[u8; 4] = b"S2BH";
pub(crate) const HEAD_FORMAT: u32 = 2;

/// Блоки с типизированным разбором: имя, тип, версия содержимого.
const TYPED: [(&str, u8, u32); 7] = [
    ("character_data", 10, chardata::V3),
    // патч 27063612
    ("character_data", 10, chardata::V4),
    ("player_character", 9, character::V5),
    // патч 27063612
    ("player_character", 9, character::V6),
    ("voiceover", 20, 1),
    ("player_knowledge", 15, 100),
    // знания мира: то же устройство, что у знаний игрока
    ("world_knowledge", 6, 100),
];

/// Сжато ли тело. `None` — заголовок блока не того вида, который описан.
pub(crate) fn packed_flag(head: &[u8]) -> Option<bool> {
    if head.len() != HEAD_LEN || &head[..4] != HEAD_MAGIC || get_u32(head, 4) != HEAD_FORMAT {
        return None;
    }
    match head[9] {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// Есть ли для блока типизированный разбор (по имени, типу и версии содержимого).
pub(crate) fn is_typed(name: &str, head: &[u8]) -> bool {
    packed_flag(head).is_some()
        && TYPED
            .iter()
            .any(|&(n, kind, version)| n == name && head[8] == kind && get_u32(head, 10) == version)
}

/// Версия содержимого из заголовка блока. Вызывать только при `is_typed`.
pub(crate) fn content_version(head: &[u8]) -> u32 {
    get_u32(head, 10)
}

/// Разобрать распакованное тело. Вызывать только при `is_typed`;
/// `version` — версия содержимого из заголовка блока.
pub(crate) fn decode(name: &str, version: u32, data: &[u8]) -> Parsed<Body> {
    let body = match name {
        "character_data" => Body::CharacterData(chardata::decode(data, version)?),
        "player_character" => Body::Character(character::decode(data, version)?),
        "voiceover" => Body::Voiceover(voice::decode(data)?),
        "player_knowledge" => Body::Knowledge(knowledge::decode(data, knowledge::PLAYER_VERSION)?),
        "world_knowledge" => Body::Knowledge(knowledge::decode(data, knowledge::WORLD_VERSION)?),
        _ => return Err("для блока нет разбора".into()),
    };
    // Разбор считается удачным, только если запись даёт те же байты.
    if encode(&body)? != data {
        return Err("обратная запись не совпала с исходными байтами".into());
    }
    Ok(body)
}

pub(crate) fn encode(body: &Body) -> Parsed<Vec<u8>> {
    match body {
        Body::Opaque {} => Err("неразобранный блок собрать нельзя".into()),
        Body::Character(b) => character::encode(b),
        Body::Knowledge(b) => knowledge::encode(b),
        Body::CharacterData(b) => chardata::encode(b),
        Body::Voiceover(b) => voice::encode(b),
    }
}

/// Проверки формата для изменённого тела; `orig` — тело того же блока из исходного файла.
pub(crate) fn validate(body: &Body, orig: &Body, rules: &crate::rules::Rules) -> Parsed<()> {
    match (body, orig) {
        (Body::Character(b), Body::Character(o)) => character::validate(b, o, rules),
        (Body::Knowledge(b), Body::Knowledge(o)) => knowledge::validate(b, o),
        (Body::CharacterData(b), Body::CharacterData(o)) => chardata::validate(b, o),
        (Body::Voiceover(b), Body::Voiceover(o)) => voice::validate(b, o),
        (Body::Opaque {}, _) | (_, Body::Opaque {}) => {
            Err("блок не разобран, менять его нельзя".into())
        }
        _ => Err("вид тела блока не совпадает с исходным".into()),
    }
}
