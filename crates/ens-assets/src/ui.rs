//! Раскладка выгрузки текстур интерфейса и `manifest.json` (`форматы/текстуры.md`, раздел 4).

use std::collections::HashSet;

use ens_reflect::Value;

use crate::error::{AssetError, Result};
use crate::texture::{TextureDesc, TextureKind};

/// Текстура интерфейса: GUID ресурса текстом, часть и описание.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UiTexture {
    pub guid: String,
    pub part: u32,
    pub desc: TextureDesc,
}

/// Куда попадает текстура: файл (`ui/<имя>.png`) или причина, по которой файла нет.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum UiTarget {
    File(String),
    Error(String),
}

/// Запись текстуры в манифесте.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UiEntry {
    pub guid: String,
    pub name: String,
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub target: UiTarget,
}

/// Запись шрифта в манифесте.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FontEntry {
    pub bytes: u64,
    /// GUID ресурса `UiFontResource`.
    pub descriptor: String,
    pub file: String,
    pub index: u32,
}

/// Порядок манифеста: по тексту GUID; при равном GUID сохраняется порядок входа
/// (порядок таблицы ключей ресурсов).
pub fn sort_ui(textures: &mut [UiTexture]) {
    textures.sort_by(|a, b| a.guid.cmp(&b.guid));
}

/// Имя годится для файла: не пустое, без разделителей пути и знаков, запрещённых в Windows.
fn check_file_name(name: &str) -> Result<()> {
    let forbidden = |c: char| c.is_control() || "<>:\"/\\|?*".contains(c);
    if name.is_empty() || name.ends_with(['.', ' ']) || name.chars().any(forbidden) {
        return Err(AssetError::Names(format!("имя текстуры «{name}» не годится для файла")));
    }
    Ok(())
}

/// Раздаёт имена файлов текстурам, уже стоящим в порядке манифеста. Тёзка, пришедшая позже,
/// получает `_<первые 8 знаков GUID>`. Не двумерные текстуры и форматы без правила перевода
/// получают вместо файла текст ошибки.
pub fn plan_ui(textures: &[UiTexture]) -> Result<Vec<UiEntry>> {
    let mut used: HashSet<String> = HashSet::new();
    let mut folded: HashSet<String> = HashSet::new();
    let mut out = Vec::with_capacity(textures.len());
    for t in textures {
        let d = &t.desc;
        let target = if d.kind != TextureKind::Tex2D {
            UiTarget::Error(format!("unsupported texture type {}", d.kind.name()))
        } else if !d.pixel_format().is_ok_and(|f| f.can_decode()) {
            UiTarget::Error(format!("unsupported pixel format {}", d.format))
        } else {
            let mut name = d.name.clone();
            if used.contains(&name) {
                name = format!("{}_{}", d.name, t.guid.get(..8).unwrap_or(&t.guid));
            }
            check_file_name(&name)?;
            if !used.insert(name.clone()) {
                return Err(AssetError::Names(format!("имя файла «{name}» занято дважды (GUID {})", t.guid)));
            }
            if !folded.insert(name.to_lowercase()) {
                return Err(AssetError::Names(format!("имя файла «{name}» отличается от другого только регистром")));
            }
            UiTarget::File(format!("ui/{name}.png"))
        };
        out.push(UiEntry {
            guid: t.guid.clone(),
            name: d.name.clone(),
            format: d.format.clone(),
            width: d.width,
            height: d.height,
            target,
        });
    }
    Ok(out)
}

/// `manifest.json` как в эталоне: отступ 2 пробела, ключи по алфавиту, без перевода строки в конце.
pub fn manifest_json(fonts: &[FontEntry], textures: &[UiEntry]) -> Vec<u8> {
    let fonts = fonts
        .iter()
        .map(|f| {
            let mut o = Value::object();
            o.push("bytes", Value::UInt(f.bytes));
            o.push("descriptor", Value::str(&f.descriptor));
            o.push("file", Value::str(&f.file));
            o.push("index", Value::UInt(f.index as u64));
            o
        })
        .collect();
    let textures = textures
        .iter()
        .map(|t| {
            let mut o = Value::object();
            match &t.target {
                UiTarget::File(file) => o.push("file", Value::str(file)),
                UiTarget::Error(error) => o.push("error", Value::str(error)),
            }
            o.push("format", Value::str(&t.format));
            o.push("guid", Value::str(&t.guid));
            o.push("h", Value::UInt(t.height as u64));
            o.push("name", Value::str(&t.name));
            o.push("w", Value::UInt(t.width as u64));
            o
        })
        .collect();
    let mut doc = Value::object();
    doc.push("fonts", Value::Array(fonts));
    doc.push("textures", Value::Array(textures));
    let mut out = Vec::new();
    ens_reflect::write_json(&mut out, &doc).expect("запись в память не падает, дробных чисел нет");
    out
}
