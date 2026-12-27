//! ens-save: чтение и сборка файлов сохранений (`*.ksd`, контейнер SV2C).
//!
//! Граница без состояния:
//! - [`parse`] — байты файла -> модель без потерь;
//! - [`build`] — исходные байты + модель -> байты файла. Блок, который в модели не менялся,
//!   уходит в результат исходными байтами; изменённый собирается заново.
//!
//! Модель переводится в JSON и обратно ([`to_json`], [`from_json`]); куски сырых байт — base64.

mod body;
mod build;
pub mod bytes;
#[cfg(not(target_arch = "wasm32"))]
pub mod check;
pub mod codec;
mod container;
mod error;
pub mod fog;
#[cfg(all(feature = "io", not(target_arch = "wasm32")))]
pub mod io;
pub mod model;
pub mod rules;
pub mod world;
mod wire;

pub use bytes::Bytes;
#[cfg(any(feature = "native-zstd", feature = "pure-zstd"))]
pub use codec::DefaultCodec;
#[cfg(feature = "native-zstd")]
pub use codec::NativeZstd;
#[cfg(feature = "pure-zstd")]
pub use codec::PureZstd;
pub use codec::{Codec, FrameMode};
pub use error::{Result, SaveError};
pub use model::*;

pub use build::{build_with, build_with_rules};

/// Разобрать файл кодеком по умолчанию.
#[cfg(any(feature = "native-zstd", feature = "pure-zstd"))]
pub fn parse(bytes: &[u8]) -> Result<SaveModel> {
    parse_with(bytes, &DefaultCodec::default())
}

/// Собрать файл кодеком по умолчанию.
#[cfg(any(feature = "native-zstd", feature = "pure-zstd"))]
pub fn build(original: &[u8], model: &SaveModel) -> Result<Vec<u8>> {
    build_with(original, model, &DefaultCodec::default())
}

/// Разобрать файл. Ошибка — только если испорчен сам контейнер; блок, который не удалось
/// разобрать, остаётся [`Body::Opaque`].
pub fn parse_with(bytes: &[u8], codec: &dyn Codec) -> Result<SaveModel> {
    let layout = container::read(bytes)?;
    Ok(read_model(&layout, codec))
}

/// Почему блоки, для которых разбор есть, остались неразобранными: пары «имя, причина».
pub fn opaque_reasons(bytes: &[u8], codec: &dyn Codec) -> Result<Vec<(String, String)>> {
    let layout = container::read(bytes)?;
    Ok(layout
        .blocks
        .iter()
        .filter_map(|(name, raw)| {
            let why = match read_body(name, raw, codec) {
                Err(why) => why,
                // персонаж прочитан не полностью: остаток после навыков хранится как есть
                Ok(Body::Character(c)) => format!("прочитано не полностью: {}", c.frozen?.why),
                Ok(_) => return None,
            };
            Some((name.clone(), why))
        })
        .collect())
}

pub(crate) fn read_model(layout: &container::Layout, codec: &dyn Codec) -> SaveModel {
    let blocks = layout
        .blocks
        .iter()
        .map(|(name, raw)| Block {
            name: name.clone(),
            head: Bytes::from(&raw[..raw.len().min(body::HEAD_LEN)]),
            raw: Bytes::from(*raw),
            body: read_body(name, raw, codec).unwrap_or(Body::Opaque {}),
        })
        .collect();
    SaveFile {
        header: Bytes::from(layout.header),
        blocks,
    }
}

/// Тело блока без заголовка блока (распакованное, если сжато) — для чтения блоков,
/// которые модель не разбирает (туман войны, области баз, метаданные мира).
/// Берётся первый блок с именем `name`; `None` — такого блока нет или заголовок блока
/// не того вида, который описан.
pub fn payload_with(bytes: &[u8], name: &str, codec: &dyn Codec) -> Result<Option<Vec<u8>>> {
    let layout = container::read(bytes)?;
    let Some((_, raw)) = layout.blocks.iter().find(|(n, _)| n == name) else {
        return Ok(None);
    };
    if raw.len() < body::HEAD_LEN {
        return Ok(None);
    }
    let (head, data) = raw.split_at(body::HEAD_LEN);
    match body::packed_flag(head) {
        Some(true) => codec.decompress(data).map(Some),
        Some(false) => Ok(Some(data.to_vec())),
        None => Ok(None),
    }
}

/// [`payload_with`] кодеком по умолчанию.
#[cfg(any(feature = "native-zstd", feature = "pure-zstd"))]
pub fn payload(bytes: &[u8], name: &str) -> Result<Option<Vec<u8>>> {
    payload_with(bytes, name, &DefaultCodec::default())
}

/// `Ok(Opaque)` — для блока нет разбора; `Err` — разбор есть, но не сошёлся.
fn read_body(name: &str, raw: &[u8], codec: &dyn Codec) -> std::result::Result<Body, String> {
    if raw.len() < body::HEAD_LEN {
        return Ok(Body::Opaque {});
    }
    let (head, payload) = raw.split_at(body::HEAD_LEN);
    if !body::is_typed(name, head) {
        return Ok(Body::Opaque {});
    }
    let version = body::content_version(head);
    if body::packed_flag(head) == Some(true) {
        let data = codec.decompress(payload).map_err(|e| e.to_string())?;
        body::decode(name, version, &data)
    } else {
        body::decode(name, version, payload)
    }
}

/// Модель -> JSON.
pub fn to_json(model: &SaveModel) -> Result<String> {
    serde_json::to_string(model).map_err(|e| SaveError::Json(e.to_string()))
}

/// JSON -> модель.
pub fn from_json(json: &str) -> Result<SaveModel> {
    serde_json::from_str(json).map_err(|e| SaveError::Json(e.to_string()))
}

/// Сколько чего в модели.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub blocks: usize,
    pub typed_blocks: usize,
    pub opaque_blocks: usize,
    pub known_items: usize,
    pub unknown_items: usize,
}

pub fn stats(model: &SaveModel) -> Stats {
    let mut st = Stats::default();
    for block in &model.blocks {
        st.blocks += 1;
        match &block.body {
            Body::Opaque {} => st.opaque_blocks += 1,
            other => {
                st.typed_blocks += 1;
                if let Body::Character(ch) = other {
                    for item in ch.equipment.iter().chain(&ch.main).chain(&ch.extra) {
                        match item {
                            Item::Known(_) => st.known_items += 1,
                            Item::Unknown { .. } => st.unknown_items += 1,
                        }
                    }
                }
            }
        }
    }
    st
}
