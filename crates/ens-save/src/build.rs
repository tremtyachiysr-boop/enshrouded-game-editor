//! Сборка файла из исходных байт и модели.

use crate::body;
use crate::codec::{Codec, FrameMode};
use crate::container;
use crate::error::{Result, SaveError};
use crate::model::{Block, SaveModel};
use std::borrow::Cow;

/// Собрать файл. Исходник разбирается заново и сравнивается с моделью блок за блоком:
/// неизменённый блок берётся сырыми байтами, изменённый проходит проверки формата
/// и собирается заново (тело, сжатие как у исходного, заголовок блока).
///
/// Без данных игры ([`crate::rules::NO_RULES`]): новые краски не пишутся — см. [`build_with_rules`].
pub fn build_with(original: &[u8], model: &SaveModel, codec: &dyn Codec) -> Result<Vec<u8>> {
    build_with_rules(original, model, codec, &crate::rules::NO_RULES)
}

/// Как [`build_with`], с проверками по данным игры `rules` (краски).
pub fn build_with_rules(original: &[u8], model: &SaveModel, codec: &dyn Codec, rules: &crate::rules::Rules) -> Result<Vec<u8>> {
    build_inner(original, model, codec, rules, true)
}

/// Сборка без проверок формата изменённых блоков — только для тестов: подделать «модовые»
/// значения (уровень предмета 150, ранг 15, повтор ключа) в копии сейва.
#[cfg(test)]
pub(crate) fn build_unchecked(original: &[u8], model: &SaveModel, codec: &dyn Codec) -> Result<Vec<u8>> {
    build_inner(original, model, codec, &crate::rules::NO_RULES, false)
}

fn build_inner(original: &[u8], model: &SaveModel, codec: &dyn Codec, rules: &crate::rules::Rules, check: bool) -> Result<Vec<u8>> {
    let layout = container::read(original)?;
    let base = crate::read_model(&layout, codec);

    let header = model.header.as_slice();
    if !container::same_fixed_header(header, layout.header) {
        return Err(SaveError::Model(format!(
            "заголовок файла: менять можно только счётчик и время (байты {}..{})",
            container::HEADER_FREE.start,
            container::HEADER_FREE.end
        )));
    }
    if model.blocks.len() != base.blocks.len() {
        return Err(SaveError::Model(format!(
            "в модели {} блоков, в исходном файле {}: добавлять и удалять блоки нельзя",
            model.blocks.len(),
            base.blocks.len()
        )));
    }

    let mut parts: Vec<(&str, Cow<[u8]>)> = Vec::with_capacity(base.blocks.len());
    for ((new, old), (_, raw)) in model.blocks.iter().zip(&base.blocks).zip(&layout.blocks) {
        if new.name != old.name {
            return Err(SaveError::Model(format!(
                "блок «{}» стоит на месте блока «{}»: порядок и имена блоков менять нельзя",
                new.name, old.name
            )));
        }
        if new.head != old.head || new.raw != old.raw {
            return Err(block_error(old, "поля head и raw только для чтения"));
        }
        if new.body == old.body {
            parts.push((&old.name, Cow::Borrowed(raw)));
        } else {
            let rebuilt = rebuild(new, old, raw, codec, rules, check)?;
            parts.push((&old.name, Cow::Owned(rebuilt)));
        }
    }

    // Исходное заполнение перед таблицей берётся, только если ни один блок не пересобран;
    // иначе — нули до границы 16 байт, как пишет игра.
    let untouched = parts.iter().all(|(_, p)| matches!(p, Cow::Borrowed(_)));
    let padding = untouched.then_some(layout.padding);
    let blocks: Vec<(&str, &[u8])> = parts.iter().map(|(n, p)| (*n, p.as_ref())).collect();
    container::write(header, &blocks, padding)
}

fn block_error(block: &Block, reason: impl Into<String>) -> SaveError {
    SaveError::Block {
        block: block.name.clone(),
        reason: reason.into(),
    }
}

fn rebuild(new: &Block, old: &Block, raw: &[u8], codec: &dyn Codec, rules: &crate::rules::Rules, check: bool) -> Result<Vec<u8>> {
    if check {
        body::validate(&new.body, &old.body, rules).map_err(|e| block_error(old, e))?;
    }
    let data = body::encode(&new.body).map_err(|e| block_error(old, e))?;
    // Собранное тело должно читаться обратно в ту же модель.
    match body::decode(&old.name, body::content_version(&raw[..body::HEAD_LEN]), &data) {
        Ok(back) if back == new.body => {}
        Ok(_) => {
            return Err(block_error(
                old,
                "собранный блок читается иначе, чем задано в модели",
            ))
        }
        Err(e) => return Err(block_error(old, format!("собранный блок не читается: {e}"))),
    }
    let (head, payload) = raw.split_at(body::HEAD_LEN);
    let mut out = head.to_vec();
    if body::packed_flag(head) == Some(true) {
        let frame = codec.compress(&data, FrameMode::of_frame(payload))?;
        // Сжатое тело должно распаковываться обратно в те же байты.
        match codec.decompress(&frame) {
            Ok(back) if back == data => {}
            Ok(_) => {
                return Err(block_error(
                    old,
                    "сжатое тело распаковывается в другие байты",
                ))
            }
            Err(e) => {
                return Err(block_error(
                    old,
                    format!("сжатое тело не распаковывается: {e}"),
                ))
            }
        }
        out.extend_from_slice(&frame);
    } else {
        out.extend_from_slice(&data);
    }
    Ok(out)
}
