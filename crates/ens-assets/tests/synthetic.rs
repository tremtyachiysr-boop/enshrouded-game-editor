//! Тесты на собранных вручную данных: каждый формат декодирования, мип-уровни, отказы,
//! имена файлов и манифест, блок локализации и экранирование строк, шрифты, картинки.

use ens_assets::texture::{
    decode_level_rgba8, level_range, level_raw_u16, level_size, PixelFormat, TextureDesc, TextureKind,
};
use ens_assets::ui::{manifest_json, plan_ui, sort_ui, FontEntry, UiTarget, UiTexture};
use ens_assets::{font, loca, AssetError};
use ens_kfc::ContentKey;
use ens_reflect::parse_json;

// ---------------------------------------------------------------- помощники

fn desc(format: &str, width: u32, height: u32, levels: u32, size: usize) -> TextureDesc {
    TextureDesc {
        name: "проба".into(),
        kind: TextureKind::Tex2D,
        format: format.into(),
        width,
        height,
        depth: 1,
        layers: 1,
        levels,
        tiled: false,
        identity_mapping: true,
        content: ContentKey { size: size as u32, hash: [0; 3] },
    }
}

fn pixel(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * width + x) * 4) as usize;
    [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
}

fn texture_error(result: ens_assets::Result<impl std::fmt::Debug>) -> String {
    match result {
        Err(e @ AssetError::Texture { .. }) => e.to_string(),
        other => panic!("ожидалась ошибка текстуры, получено {other:?}"),
    }
}

/// Простой генератор чисел для проб «любые байты».
struct Rng(u64);
impl Rng {
    fn byte(&mut self) -> u8 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 24) as u8
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.byte()).collect()
    }
}

/// Запись бит младшими вперёд (так устроены блоки BCn).
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    used: usize,
}
impl Bits {
    fn put(&mut self, value: u32, count: usize) {
        for i in 0..count {
            if self.used % 8 == 0 {
                self.bytes.push(0);
            }
            if value >> i & 1 == 1 {
                *self.bytes.last_mut().unwrap() |= 1 << (self.used % 8);
            }
            self.used += 1;
        }
    }
}

/// Таблица BC4 по описанию: деление целочисленное, с отбрасыванием остатка.
fn bc4_table(a0: u8, a1: u8) -> [u8; 8] {
    let (p, q) = (a0 as u32, a1 as u32);
    let mut t = [a0, a1, 0, 0, 0, 0, 0, 255];
    if a0 > a1 {
        for k in 2..8u32 {
            t[k as usize] = (((8 - k) * p + (k - 1) * q) / 7) as u8;
        }
    } else {
        for k in 2..6u32 {
            t[k as usize] = (((6 - k) * p + (k - 1) * q) / 5) as u8;
        }
    }
    t
}

/// Блок BC4: два опорных значения и 16 индексов по 3 бита.
fn bc4_block(a0: u8, a1: u8, indices: [u8; 16]) -> Vec<u8> {
    let mut b = Bits::default();
    b.put(a0 as u32, 8);
    b.put(a1 as u32, 8);
    for i in indices {
        b.put(i as u32, 3);
    }
    b.bytes
}

const INDICES: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 7, 6, 5, 4, 3, 2, 1, 0];

// ---------------------------------------------------------------- размеры и уровни

#[test]
fn level_size_follows_formula() {
    assert_eq!(level_size(PixelFormat::Rgba8Unorm, 5, 3, 1), 60);
    assert_eq!(level_size(PixelFormat::R16Unorm, 5, 3, 1), 30);
    assert_eq!(level_size(PixelFormat::R8Unorm, 5, 3, 2), 30);
    assert_eq!(level_size(PixelFormat::Rgba16Sfloat, 2, 2, 1), 32);
    // Блочные: размеры округляются вверх до блока 4×4; глубина блоками не делится.
    assert_eq!(level_size(PixelFormat::Bc7Unorm, 1299, 1314, 1), 325 * 329 * 16);
    assert_eq!(level_size(PixelFormat::Bc4Unorm, 1, 1, 1), 8);
    assert_eq!(level_size(PixelFormat::Bc1RgbSrgb, 8, 8, 3), 4 * 8 * 3);
    assert_eq!(level_size(PixelFormat::Bc6hUfloat, 5, 4, 1), 32);
}

#[test]
fn chain_of_documented_texture() {
    // Пример из описания: 2048×2048, BC7_srgb_block, 12 уровней.
    let d = desc("BC7_srgb_block", 2048, 2048, 12, 5_592_432);
    d.check().unwrap();
    assert_eq!(level_range(&d, 0).unwrap(), 0..4_194_304);
    assert_eq!(level_range(&d, 1).unwrap(), 4_194_304..5_242_880);
    assert_eq!(level_range(&d, 5).unwrap().start, 5_586_944);
    let last = level_range(&d, 11).unwrap();
    assert_eq!((last.end, last.len()), (5_592_432, 16));
    assert!(texture_error(level_range(&d, 12)).contains("уровня 12 нет"));
}

#[test]
fn mip_levels_are_read_in_order() {
    // 4×2, RGBA8, три уровня: 4×2, 2×1, 1×1. В каждом уровне свои байты.
    let content: Vec<u8> = (0..32).chain(100..108).chain(200..204).collect();
    let d = desc("R8G8B8A8_unorm", 4, 2, 3, content.len());
    assert_eq!(decode_level_rgba8(&d, &content, 0).unwrap(), content[..32]);
    assert_eq!(decode_level_rgba8(&d, &content, 1).unwrap(), content[32..40]);
    assert_eq!(decode_level_rgba8(&d, &content, 2).unwrap(), content[40..44]);
    assert_eq!(d.level_dims(1), (2, 1, 1));
    assert_eq!(d.level_dims(2), (1, 1, 1));
    assert_eq!(d.level_dims(40), (1, 1, 1));
}

#[test]
fn block_mip_levels_are_read_in_order() {
    // 8×8, BC4, четыре уровня: 4 блока и три раза по одному.
    let mut content = Vec::new();
    for value in [10u8, 20, 30, 40] {
        content.extend(bc4_block(value, value, [0; 16]));
    }
    for value in [50u8, 60, 70] {
        content.extend(bc4_block(value, value, [0; 16]));
    }
    let d = desc("BC4_unorm_block", 8, 8, 4, content.len());
    let level0 = decode_level_rgba8(&d, &content, 0).unwrap();
    assert_eq!(pixel(&level0, 8, 0, 0), [10, 0, 0, 0]);
    assert_eq!(pixel(&level0, 8, 7, 0), [20, 0, 0, 0]);
    assert_eq!(pixel(&level0, 8, 0, 7), [30, 0, 0, 0]);
    assert_eq!(pixel(&level0, 8, 7, 7), [40, 0, 0, 0]);
    for (level, value, side) in [(1, 50, 4usize), (2, 60, 2), (3, 70, 1)] {
        let rgba = decode_level_rgba8(&d, &content, level).unwrap();
        assert_eq!(rgba.len(), side * side * 4);
        assert!(rgba.chunks_exact(4).all(|p| p == [value, 0, 0, 0]), "уровень {level}");
    }
}

#[test]
fn volume_and_cube_sizes() {
    // Объёмная: глубина делится пополам вместе с шириной и высотой.
    let mut d = desc("R8_unorm", 4, 4, 3, 64 + 8 + 1);
    d.kind = TextureKind::Tex3D;
    d.depth = 4;
    d.check().unwrap();
    assert_eq!(d.level_dims(1), (2, 2, 2));
    assert_eq!(level_range(&d, 1).unwrap(), 64..72);
    assert!(texture_error(decode_level_rgba8(&d, &[0; 73], 0)).contains("Texture3D"));
    // Куб: шесть граней; размер сходится, но место уровня не определено.
    let mut c = desc("BC6H_ufloat_block", 8, 8, 2, (64 + 16) * 6);
    c.kind = TextureKind::Cube;
    c.check().unwrap();
    assert!(texture_error(level_range(&c, 0)).contains("кубическая"));
}

// ---------------------------------------------------------------- форматы

#[test]
fn decodes_rgba8_unorm_and_srgb_as_is() {
    let content: Vec<u8> = (0..24).map(|i| i * 10).collect();
    for format in ["R8G8B8A8_unorm", "R8G8B8A8_srgb"] {
        let d = desc(format, 3, 2, 1, 24);
        assert_eq!(decode_level_rgba8(&d, &content, 0).unwrap(), content, "{format}");
    }
}

#[test]
fn decodes_one_dimensional_texture() {
    let mut d = desc("R8G8B8A8_unorm", 3, 1, 1, 12);
    d.kind = TextureKind::Tex1D;
    let content: Vec<u8> = (1..=12).collect();
    assert_eq!(decode_level_rgba8(&d, &content, 0).unwrap(), content);
}

#[test]
fn decodes_r8_into_red() {
    let d = desc("R8_unorm", 2, 2, 1, 4);
    let rgba = decode_level_rgba8(&d, &[1, 2, 3, 255], 0).unwrap();
    assert_eq!(rgba, [1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 255, 0, 0, 0]);
}

#[test]
fn decodes_r16_high_byte_and_keeps_raw() {
    let d = desc("R16_unorm", 2, 1, 1, 4);
    let content = [0x34, 0x12, 0xFF, 0xFE];
    assert_eq!(decode_level_rgba8(&d, &content, 0).unwrap(), [0x12, 0, 0, 255, 0xFE, 0, 0, 255]);
    assert_eq!(level_raw_u16(&d, &content, 0).unwrap(), [0x1234, 0xFEFF]);
    let other = desc("R8G8B8A8_unorm", 1, 1, 1, 4);
    assert!(texture_error(level_raw_u16(&other, &content, 0)).contains("R16_unorm"));
}

#[test]
fn decodes_bc4_with_truncating_division() {
    // Обе ветки таблицы; значения подобраны так, что округление к ближайшему дало бы другое.
    for (a0, a1) in [(200u8, 13u8), (13, 200), (255, 0), (0, 255), (77, 77), (1, 0)] {
        let content = bc4_block(a0, a1, INDICES);
        let d = desc("BC4_unorm_block", 4, 4, 1, 8);
        let rgba = decode_level_rgba8(&d, &content, 0).unwrap();
        let table = bc4_table(a0, a1);
        for i in 0..16 {
            assert_eq!(rgba[i * 4..i * 4 + 4], [table[INDICES[i] as usize], 0, 0, 0], "a0={a0} a1={a1} пиксель {i}");
        }
    }
    // (8−2)·200 + 1·13 = 1213; 1213 / 7 = 173,29 → 173.
    assert_eq!(bc4_table(200, 13)[2], 173);
    // (8−3)·1 + 2·0 = 5; 5 / 7 = 0,71 → 0 (к ближайшему было бы 1).
    assert_eq!(bc4_table(1, 0)[3], 0);
}

#[test]
fn decodes_bc5_into_red_and_green() {
    let mut content = bc4_block(240, 16, INDICES);
    content.extend(bc4_block(9, 130, INDICES));
    let d = desc("BC5_unorm_block", 4, 4, 1, 16);
    let rgba = decode_level_rgba8(&d, &content, 0).unwrap();
    let (red, green) = (bc4_table(240, 16), bc4_table(9, 130));
    for i in 0..16 {
        let k = INDICES[i] as usize;
        assert_eq!(rgba[i * 4..i * 4 + 4], [red[k], green[k], 0, 0], "пиксель {i}");
    }
}

#[test]
fn block_texture_with_ragged_edges_is_cropped() {
    // 5×6: блоков 2×2, лишние пиксели справа и снизу отбрасываются.
    let blocks = [(10u8, 200u8), (30, 3), (99, 100), (255, 254)];
    let content: Vec<u8> = blocks.iter().flat_map(|&(a0, a1)| bc4_block(a0, a1, INDICES)).collect();
    let d = desc("BC4_unorm_block", 5, 6, 1, 32);
    let rgba = decode_level_rgba8(&d, &content, 0).unwrap();
    assert_eq!(rgba.len(), 5 * 6 * 4);
    for y in 0..6u32 {
        for x in 0..5u32 {
            let (a0, a1) = blocks[(y / 4 * 2 + x / 4) as usize];
            let index = INDICES[(y % 4 * 4 + x % 4) as usize];
            assert_eq!(pixel(&rgba, 5, x, y), [bc4_table(a0, a1)[index as usize], 0, 0, 0], "({x},{y})");
        }
    }
}

/// Блок BC1: два цвета RGB565 и 16 индексов по 2 бита (здесь — 0, 1, 2, 3 по кругу).
fn bc1_block(c0: u16, c1: u16) -> Vec<u8> {
    let mut b = Bits::default();
    b.put(c0 as u32, 16);
    b.put(c1 as u32, 16);
    for i in 0..16 {
        b.put(i % 4, 2);
    }
    b.bytes
}

#[test]
fn decodes_bc1_four_colour_mode() {
    const RED: u16 = 0xF800;
    const BLUE: u16 = 0x001F;
    for format in ["BC1_RGB_unorm_block", "BC1_RGB_srgb_block", "BC1_RGBA_unorm_block", "BC1_RGBA_srgb_block"] {
        let d = desc(format, 4, 4, 1, 8);
        let rgba = decode_level_rgba8(&d, &bc1_block(RED, BLUE), 0).unwrap();
        assert_eq!(rgba[..16], [255, 0, 0, 255, 0, 0, 255, 255, 170, 0, 85, 255, 85, 0, 170, 255], "{format}");
    }
}

#[test]
fn decodes_bc1_three_colour_mode() {
    // c0 <= c1: третий цвет — середина, четвёртый — чёрный; прозрачен он только у BC1_RGBA.
    let content = bc1_block(0x001F, 0xF800);
    let rgb = decode_level_rgba8(&desc("BC1_RGB_srgb_block", 4, 4, 1, 8), &content, 0).unwrap();
    assert_eq!(rgb[..16], [0, 0, 255, 255, 255, 0, 0, 255, 127, 0, 127, 255, 0, 0, 0, 255]);
    let rgba = decode_level_rgba8(&desc("BC1_RGBA_unorm_block", 4, 4, 1, 8), &content, 0).unwrap();
    assert_eq!(rgba[8..16], [127, 0, 127, 255, 0, 0, 0, 0]);
}

/// Блок BC7 режима 6: один набор, концы RGBA по 7 бит и общий младший бит, индексы по 4 бита.
fn bc7_mode6(end0: [u8; 4], p0: u8, end1: [u8; 4], p1: u8, indices: [u8; 16]) -> Vec<u8> {
    let mut b = Bits::default();
    b.put(1 << 6, 7);
    for c in 0..4 {
        b.put(end0[c] as u32, 7);
        b.put(end1[c] as u32, 7);
    }
    b.put(p0 as u32, 1);
    b.put(p1 as u32, 1);
    b.put(indices[0] as u32, 3);
    for &i in &indices[1..] {
        b.put(i as u32, 4);
    }
    assert_eq!(b.bytes.len(), 16);
    b.bytes
}

#[test]
fn decodes_bc7_blocks_in_row_order() {
    let mut indices = [0u8; 16];
    indices[1] = 15;
    indices[2] = 5;
    let first = bc7_mode6([127, 0, 64, 127], 1, [0, 127, 0, 63], 0, indices);
    let second = bc7_mode6([10, 20, 30, 40], 0, [10, 20, 30, 40], 0, [0; 16]);
    let content = [first, second].concat();
    for format in ["BC7_unorm_block", "BC7_srgb_block"] {
        let d = desc(format, 8, 4, 1, 32);
        let rgba = decode_level_rgba8(&d, &content, 0).unwrap();
        // Индекс 0 — первый конец, 15 — второй; между ними вес 21/64 для индекса 5.
        assert_eq!(pixel(&rgba, 8, 0, 0), [255, 1, 129, 255], "{format}");
        assert_eq!(pixel(&rgba, 8, 1, 0), [0, 254, 0, 126], "{format}");
        let mix = |a: u32, b: u32| ((a * (64 - 21) + b * 21 + 32) >> 6) as u8;
        assert_eq!(pixel(&rgba, 8, 2, 0), [mix(255, 0), mix(1, 254), mix(129, 0), mix(255, 126)], "{format}");
        assert_eq!(pixel(&rgba, 8, 3, 3), [255, 1, 129, 255], "{format}");
        // Второй блок лежит правее первого.
        assert_eq!(pixel(&rgba, 8, 4, 0), [20, 40, 60, 80], "{format}");
        assert_eq!(pixel(&rgba, 8, 7, 3), [20, 40, 60, 80], "{format}");
    }
}

#[test]
fn any_block_bytes_decode_without_panic() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for format in ["BC1_RGB_unorm_block", "BC1_RGBA_srgb_block", "BC4_unorm_block", "BC5_unorm_block", "BC7_unorm_block"] {
        let size = level_size(PixelFormat::from_name(format).unwrap(), 13, 9, 1) as usize;
        for _ in 0..200 {
            let content = rng.bytes(size);
            let d = desc(format, 13, 9, 1, size);
            assert_eq!(decode_level_rgba8(&d, &content, 0).unwrap().len(), 13 * 9 * 4);
        }
        let d = desc(format, 13, 9, 1, size);
        decode_level_rgba8(&d, &vec![0; size], 0).unwrap();
        decode_level_rgba8(&d, &vec![255; size], 0).unwrap();
    }
}

// ---------------------------------------------------------------- отказы

#[test]
fn unknown_or_unverified_format_is_an_error() {
    let unknown = desc("ASTC_4x4_unorm_block", 4, 4, 1, 16);
    let text = texture_error(decode_level_rgba8(&unknown, &[0; 16], 0));
    assert!(text.contains("проба") && text.contains("ASTC_4x4_unorm_block"), "{text}");
    assert!(texture_error(unknown.check()).contains("не поддерживается"));
    // Размер известен, а правила перевода в RGBA нет.
    for format in ["BC6H_ufloat_block", "BC2_unorm_block", "BC3_srgb_block", "BC4_snorm_block", "BC5_snorm_block"] {
        let d = desc(format, 4, 4, 1, level_size(PixelFormat::from_name(format).unwrap(), 4, 4, 1) as usize);
        d.check().unwrap();
        assert!(texture_error(decode_level_rgba8(&d, &[0; 16][..d.content.size as usize], 0)).contains("не переводится"));
    }
    for format in ["R16_sfloat", "R16G16B16A16_sfloat"] {
        let size = level_size(PixelFormat::from_name(format).unwrap(), 1, 1, 1) as usize;
        let d = desc(format, 1, 1, 1, size);
        assert!(texture_error(decode_level_rgba8(&d, &[0; 8][..size], 0)).contains("не переводится"));
    }
}

#[test]
fn inconsistent_description_is_an_error() {
    let good = desc("R8G8B8A8_unorm", 2, 2, 1, 16);
    good.check().unwrap();
    // Размер содержимого не равен сумме уровней.
    assert!(texture_error(desc("R8G8B8A8_unorm", 2, 2, 2, 16).check()).contains("не равен сумме уровней"));
    // Передано не то число байт.
    assert!(texture_error(decode_level_rgba8(&good, &[0; 15], 0)).contains("передано 15 байт"));
    let mut d = good.clone();
    d.layers = 2;
    d.content.size = 32;
    assert!(texture_error(d.check()).contains("слоёв 2"));
    let mut d = good.clone();
    d.tiled = true;
    assert!(texture_error(d.check()).contains("isTiled"));
    let mut d = good.clone();
    d.identity_mapping = false;
    assert!(texture_error(d.check()).contains("channelMapping"));
    let mut d = good.clone();
    d.kind = TextureKind::Array2D;
    assert!(texture_error(d.check()).contains("Array2D"));
    let mut d = good.clone();
    d.levels = 0;
    d.content.size = 0;
    assert!(texture_error(d.check()).contains("пустые размеры"));
    // Огромные размеры не роняют расчёт.
    let huge = desc("R16G16B16A16_sfloat", u32::MAX, u32::MAX, 3, 16);
    assert!(huge.check().is_err());
}

// ---------------------------------------------------------------- описание из ресурса

#[test]
fn reads_descriptions_from_parsed_resources() {
    let reference = r#"{"hash": {"size": 87408, "hash0": 1, "hash1": 2, "hash2": 4000000000}, "category": {"value": 7}, "bundleId": 0, "sortKey": 0}"#;
    let ui = parse_json(
        format!(
            r#"{{"data": {reference}, "debugName": "icon", "size": {{"x": 256, "y": 128}}, "type": "Texture2D",
                "format": "BC7_unorm_block", "levelCount": 9, "isTiled": false}}"#
        )
        .as_bytes(),
    )
    .unwrap();
    let d = TextureDesc::from_ui(&ui).unwrap();
    assert_eq!((d.name.as_str(), d.kind, d.format.as_str()), ("icon", TextureKind::Tex2D, "BC7_unorm_block"));
    assert_eq!((d.width, d.height, d.depth, d.layers, d.levels), (256, 128, 1, 1, 9));
    assert_eq!(d.content, ContentKey { size: 87408, hash: [1, 2, 4_000_000_000] });

    let render = parse_json(
        format!(
            r#"{{"width": 32, "height": 16, "depth": 8, "layerCount": 1, "levelCount": 4, "type": "Texture3D",
                "format": "R8_unorm", "channelMapping": {{"x": "Identity", "y": "Identity", "z": "R", "w": "Identity"}},
                "content": {reference}, "mipChainContentRanges": [], "bindless": false, "isTiled": true, "debugName": "noise"}}"#
        )
        .as_bytes(),
    )
    .unwrap();
    let d = TextureDesc::from_render(&render).unwrap();
    assert_eq!((d.kind, d.depth, d.levels, d.tiled, d.identity_mapping), (TextureKind::Tex3D, 8, 4, true, false));

    let streamed = parse_json(
        format!(
            r#"{{"width": 2048, "height": 2048, "levelCount": 12, "format": "BC1_RGB_srgb_block", "content": {reference},
                "mipTailContent": {reference}, "mipChainContentRanges": [], "debugName": "ground"}}"#
        )
        .as_bytes(),
    )
    .unwrap();
    let d = TextureDesc::from_streamed(&streamed).unwrap();
    assert_eq!((d.kind, d.width, d.levels, d.name.as_str()), (TextureKind::Tex2D, 2048, 12, "ground"));

    // Нет поля или вид неизвестен — ошибка, а не значение по умолчанию.
    let broken = parse_json(br#"{"debugName": "x", "size": {"x": 1, "y": 1}, "type": "Texture9D"}"#).unwrap();
    assert!(TextureDesc::from_ui(&broken).is_err());
    assert!(TextureDesc::from_ui(&parse_json(br#"{"debugName": "x"}"#).unwrap()).is_err());
}

// ---------------------------------------------------------------- имена файлов и манифест

fn ui_texture(guid: &str, part: u32, name: &str, kind: TextureKind, format: &str) -> UiTexture {
    let mut d = desc(format, 4, 2, 1, 32);
    d.name = name.into();
    d.kind = kind;
    UiTexture { guid: guid.into(), part, desc: d }
}

fn file_of(target: &UiTarget) -> &str {
    match target {
        UiTarget::File(f) => f,
        UiTarget::Error(e) => panic!("ожидался файл, а не ошибка {e}"),
    }
}

#[test]
fn namesakes_get_guid_suffix_in_manifest_order() {
    let mut textures = vec![
        ui_texture("ee6edfff-1593-42b0-9339-d9f7a0252e26", 0, "logo_keen", TextureKind::Tex2D, "BC7_unorm_block"),
        ui_texture("01bcbd07-bdbf-41c0-9999-5d58fb1a3aa1", 7, "DetailHeight(0,0)", TextureKind::Tex2D, "BC4_unorm_block"),
        ui_texture("01bcbd07-bdbf-41c0-9999-5d58fb1a3aa1", 0, "gradient", TextureKind::Tex1D, "R8G8B8A8_unorm"),
        ui_texture("03c6b9ad-e2a6-4809-8d17-80420825106c", 0, "logo_keen", TextureKind::Tex2D, "BC7_unorm_block"),
        ui_texture("ffffffff-0000-0000-0000-000000000000", 0, "gradient", TextureKind::Tex2D, "R8G8B8A8_unorm"),
    ];
    sort_ui(&mut textures);
    // По тексту GUID; при равном GUID порядок входа сохраняется (часть 7 раньше части 0).
    assert_eq!(textures.iter().map(|t| (&t.guid[..8], t.part)).collect::<Vec<_>>(), [
        ("01bcbd07", 7),
        ("01bcbd07", 0),
        ("03c6b9ad", 0),
        ("ee6edfff", 0),
        ("ffffffff", 0)
    ]);
    let plan = plan_ui(&textures).unwrap();
    assert_eq!(file_of(&plan[0].target), "ui/DetailHeight(0,0).png");
    assert_eq!(plan[1].target, UiTarget::Error("unsupported texture type Texture1D".into()));
    assert_eq!(file_of(&plan[2].target), "ui/logo_keen.png");
    assert_eq!(file_of(&plan[3].target), "ui/logo_keen_ee6edfff.png");
    // Текстура без файла имя не занимает.
    assert_eq!(file_of(&plan[4].target), "ui/gradient.png");
}

#[test]
fn unsupported_pixel_format_gets_error_entry() {
    let textures = [ui_texture("00000000-0000-0000-0000-000000000001", 0, "hdr", TextureKind::Tex2D, "BC6H_ufloat_block")];
    assert_eq!(plan_ui(&textures).unwrap()[0].target, UiTarget::Error("unsupported pixel format BC6H_ufloat_block".into()));
}

#[test]
fn unusable_file_names_are_refused() {
    let one = |name: &str| [ui_texture("00000000-0000-0000-0000-000000000001", 0, name, TextureKind::Tex2D, "R8G8B8A8_unorm")];
    for name in ["", "a/b", "..\\x", "a:b", "que?", "tab\there", "dot.", "star*"] {
        assert!(matches!(plan_ui(&one(name)), Err(AssetError::Names(_))), "{name:?}");
    }
    for name in ["Plain_Name-1", "DetailHeight(3,4)", "имя", "a.b"] {
        plan_ui(&one(name)).unwrap();
    }
    // Суффикс тоже занят.
    let clash = [
        ui_texture("aaaaaaaa-0000-0000-0000-000000000001", 0, "x", TextureKind::Tex2D, "R8G8B8A8_unorm"),
        ui_texture("aaaaaaaa-0000-0000-0000-000000000002", 0, "x", TextureKind::Tex2D, "R8G8B8A8_unorm"),
        ui_texture("aaaaaaaa-0000-0000-0000-000000000003", 0, "x", TextureKind::Tex2D, "R8G8B8A8_unorm"),
    ];
    assert!(matches!(plan_ui(&clash), Err(AssetError::Names(_))));
    // Имена, различающиеся только регистром, в Windows стали бы одним файлом.
    let case = [
        ui_texture("aaaaaaaa-0000-0000-0000-000000000001", 0, "Icon", TextureKind::Tex2D, "R8G8B8A8_unorm"),
        ui_texture("bbbbbbbb-0000-0000-0000-000000000002", 0, "icon", TextureKind::Tex2D, "R8G8B8A8_unorm"),
    ];
    assert!(matches!(plan_ui(&case), Err(AssetError::Names(_))));
}

#[test]
fn manifest_text_matches_reference_layout() {
    let textures = [
        ui_texture("01bcbd07-bdbf-41c0-9999-5d58fb1a3aa1", 0, "град\"иент", TextureKind::Tex1D, "R8G8B8A8_unorm"),
        ui_texture("03c6b9ad-e2a6-4809-8d17-80420825106c", 0, "logo_keen", TextureKind::Tex2D, "BC7_unorm_block"),
    ];
    let fonts = [FontEntry { bytes: 84896, descriptor: "9538a125-9b82-4857-b04e-9b448b3d0a33".into(), file: "fonts/0.otf".into(), index: 0 }];
    let text = String::from_utf8(manifest_json(&fonts, &plan_ui(&textures).unwrap())).unwrap();
    let expected = r#"{
  "fonts": [
    {
      "bytes": 84896,
      "descriptor": "9538a125-9b82-4857-b04e-9b448b3d0a33",
      "file": "fonts/0.otf",
      "index": 0
    }
  ],
  "textures": [
    {
      "error": "unsupported texture type Texture1D",
      "format": "R8G8B8A8_unorm",
      "guid": "01bcbd07-bdbf-41c0-9999-5d58fb1a3aa1",
      "h": 2,
      "name": "град\"иент",
      "w": 4
    },
    {
      "file": "ui/logo_keen.png",
      "format": "BC7_unorm_block",
      "guid": "03c6b9ad-e2a6-4809-8d17-80420825106c",
      "h": 2,
      "name": "logo_keen",
      "w": 4
    }
  ]
}"#;
    assert_eq!(text, expected);
}

// ---------------------------------------------------------------- локализация

/// Собирает блок языка: заголовок, таблица, затем тексты и аргументы с выравниванием на 4.
fn loca_block(tags: &[(u32, &[u8], &[(u32, u32)], u32)]) -> Vec<u8> {
    let table = 8usize;
    let mut out = vec![0u8; table + tags.len() * 24];
    out[0..4].copy_from_slice(&8u32.to_le_bytes());
    out[4..8].copy_from_slice(&(tags.len() as u32).to_le_bytes());
    for (i, (id, text, args, generic)) in tags.iter().enumerate() {
        let rec = table + i * 24;
        out[rec..rec + 4].copy_from_slice(&id.to_le_bytes());
        out[rec + 20..rec + 24].copy_from_slice(&generic.to_le_bytes());
        if !text.is_empty() {
            let at = out.len();
            out.extend_from_slice(text);
            out[rec + 4..rec + 8].copy_from_slice(&((at - (rec + 4)) as u32).to_le_bytes());
            out[rec + 8..rec + 12].copy_from_slice(&(text.len() as u32).to_le_bytes());
        }
        if !args.is_empty() {
            while out.len() % 4 != 0 {
                out.push(0);
            }
            let at = out.len();
            for (arg, kind) in args.iter() {
                out.extend_from_slice(&arg.to_le_bytes());
                out.extend_from_slice(&kind.to_le_bytes());
            }
            out[rec + 12..rec + 16].copy_from_slice(&((at - (rec + 12)) as u32).to_le_bytes());
            out[rec + 16..rec + 20].copy_from_slice(&(args.len() as u32).to_le_bytes());
        }
    }
    while out.len() % 8 != 0 {
        out.push(0);
    }
    out
}

fn loca_error(result: ens_assets::Result<Vec<loca::LocaTag>>) -> String {
    match result {
        Err(e @ AssetError::Loca(_)) => e.to_string(),
        other => panic!("ожидалась ошибка локализации, получено {other:?}"),
    }
}

#[test]
fn parses_language_block() {
    let block = loca_block(&[
        (122_361, "Our new ally".as_bytes(), &[], 0),
        (4_094_713, "Прыжок с %k".as_bytes(), &[(73, 1), (168_593_383, 2)], 2),
        (5, b"", &[], 0),
    ]);
    let tags = loca::parse_language(&block).unwrap();
    assert_eq!(tags.len(), 3);
    assert_eq!((tags[0].id, tags[0].text.as_str()), (122_361, "Our new ally"));
    assert_eq!(tags[1].text, "Прыжок с %k");
    assert_eq!(tags[1].arguments, [(73, 1), (168_593_383, 2)]);
    assert_eq!(tags[1].generic_arguments, 2);
    assert_eq!((tags[2].text.as_str(), tags[2].arguments.len()), ("", 0));
    assert_eq!(loca::parse_language(&loca_block(&[])).unwrap(), []);
}

#[test]
fn broken_language_block_is_an_error() {
    let good = loca_block(&[(1, b"abc", &[(7, 1)], 0), (2, b"de", &[], 0)]);
    loca::parse_language(&good).unwrap();
    // Короче заголовка и таблицы.
    assert!(loca_error(loca::parse_language(&good[..4])).contains("заголовок"));
    assert!(loca_error(loca::parse_language(&good[..40])).contains("таблица строк"));
    // Число записей больше, чем помещается.
    let mut b = good.clone();
    b[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(loca_error(loca::parse_language(&b)).contains("таблица строк"));
    // Текст выходит за блок.
    let mut b = good.clone();
    b[16..20].copy_from_slice(&10_000u32.to_le_bytes());
    assert!(loca_error(loca::parse_language(&b)).contains("текст"));
    // Аргументы выходят за блок.
    let mut b = good.clone();
    b[24..28].copy_from_slice(&1_000u32.to_le_bytes());
    assert!(loca_error(loca::parse_language(&b)).contains("аргументы"));
    // Не UTF-8.
    assert!(loca_error(loca::parse_language(&loca_block(&[(9, &[0xFF, 0xFE], &[], 0)]))).contains("не UTF-8"));
    // Два текста на одних байтах.
    let mut b = good.clone();
    let first = u32::from_le_bytes(b[12..16].try_into().unwrap());
    b[36..40].copy_from_slice(&(first - 24).to_le_bytes());
    assert!(loca_error(loca::parse_language(&b)).contains("прочитаны дважды"));
    // Ненулевой байт, который никто не прочитал.
    let mut b = good.clone();
    let last = b.len() - 1;
    assert_eq!(b[last], 0);
    b[last] = 1;
    assert!(loca_error(loca::parse_language(&b)).contains("непрочитанный ненулевой байт"));
}

fn tag(id: u32, text: &str) -> loca::LocaTag {
    loca::LocaTag { id, text: text.into(), arguments: Vec::new(), generic_arguments: 0 }
}

#[test]
fn json_escapes_like_reference() {
    let text = "\"q\" \\ \u{8}\t\n\u{c}\r \u{0}\u{1}\u{1b}\u{1f} \u{7f} / <b>жир</b> 漢字 %k";
    let json = String::from_utf8(loca::write_json(&[tag(7, text)])).unwrap();
    let expected = "{\"7\":\"\\\"q\\\" \\\\ \\b\\t\\n\\f\\r \\u0000\\u0001\\u001b\\u001f \u{7f} / <b>жир</b> 漢字 %k\"}\n";
    assert_eq!(json, expected);
    assert_eq!(loca::write_json(&[]), b"{}\n");
}

#[test]
fn json_orders_ids_as_numbers_and_keeps_last_duplicate() {
    let tags = [tag(100, "сто"), tag(9, "девять"), tag(u32::MAX, "край"), tag(10, "десять"), tag(9, "девять, позже"), tag(0, "ноль")];
    let json = String::from_utf8(loca::write_json(&tags)).unwrap();
    assert_eq!(json, "{\"0\":\"ноль\",\"9\":\"девять, позже\",\"10\":\"десять\",\"100\":\"сто\",\"4294967295\":\"край\"}\n");
}

#[test]
fn loca_id_is_fnv1a_of_guid_bytes() {
    let guid: [u8; 16] = core::array::from_fn(|i| (i * 17 + 3) as u8);
    let mut h: u32 = 0x811C_9DC5;
    for b in guid {
        h = (h ^ b as u32).wrapping_mul(0x0100_0193);
    }
    assert_eq!(loca::loca_id(&guid), h);
    // Порядок байт значим.
    let mut reversed = guid;
    reversed.reverse();
    assert_ne!(loca::loca_id(&reversed), h);
}

#[test]
fn reads_languages_from_collection() {
    let key = |n: u32| format!(r#"{{"hash": {{"size": {n}, "hash0": 1, "hash1": 2, "hash2": 3}}, "category": {{"value": 5}}, "bundleId": 0, "sortKey": 0}}"#);
    let collection = parse_json(
        format!(
            r#"{{"keenglishData": {}, "languages": [{{"language": "En_Us", "data": {}}}, {{"language": "Ru_Ru", "data": {}}}]}}"#,
            key(10),
            key(20),
            key(30)
        )
        .as_bytes(),
    )
    .unwrap();
    let languages = loca::languages(&collection).unwrap();
    assert_eq!(languages.iter().map(|(n, k)| (n.as_str(), k.size)).collect::<Vec<_>>(), [("En_Us", 20), ("Ru_Ru", 30)]);
    assert_eq!(loca::keenglish(&collection).unwrap().size, 10);
    assert!(loca::languages(&parse_json(br#"{"languages": 5}"#).unwrap()).is_err());
}

// ---------------------------------------------------------------- шрифты

/// Файл sfnt с таблицей `name`: записи (платформа, язык, номер, строка UTF-16 BE).
fn sfnt(signature: [u8; 4], names: &[(u16, u16, u16, &str)]) -> Vec<u8> {
    let mut strings = Vec::new();
    let mut records = Vec::new();
    for (platform, language, id, text) in names {
        let raw: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for v in [*platform, 1, *language, *id, raw.len() as u16, strings.len() as u16] {
            records.extend(v.to_be_bytes());
        }
        strings.extend(raw);
    }
    let mut name = Vec::new();
    name.extend(0u16.to_be_bytes());
    name.extend((names.len() as u16).to_be_bytes());
    name.extend((6 + records.len() as u16).to_be_bytes());
    name.extend(records);
    name.extend(strings);

    let mut file = signature.to_vec();
    file.extend(2u16.to_be_bytes());
    file.extend([0; 6]);
    let data_start = 12 + 2 * 16;
    for (tag, offset, len) in [(b"head", data_start, 4usize), (b"name", data_start + 4, name.len())] {
        file.extend(tag);
        file.extend(0u32.to_be_bytes());
        file.extend((offset as u32).to_be_bytes());
        file.extend((len as u32).to_be_bytes());
    }
    file.extend([0xAA; 4]);
    file.extend(name);
    file
}

#[test]
fn font_extension_by_signature() {
    assert_eq!(font::font_extension(b"OTTO....").unwrap(), "otf");
    assert_eq!(font::font_extension(&[0, 1, 0, 0, 9]).unwrap(), "ttf");
    assert!(matches!(font::font_extension(b"ttcf...."), Err(AssetError::Font(_))));
    assert!(matches!(font::font_extension(b"OT"), Err(AssetError::Font(_))));
}

#[test]
fn reads_postscript_name() {
    let names = [(1, 0, 6, "Mac-Name"), (3, 0x409, 4, "Noto Serif Bold"), (3, 0x407, 6, "Deutsch"), (3, 0x409, 6, "NotoSerif-Bold")];
    assert_eq!(font::postscript_name(&sfnt(*b"OTTO", &names)).unwrap(), "NotoSerif-Bold");
    assert_eq!(font::postscript_name(&sfnt([0, 1, 0, 0], &names)).unwrap(), "NotoSerif-Bold");
    // Нет нужной записи; обрезанный файл; не шрифт.
    assert!(font::postscript_name(&sfnt(*b"OTTO", &names[..3])).is_err());
    let whole = sfnt(*b"OTTO", &names);
    for cut in [3, 10, 30, 50, whole.len() - 1] {
        assert!(font::postscript_name(&whole[..cut]).is_err(), "обрезка до {cut}");
    }
    assert!(font::postscript_name(b"PNG\x00\x00\x00\x00\x00").is_err());
}

#[test]
fn reads_font_keys_from_resource() {
    let resource = parse_json(
        br#"{"fonts": [{"fontFileData": {"hash": {"size": 84896, "hash0": 1, "hash1": 2, "hash2": 3}}},
                         {"fontFileData": {"hash": {"size": 5928996, "hash0": 4, "hash1": 5, "hash2": 6}}}],
             "languageGroups": []}"#,
    )
    .unwrap();
    let keys = font::font_keys(&resource).unwrap();
    assert_eq!(keys, [ContentKey { size: 84896, hash: [1, 2, 3] }, ContentKey { size: 5_928_996, hash: [4, 5, 6] }]);
    assert!(font::font_keys(&parse_json(br#"{"fonts": [{"other": 1}]}"#).unwrap()).is_err());
}

// ---------------------------------------------------------------- картинки

#[cfg(feature = "images")]
mod images {
    use ens_assets::image::{decode_png_rgba8, encode_png_rgba8, encode_webp, resize_contain, WebpPixels};
    use ens_assets::AssetError;

    fn gradient(width: u32, height: u32) -> Vec<u8> {
        (0..height)
            .flat_map(|y| (0..width).flat_map(move |x| [(x * 7) as u8, (y * 11) as u8, (x + y) as u8, (255 - x * 3) as u8]))
            .collect()
    }

    fn raw_png(color: png::ColorType, depth: png::BitDepth, width: u32, height: u32, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(color);
        encoder.set_depth(depth);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(data).unwrap();
        writer.finish().unwrap();
        out
    }

    #[test]
    fn png_round_trip_keeps_pixels() {
        let rgba = gradient(13, 7);
        let file = encode_png_rgba8(&rgba, 13, 7).unwrap();
        assert_eq!(&file[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(decode_png_rgba8(&file).unwrap(), (13, 7, rgba));
        assert!(matches!(encode_png_rgba8(&[0; 15], 2, 2), Err(AssetError::Image(_))));
        assert!(matches!(encode_png_rgba8(&[], 0, 0), Err(AssetError::Image(_))));
    }

    #[test]
    fn png_other_layouts_become_rgba() {
        let rgb = raw_png(png::ColorType::Rgb, png::BitDepth::Eight, 2, 1, &[1, 2, 3, 4, 5, 6]);
        assert_eq!(decode_png_rgba8(&rgb).unwrap(), (2, 1, vec![1, 2, 3, 255, 4, 5, 6, 255]));
        let gray = raw_png(png::ColorType::Grayscale, png::BitDepth::Eight, 2, 1, &[9, 200]);
        assert_eq!(decode_png_rgba8(&gray).unwrap(), (2, 1, vec![9, 9, 9, 255, 200, 200, 200, 255]));
        // 16 бит молча не урезаются.
        let deep = raw_png(png::ColorType::Grayscale, png::BitDepth::Sixteen, 1, 1, &[1, 2]);
        assert!(matches!(decode_png_rgba8(&deep), Err(AssetError::Image(_))));
        assert!(matches!(decode_png_rgba8(b"not a png"), Err(AssetError::Image(_))));
    }

    fn chunk_names(webp: &[u8]) -> Vec<String> {
        assert_eq!((&webp[..4], &webp[8..12]), (&b"RIFF"[..], &b"WEBP"[..]));
        assert_eq!(u32::from_le_bytes(webp[4..8].try_into().unwrap()) as usize, webp.len() - 8);
        let mut names = Vec::new();
        let mut at = 12;
        while at + 8 <= webp.len() {
            names.push(String::from_utf8_lossy(&webp[at..at + 4]).into_owned());
            let len = u32::from_le_bytes(webp[at + 4..at + 8].try_into().unwrap()) as usize;
            at += 8 + len + len % 2;
        }
        names
    }

    #[test]
    fn webp_with_and_without_alpha() {
        let rgba = gradient(32, 24);
        let with_alpha = encode_webp(WebpPixels::Rgba(&rgba), 32, 24, 90.0, 100).unwrap();
        assert_eq!(chunk_names(&with_alpha), ["VP8X", "ALPH", "VP8 "]);
        // Тот же вход — те же байты.
        assert_eq!(encode_webp(WebpPixels::Rgba(&rgba), 32, 24, 90.0, 100).unwrap(), with_alpha);
        // Качество влияет на результат.
        assert_ne!(encode_webp(WebpPixels::Rgba(&rgba), 32, 24, 30.0, 100).unwrap(), with_alpha);
        let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        let opaque = encode_webp(WebpPixels::Rgb(&rgb), 32, 24, 84.0, 100).unwrap();
        assert_eq!(chunk_names(&opaque), ["VP8 "]);
    }

    #[test]
    fn webp_refuses_bad_input() {
        let rgba = gradient(4, 4);
        assert!(matches!(encode_webp(WebpPixels::Rgba(&rgba), 4, 5, 90.0, 100), Err(AssetError::Image(_))));
        assert!(matches!(encode_webp(WebpPixels::Rgb(&rgba), 4, 4, 90.0, 100), Err(AssetError::Image(_))));
        assert!(matches!(encode_webp(WebpPixels::Rgba(&rgba), 4, 4, 101.0, 100), Err(AssetError::Image(_))));
        assert!(matches!(encode_webp(WebpPixels::Rgba(&rgba), 4, 4, 90.0, 101), Err(AssetError::Image(_))));
        assert!(matches!(encode_webp(WebpPixels::Rgba(&[]), 16384, 1, 90.0, 100), Err(AssetError::Image(_))));
        assert!(matches!(encode_webp(WebpPixels::Rgba(&[]), 0, 0, 90.0, 100), Err(AssetError::Image(_))));
    }

    #[test]
    fn resize_fits_and_centres() {
        // Квадрат: вся картинка одного цвета остаётся этого цвета.
        let solid: Vec<u8> = [40u8, 80, 120, 255].repeat(256 * 256);
        let small = resize_contain(&solid, 256, 256, 128).unwrap();
        assert_eq!(small.len(), 128 * 128 * 4);
        assert!(small.chunks_exact(4).all(|p| p == [40, 80, 120, 255]));
        // Широкая картинка: полоса по центру, поля прозрачные.
        let wide: Vec<u8> = [200u8, 10, 10, 255].repeat(200 * 100);
        let fitted = resize_contain(&wide, 200, 100, 128).unwrap();
        for y in 0..128 {
            for x in 0..128 {
                let p = &fitted[(y * 128 + x) * 4..][..4];
                if (32..96).contains(&y) {
                    assert_eq!(p, [200, 10, 10, 255], "({x},{y})");
                } else {
                    assert_eq!(p, [0, 0, 0, 0], "({x},{y})");
                }
            }
        }
        // Высокая: поля слева и справа.
        let tall: Vec<u8> = [1u8, 2, 3, 255].repeat(50 * 200);
        let fitted = resize_contain(&tall, 50, 200, 128).unwrap();
        assert_eq!(fitted[(64 * 128 + 47) * 4..][..4], [0, 0, 0, 0]);
        assert_eq!(fitted[(64 * 128 + 48) * 4..][..4], [1, 2, 3, 255]);
        assert_eq!(fitted[(64 * 128 + 79) * 4..][..4], [1, 2, 3, 255]);
        assert_eq!(fitted[(64 * 128 + 80) * 4..][..4], [0, 0, 0, 0]);
        // Прозрачная остаётся прозрачной; неверный вход — ошибка.
        assert!(resize_contain(&vec![0; 64 * 64 * 4], 64, 64, 16).unwrap().iter().all(|&b| b == 0));
        assert!(matches!(resize_contain(&solid, 256, 255, 128), Err(AssetError::Image(_))));
        assert!(matches!(resize_contain(&solid, 256, 256, 0), Err(AssetError::Image(_))));
    }
}
