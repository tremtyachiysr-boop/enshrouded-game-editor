//! Текстуры: описание, раскладка уровней в содержимом и декодирование в RGBA
//! (`форматы/текстуры.md`, разделы 1–3).

use std::ops::Range;

use ens_kfc::ContentKey;
use ens_reflect::Value;

use crate::error::{AssetError, Result};
use crate::value::{boolean, content_key, get, text, uint32};

/// Вид текстуры (`keen::TextureType`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TextureKind {
    Tex1D,
    Tex2D,
    Tex3D,
    Cube,
    Array1D,
    Array2D,
    ArrayCube,
}

const KINDS: [(TextureKind, &str); 7] = [
    (TextureKind::Tex1D, "Texture1D"),
    (TextureKind::Tex2D, "Texture2D"),
    (TextureKind::Tex3D, "Texture3D"),
    (TextureKind::Cube, "Cube"),
    (TextureKind::Array1D, "Array1D"),
    (TextureKind::Array2D, "Array2D"),
    (TextureKind::ArrayCube, "ArrayCube"),
];

impl TextureKind {
    pub fn from_name(name: &str) -> Option<Self> {
        KINDS.iter().find(|(_, n)| *n == name).map(|(k, _)| *k)
    }

    /// Имя, как в игре.
    pub fn name(self) -> &'static str {
        KINDS.iter().find(|(k, _)| *k == self).map(|(_, n)| *n).expect("вид есть в таблице")
    }
}

/// Форматы пикселей (`keen::PixelFormat`), у которых известен размер уровня.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PixelFormat {
    R8Unorm,
    Rgba8Unorm,
    Rgba8Srgb,
    R16Unorm,
    R16Sfloat,
    Rgba16Sfloat,
    Bc1RgbUnorm,
    Bc1RgbSrgb,
    Bc1RgbaUnorm,
    Bc1RgbaSrgb,
    Bc2Unorm,
    Bc2Srgb,
    Bc3Unorm,
    Bc3Srgb,
    Bc4Unorm,
    Bc4Snorm,
    Bc5Unorm,
    Bc5Snorm,
    Bc6hUfloat,
    Bc6hSfloat,
    Bc7Unorm,
    Bc7Srgb,
}

/// Единица хранения: пиксель или блок 4×4, размер в байтах.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Unit {
    Pixel(u64),
    Block(u64),
}

use PixelFormat as F;

const FORMATS: [(PixelFormat, &str, Unit); 22] = [
    (F::R8Unorm, "R8_unorm", Unit::Pixel(1)),
    (F::Rgba8Unorm, "R8G8B8A8_unorm", Unit::Pixel(4)),
    (F::Rgba8Srgb, "R8G8B8A8_srgb", Unit::Pixel(4)),
    (F::R16Unorm, "R16_unorm", Unit::Pixel(2)),
    (F::R16Sfloat, "R16_sfloat", Unit::Pixel(2)),
    (F::Rgba16Sfloat, "R16G16B16A16_sfloat", Unit::Pixel(8)),
    (F::Bc1RgbUnorm, "BC1_RGB_unorm_block", Unit::Block(8)),
    (F::Bc1RgbSrgb, "BC1_RGB_srgb_block", Unit::Block(8)),
    (F::Bc1RgbaUnorm, "BC1_RGBA_unorm_block", Unit::Block(8)),
    (F::Bc1RgbaSrgb, "BC1_RGBA_srgb_block", Unit::Block(8)),
    (F::Bc2Unorm, "BC2_unorm_block", Unit::Block(16)),
    (F::Bc2Srgb, "BC2_srgb_block", Unit::Block(16)),
    (F::Bc3Unorm, "BC3_unorm_block", Unit::Block(16)),
    (F::Bc3Srgb, "BC3_srgb_block", Unit::Block(16)),
    (F::Bc4Unorm, "BC4_unorm_block", Unit::Block(8)),
    (F::Bc4Snorm, "BC4_snorm_block", Unit::Block(8)),
    (F::Bc5Unorm, "BC5_unorm_block", Unit::Block(16)),
    (F::Bc5Snorm, "BC5_snorm_block", Unit::Block(16)),
    (F::Bc6hUfloat, "BC6H_ufloat_block", Unit::Block(16)),
    (F::Bc6hSfloat, "BC6H_sfloat_block", Unit::Block(16)),
    (F::Bc7Unorm, "BC7_unorm_block", Unit::Block(16)),
    (F::Bc7Srgb, "BC7_srgb_block", Unit::Block(16)),
];

impl PixelFormat {
    pub fn from_name(name: &str) -> Option<Self> {
        FORMATS.iter().find(|(_, n, _)| *n == name).map(|(f, _, _)| *f)
    }

    /// Имя, как в игре.
    pub fn name(self) -> &'static str {
        FORMATS.iter().find(|(f, _, _)| *f == self).map(|(_, n, _)| *n).expect("формат есть в таблице")
    }

    fn unit(self) -> Unit {
        FORMATS.iter().find(|(f, _, _)| *f == self).map(|(_, _, u)| *u).expect("формат есть в таблице")
    }

    /// Есть ли правило перевода в RGBA 8 бит (таблица раздела 3 описания).
    pub fn can_decode(self) -> bool {
        matches!(
            self,
            F::R8Unorm
                | F::Rgba8Unorm
                | F::Rgba8Srgb
                | F::R16Unorm
                | F::Bc1RgbUnorm
                | F::Bc1RgbSrgb
                | F::Bc1RgbaUnorm
                | F::Bc1RgbaSrgb
                | F::Bc4Unorm
                | F::Bc5Unorm
                | F::Bc7Unorm
                | F::Bc7Srgb
        )
    }
}

/// Описание текстуры из любого из трёх видов ресурса.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TextureDesc {
    pub name: String,
    pub kind: TextureKind,
    /// Имя формата, как в игре (может быть и неподдержанным — тогда чтение откажет).
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub layers: u32,
    pub levels: u32,
    pub tiled: bool,
    /// Каналы идут как есть (`channelMapping` — везде `Identity`).
    pub identity_mapping: bool,
    pub content: ContentKey,
}

fn kind_of(v: &Value, name: &str) -> Result<TextureKind> {
    let t = text(v, "type")?;
    TextureKind::from_name(t).ok_or_else(|| AssetError::Texture { name: name.into(), what: format!("неизвестный вид «{t}»") })
}

impl TextureDesc {
    /// Из `keen::UiTextureResource`.
    pub fn from_ui(v: &Value) -> Result<Self> {
        let name = text(v, "debugName")?.to_string();
        let size = get(v, "size")?;
        Ok(TextureDesc {
            kind: kind_of(v, &name)?,
            format: text(v, "format")?.to_string(),
            width: uint32(size, "x")?,
            height: uint32(size, "y")?,
            depth: 1,
            layers: 1,
            levels: uint32(v, "levelCount")?,
            tiled: boolean(v, "isTiled")?,
            identity_mapping: true,
            content: content_key(get(v, "data")?)?,
            name,
        })
    }

    /// Из `keen::RenderTextureResource`.
    pub fn from_render(v: &Value) -> Result<Self> {
        let name = text(v, "debugName")?.to_string();
        let mapping = get(v, "channelMapping")?;
        let mut identity = true;
        for axis in ["x", "y", "z", "w"] {
            identity &= text(mapping, axis)? == "Identity";
        }
        Ok(TextureDesc {
            kind: kind_of(v, &name)?,
            format: text(v, "format")?.to_string(),
            width: uint32(v, "width")?,
            height: uint32(v, "height")?,
            depth: uint32(v, "depth")?,
            layers: uint32(v, "layerCount")?,
            levels: uint32(v, "levelCount")?,
            tiled: boolean(v, "isTiled")?,
            identity_mapping: identity,
            content: content_key(get(v, "content")?)?,
            name,
        })
    }

    /// Из встроенной `keen::RenderStreamedTexture` (всегда двумерная, один слой).
    pub fn from_streamed(v: &Value) -> Result<Self> {
        Ok(TextureDesc {
            name: text(v, "debugName")?.to_string(),
            kind: TextureKind::Tex2D,
            format: text(v, "format")?.to_string(),
            width: uint32(v, "width")?,
            height: uint32(v, "height")?,
            depth: 1,
            layers: 1,
            levels: uint32(v, "levelCount")?,
            tiled: false,
            identity_mapping: true,
            content: content_key(get(v, "content")?)?,
        })
    }

    fn fail<T>(&self, what: impl Into<String>) -> Result<T> {
        Err(AssetError::Texture { name: self.name.clone(), what: what.into() })
    }

    /// Формат пикселей; неизвестный — ошибка с именем текстуры.
    pub fn pixel_format(&self) -> Result<PixelFormat> {
        match PixelFormat::from_name(&self.format) {
            Some(f) => Ok(f),
            None => self.fail(format!("формат пикселей {} не поддерживается", self.format)),
        }
    }

    /// Ширина, высота и глубина уровня: каждый размер делится пополам, но не меньше 1.
    pub fn level_dims(&self, level: u32) -> (u32, u32, u32) {
        let half = |x: u32| x.checked_shr(level).unwrap_or(0).max(1);
        (half(self.width), half(self.height), if self.kind == TextureKind::Tex3D { half(self.depth) } else { self.depth.max(1) })
    }

    /// Размер всего содержимого по формуле: уровни подряд × слои × 6 граней у куба.
    pub fn expected_content_size(&self) -> Result<u64> {
        let format = self.pixel_format()?;
        let mut sum = 0u64;
        for level in 0..self.levels {
            let (w, h, d) = self.level_dims(level);
            sum = sum.checked_add(level_size(format, w, h, d)).ok_or(()).or_else(|_| self.fail("размер не помещается в 64 бита"))?;
        }
        let faces = if matches!(self.kind, TextureKind::Cube | TextureKind::ArrayCube) { 6 } else { 1 };
        match sum.checked_mul(self.layers as u64 * faces) {
            Some(n) => Ok(n),
            None => self.fail("размер не помещается в 64 бита"),
        }
    }

    /// Обязательные проверки перед чтением пикселей: раскладка известна и размер содержимого
    /// равен сумме уровней.
    pub fn check(&self) -> Result<()> {
        if matches!(self.kind, TextureKind::Array1D | TextureKind::Array2D | TextureKind::ArrayCube) {
            return self.fail(format!("вид {} не поддерживается: раскладка неизвестна", self.kind.name()));
        }
        if self.layers != 1 {
            return self.fail(format!("слоёв {}: раскладка нескольких слоёв неизвестна", self.layers));
        }
        if self.tiled {
            return self.fail("признак isTiled: раскладка неизвестна");
        }
        if !self.identity_mapping {
            return self.fail("перестановка каналов (channelMapping) не поддерживается");
        }
        if self.levels == 0 || self.width == 0 || self.height == 0 || self.depth == 0 {
            return self.fail(format!(
                "пустые размеры: {}×{}×{}, уровней {}",
                self.width, self.height, self.depth, self.levels
            ));
        }
        let expected = self.expected_content_size()?;
        if expected != self.content.size as u64 {
            return self.fail(format!(
                "размер содержимого {} не равен сумме уровней {expected} ({}, {}×{}×{}, уровней {})",
                self.content.size, self.format, self.width, self.height, self.depth, self.levels
            ));
        }
        Ok(())
    }
}

/// Размер уровня в байтах: `w × h × d × байт на пиксель`, для блочных форматов —
/// `ceil(w/4) × ceil(h/4) × d × размер блока`. Насыщается на `u64::MAX` при переполнении.
pub fn level_size(format: PixelFormat, width: u32, height: u32, depth: u32) -> u64 {
    let (w, h, bytes) = match format.unit() {
        Unit::Pixel(b) => (width as u64, height as u64, b),
        Unit::Block(b) => (width.div_ceil(4) as u64, height.div_ceil(4) as u64, b),
    };
    w.checked_mul(h).and_then(|x| x.checked_mul(depth as u64)).and_then(|x| x.checked_mul(bytes)).unwrap_or(u64::MAX)
}

/// Место уровня в содержимом (уровни лежат подряд, от крупного к мелкому). Для куба не
/// определено: порядок граней и уровней неизвестен.
pub fn level_range(desc: &TextureDesc, level: u32) -> Result<Range<usize>> {
    desc.check()?;
    if desc.kind == TextureKind::Cube {
        return desc.fail("кубическая текстура: порядок граней и уровней в содержимом неизвестен");
    }
    if level >= desc.levels {
        return desc.fail(format!("уровня {level} нет: всего уровней {}", desc.levels));
    }
    let format = desc.pixel_format()?;
    let mut start = 0u64;
    for i in 0..level {
        let (w, h, d) = desc.level_dims(i);
        start += level_size(format, w, h, d);
    }
    let (w, h, d) = desc.level_dims(level);
    // check() сверил сумму уровней с размером содержимого (u32), так что всё помещается.
    Ok(start as usize..(start + level_size(format, w, h, d)) as usize)
}

/// Байты уровня двумерной (или одномерной) текстуры и его размеры.
fn flat_level<'a>(desc: &TextureDesc, content: &'a [u8], level: u32) -> Result<(&'a [u8], usize, usize)> {
    let range = level_range(desc, level)?;
    if !matches!(desc.kind, TextureKind::Tex1D | TextureKind::Tex2D) {
        return desc.fail(format!("вид {} в картинку не переводится", desc.kind.name()));
    }
    if content.len() != desc.content.size as usize {
        return desc.fail(format!("передано {} байт содержимого, по описанию {}", content.len(), desc.content.size));
    }
    let (w, h, _) = desc.level_dims(level);
    Ok((&content[range], w as usize, h as usize))
}

/// Уровень текстуры в RGBA, 8 бит на канал, строка 0 сверху. Только `Texture1D`/`Texture2D`.
/// Правила по форматам — раздел 3 описания: sRGB без пересчёта гаммы; у BC4 и BC5 альфа 0;
/// у `R16_unorm` в R попадает старший байт.
pub fn decode_level_rgba8(desc: &TextureDesc, content: &[u8], level: u32) -> Result<Vec<u8>> {
    let (data, w, h) = flat_level(desc, content, level)?;
    let format = desc.pixel_format()?;
    if !format.can_decode() {
        return desc.fail(format!("формат пикселей {} в RGBA не переводится: правило не сверено", desc.format));
    }
    let mut out = vec![0u8; w * h * 4];
    match format {
        F::Rgba8Unorm | F::Rgba8Srgb => out.copy_from_slice(data),
        F::R8Unorm => {
            for (px, &v) in out.chunks_exact_mut(4).zip(data) {
                px[0] = v;
            }
        }
        F::R16Unorm => {
            for (px, v) in out.chunks_exact_mut(4).zip(data.chunks_exact(2)) {
                px[0] = v[1];
                px[3] = 255;
            }
        }
        _ => decode_blocks(format, w, h, data, &mut out),
    }
    Ok(out)
}

/// Уровень текстуры `R16_unorm` как есть: `uint16` на пиксель, строка 0 сверху.
pub fn level_raw_u16(desc: &TextureDesc, content: &[u8], level: u32) -> Result<Vec<u16>> {
    let (data, _, _) = flat_level(desc, content, level)?;
    if desc.pixel_format()? != F::R16Unorm {
        return desc.fail(format!("сырые 16 бит есть только у R16_unorm, а формат {}", desc.format));
    }
    Ok(data.chunks_exact(2).map(|v| u16::from_le_bytes([v[0], v[1]])).collect())
}

/// Блочные форматы: блоки 4×4 построчно; лишние пиксели справа и снизу отбрасываются.
fn decode_blocks(format: PixelFormat, w: usize, h: usize, data: &[u8], out: &mut [u8]) {
    let Unit::Block(size) = format.unit() else { unreachable!("сюда приходят только блочные форматы") };
    let size = size as usize;
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    for by in 0..bh {
        for bx in 0..bw {
            let block = &data[(by * bw + bx) * size..][..size];
            // Пиксель декодера — u32 с байтами B, G, R, A.
            let mut px = [0u32; 16];
            match format {
                F::Bc1RgbUnorm | F::Bc1RgbSrgb => texture2ddecoder::decode_bc1_block(block, &mut px),
                F::Bc1RgbaUnorm | F::Bc1RgbaSrgb => texture2ddecoder::decode_bc1a_block(block, &mut px),
                F::Bc4Unorm => texture2ddecoder::decode_bc4_block(block, &mut px),
                F::Bc5Unorm => texture2ddecoder::decode_bc5_block(block, &mut px),
                F::Bc7Unorm | F::Bc7Srgb => texture2ddecoder::decode_bc7_block(block, &mut px),
                _ => unreachable!("формат проверен в can_decode"),
            }
            for y in 0..4.min(h - by * 4) {
                for x in 0..4.min(w - bx * 4) {
                    let [b, g, r, a] = px[y * 4 + x].to_le_bytes();
                    let rgba = match format {
                        F::Bc4Unorm => [r, 0, 0, 0],
                        F::Bc5Unorm => [r, g, 0, 0],
                        _ => [r, g, b, a],
                    };
                    let at = ((by * 4 + y) * w + bx * 4 + x) * 4;
                    out[at..at + 4].copy_from_slice(&rgba);
                }
            }
        }
    }
}
