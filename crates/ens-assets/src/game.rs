//! Поиск текстур, шрифтов и строк в открытом архиве игры. Только чтение.

use ens_kfc::{fnv1a32, Archive, ContentKey, Reader, ResourceInfo};
use ens_reflect::{ResourceParser, TypeRegistry, Value};

use crate::error::{AssetError, Result};
use crate::texture::TextureDesc;
use crate::ui::{sort_ui, UiTexture};
use crate::{font, loca};

pub const UI_TEXTURE_TYPE: &str = "keen::UiTextureResource";
pub const UI_FONT_TYPE: &str = "keen::UiFontResource";
pub const LOCA_COLLECTION_TYPE: &str = "keen::LocaTagCollectionResource";

/// Ресурсы типа в порядке таблицы ключей архива.
fn resources_of<'a>(archive: &'a Archive, type_name: &str) -> Vec<&'a ResourceInfo> {
    let hash = fnv1a32(type_name.as_bytes());
    archive.resources().filter(|r| r.key.type_hash == hash).collect()
}

/// Разбирает ресурс по его типу; непрочитанные ненулевые байты — ошибка.
fn parse(parser: &mut ResourceParser<'_>, reader: &mut Reader<'_>, info: &ResourceInfo) -> Result<Value> {
    let blob = reader.read_resource_info(info)?;
    let parsed = parser.parse(info.key.type_hash, &blob)?;
    if !parsed.coverage.is_complete() {
        return Err(AssetError::Shape(format!("ресурс {} разобран не полностью", info.key)));
    }
    Ok(parsed.value)
}

/// Единственный ресурс типа (шрифты, строки).
fn single(archive: &Archive, reg: &TypeRegistry, type_name: &str) -> Result<(ResourceInfo, Value)> {
    let found = resources_of(archive, type_name);
    let [info] = found[..] else {
        return Err(AssetError::Missing(format!("ресурсов {type_name}: {}, а нужен ровно один", found.len())));
    };
    Ok((*info, parse(&mut ResourceParser::new(reg), &mut archive.reader(), info)?))
}

/// Все текстуры интерфейса в порядке манифеста (по тексту GUID, затем по таблице ключей).
pub fn ui_textures(archive: &Archive, reg: &TypeRegistry) -> Result<Vec<UiTexture>> {
    let infos = resources_of(archive, UI_TEXTURE_TYPE);
    // Читаем по порядку смещений (чанк распаковывается один раз), складываем по порядку таблицы.
    let mut by_offset: Vec<usize> = (0..infos.len()).collect();
    by_offset.sort_by_key(|&i| infos[i].offset);
    let mut parser = ResourceParser::new(reg);
    let mut reader = archive.reader();
    let mut slots: Vec<Option<UiTexture>> = vec![None; infos.len()];
    for i in by_offset {
        let info = infos[i];
        let value = parse(&mut parser, &mut reader, info)?;
        let desc = TextureDesc::from_ui(&value)
            .map_err(|e| AssetError::Shape(format!("ресурс {}: {e}", info.key)))?;
        slots[i] = Some(UiTexture { guid: info.key.guid.to_string(), part: info.key.part, desc });
    }
    let mut out: Vec<UiTexture> = slots.into_iter().map(|s| s.expect("все ячейки заполнены")).collect();
    sort_ui(&mut out);
    Ok(out)
}

/// Шрифты игры: GUID ресурса `UiFontResource` и ключи содержимого по порядку массива.
pub fn fonts(archive: &Archive, reg: &TypeRegistry) -> Result<(String, Vec<ContentKey>)> {
    let (info, value) = single(archive, reg, UI_FONT_TYPE)?;
    Ok((info.key.guid.to_string(), font::font_keys(&value)?))
}

/// Языки игры: имя и ключ блока строк, в порядке игры.
pub fn languages(archive: &Archive, reg: &TypeRegistry) -> Result<Vec<(String, ContentKey)>> {
    let (_, value) = single(archive, reg, LOCA_COLLECTION_TYPE)?;
    loca::languages(&value)
}

/// Байты содержимого по ключу; отсутствие записи — ошибка.
pub fn read_content(reader: &mut Reader<'_>, key: &ContentKey) -> Result<Vec<u8>> {
    reader.read_content(key)?.ok_or_else(|| AssetError::Missing(key.to_string()))
}
