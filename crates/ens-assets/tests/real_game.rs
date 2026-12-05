//! Тесты на настоящей игре и эталонах. Запуск: `cargo test -p ens-assets -- --ignored`.
//! Пути: `ENS_GAME` (папка игры), `ENS_REFERENCE_ASSETS` (эталон текстур и шрифтов),
//! `ENS_REFERENCE_LOCA` (эталон строк). Файлы только читаются.
//! Полная попиксельная сверка всех текстур — команда `ens assets verify`; здесь выборка.
#![cfg(feature = "images")]

use std::path::PathBuf;

use ens_assets::image::{decode_png_rgba8, encode_webp, WebpPixels};
use ens_assets::texture::{decode_level_rgba8, level_raw_u16, TextureKind};
use ens_assets::ui::{manifest_json, plan_ui, FontEntry, UiEntry, UiTarget, UiTexture};
use ens_assets::{font, game, loca};
use ens_kfc::Archive;
use ens_reflect::{load_registry, TypeRegistry};

fn game_dir() -> PathBuf {
    std::env::var_os("ENS_GAME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\Enshrouded"))
}

fn project_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn reference_assets() -> PathBuf {
    std::env::var_os("ENS_REFERENCE_ASSETS")
        .map(PathBuf::from)
        .unwrap_or_else(|| project_root().join("данные-игры/ассеты"))
}

fn reference_loca() -> PathBuf {
    std::env::var_os("ENS_REFERENCE_LOCA")
        .map(PathBuf::from)
        .unwrap_or_else(|| project_root().join("данные-игры/локализация"))
}

fn open() -> (Archive, TypeRegistry) {
    let exe = std::fs::read(game_dir().join("enshrouded.exe")).expect("enshrouded.exe");
    (Archive::open(&game_dir()).expect("архив игры"), load_registry(&exe).expect("типы из exe"))
}

fn ui(archive: &Archive, reg: &TypeRegistry) -> (Vec<UiTexture>, Vec<UiEntry>) {
    let textures = game::ui_textures(archive, reg).expect("текстуры интерфейса");
    let plan = plan_ui(&textures).expect("имена файлов");
    (textures, plan)
}

fn level0(archive: &Archive, texture: &UiTexture) -> Vec<u8> {
    let content = game::read_content(&mut archive.reader(), &texture.desc.content).expect("содержимое");
    decode_level_rgba8(&texture.desc, &content, 0).expect("декодирование")
}

#[test]
#[ignore]
fn real_game_fonts_equal_reference() {
    let (archive, reg) = open();
    let (descriptor, keys) = game::fonts(&archive, &reg).unwrap();
    assert_eq!(descriptor, "9538a125-9b82-4857-b04e-9b448b3d0a33");
    assert_eq!(keys.len(), 28);
    let mut reader = archive.reader();
    let mut names = Vec::new();
    for (i, key) in keys.iter().enumerate() {
        let bytes = game::read_content(&mut reader, key).unwrap();
        let ext = font::font_extension(&bytes).unwrap();
        let theirs = std::fs::read(reference_assets().join(format!("fonts/{i}.{ext}"))).expect("шрифт эталона");
        assert!(bytes == theirs, "шрифт {i} отличается от эталона");
        names.push(font::postscript_name(&bytes).unwrap());
    }
    assert_eq!(names[0], "HarmoniqueDisplay-Regular");
    assert_eq!(names[10], "NotoSerif-Regular");
    assert_eq!(names[24], "HarmoniqueDisplay-Bold");
    assert_eq!(names[27], "NotoSerif-BoldItalic");
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 28, "PostScript-имена не повторяются");
}

#[test]
#[ignore]
fn real_game_manifest_equals_reference() {
    let (archive, reg) = open();
    let (textures, plan) = ui(&archive, &reg);
    assert_eq!(textures.len(), 5834);
    assert_eq!(plan.iter().filter(|e| matches!(e.target, UiTarget::File(_))).count(), 5831);
    let (descriptor, keys) = game::fonts(&archive, &reg).unwrap();
    let mut reader = archive.reader();
    let fonts: Vec<FontEntry> = keys
        .iter()
        .enumerate()
        .map(|(i, key)| {
            let bytes = game::read_content(&mut reader, key).unwrap();
            FontEntry {
                bytes: bytes.len() as u64,
                descriptor: descriptor.clone(),
                file: format!("fonts/{i}.{}", font::font_extension(&bytes).unwrap()),
                index: i as u32,
            }
        })
        .collect();
    let theirs = std::fs::read(reference_assets().join("manifest.json")).expect("manifest.json эталона");
    assert!(manifest_json(&fonts, &plan) == theirs, "manifest.json отличается от эталона");
    // Тёзки: вторая по порядку получает суффикс.
    let logos: Vec<&UiEntry> = plan.iter().filter(|e| e.name == "logo_keen").collect();
    assert_eq!(logos.len(), 2);
    assert_eq!(logos[0].target, UiTarget::File("ui/logo_keen.png".into()));
    assert_eq!(logos[1].target, UiTarget::File("ui/logo_keen_ee6edfff.png".into()));
}

#[test]
#[ignore]
fn real_game_texture_sample_equals_reference_pixels() {
    let (archive, reg) = open();
    let (textures, plan) = ui(&archive, &reg);
    let mut seen_formats = std::collections::BTreeSet::new();
    let mut checked = std::collections::BTreeMap::<String, u32>::new();
    for (i, (texture, entry)) in textures.iter().zip(&plan).enumerate() {
        let UiTarget::File(file) = &entry.target else { continue };
        let d = &texture.desc;
        // Выборка: каждая 40-я, первая каждого формата и все с размером не кратным 4 (кроме самых больших).
        let ragged = (d.width % 4 != 0 || d.height % 4 != 0) && d.width <= 512;
        if !(i % 40 == 0 || seen_formats.insert(d.format.clone()) || ragged) {
            continue;
        }
        let png = std::fs::read(reference_assets().join(file)).expect("PNG эталона");
        let (w, h, theirs) = decode_png_rgba8(&png).unwrap();
        assert_eq!((w, h), (d.width, d.height), "{file}");
        assert!(level0(&archive, texture) == theirs, "{file}: пиксели отличаются от эталона");
        *checked.entry(d.format.clone()).or_default() += 1;
    }
    let formats: Vec<&str> = checked.keys().map(String::as_str).collect();
    assert_eq!(formats, ["BC4_unorm_block", "BC5_unorm_block", "BC7_unorm_block", "R16_unorm", "R8G8B8A8_unorm"]);
    assert!(checked.values().sum::<u32>() >= 140, "{checked:?}");
}

#[test]
#[ignore]
fn real_game_height_map_keeps_16_bits() {
    let (archive, reg) = open();
    let (textures, _) = ui(&archive, &reg);
    let height = textures.iter().find(|t| t.desc.name == "_map_shader_parameters_baseHeight").expect("карта высот");
    assert_eq!((height.desc.width, height.desc.height, height.desc.format.as_str()), (1280, 1280, "R16_unorm"));
    let content = game::read_content(&mut archive.reader(), &height.desc.content).unwrap();
    let raw = level_raw_u16(&height.desc, &content, 0).unwrap();
    let rgba = decode_level_rgba8(&height.desc, &content, 0).unwrap();
    assert_eq!(raw.len(), 1280 * 1280);
    assert!(raw.iter().zip(rgba.chunks_exact(4)).all(|(&v, p)| p[0] == (v >> 8) as u8));
    assert!(raw.iter().any(|&v| v & 0xFF != 0), "младший байт несёт данные");
    // Одномерные градиенты читаются как картинка высотой 1.
    let gradient = textures.iter().find(|t| t.desc.name == "_map_shader_parameters_baseGradient").expect("градиент");
    assert_eq!((gradient.desc.kind, gradient.desc.width), (TextureKind::Tex1D, 151));
    assert_eq!(level0(&archive, gradient).len(), 151 * 4);
}

#[test]
#[ignore]
fn real_game_mip_levels_follow_each_other() {
    // Уровень i близок к усреднению 2×2 уровня i−1; при чтении «не с того места» разница 7–52.
    let (archive, reg) = open();
    let (textures, _) = ui(&archive, &reg);
    let mut reader = archive.reader();
    let (mut sum, mut count, mut used) = (0f64, 0f64, 0);
    for texture in textures.iter().filter(|t| t.desc.levels > 1 && t.desc.kind == TextureKind::Tex2D).step_by(60) {
        let d = &texture.desc;
        let content = game::read_content(&mut reader, &d.content).unwrap();
        let channels: &[usize] = match d.format.as_str() {
            "BC4_unorm_block" => &[0],
            "BC5_unorm_block" => &[0, 1],
            _ => &[0, 1, 2, 3],
        };
        let mut previous = decode_level_rgba8(d, &content, 0).unwrap();
        for level in 1..d.levels {
            let (pw, _, _) = d.level_dims(level - 1);
            let (w, h, _) = d.level_dims(level);
            let current = decode_level_rgba8(d, &content, level).unwrap();
            assert_eq!(current.len(), (w * h * 4) as usize);
            if w >= 4 && h >= 4 && pw == w * 2 {
                for y in 0..h as usize {
                    for x in 0..w as usize {
                        for &c in channels {
                            let at = |dx: usize, dy: usize| previous[((y * 2 + dy) * pw as usize + x * 2 + dx) * 4 + c] as u32;
                            let average = (at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4;
                            sum += (current[(y * w as usize + x) * 4 + c] as f64 - average as f64).abs();
                            count += 1.0;
                        }
                    }
                }
            }
            previous = current;
        }
        used += 1;
    }
    assert!(used >= 60, "текстур в выборке {used}");
    let mean = sum / count;
    assert!(mean < 6.0, "средняя разница канала между уровнями {mean:.2}");
}

#[test]
#[ignore]
fn real_game_localization_equals_reference() {
    let (archive, reg) = open();
    let languages = game::languages(&archive, &reg).unwrap();
    let names: Vec<&str> = languages.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, [
        "En_Us", "De_De", "Fr_Fr", "It_It", "Es_Es", "Ru_Ru", "Pl_Pl", "Ja_Jp", "Ko_Kr", "Pt_Br", "Th_Th", "Tr_Tr",
        "Zh_Cn", "Zh_Tw", "Uk_Ua"
    ]);
    let mut reader = archive.reader();
    let mut compared = 0;
    for (name, key) in &languages {
        let block = game::read_content(&mut reader, key).unwrap();
        let tags = loca::parse_language(&block).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(tags.len() >= 17_000, "{name}: строк {}", tags.len());
        assert!(tags.windows(2).all(|w| w[0].id < w[1].id), "{name}: id идут по возрастанию без повторов");
        let json = loca::write_json(&tags);
        if let Ok(theirs) = std::fs::read(reference_loca().join(format!("{name}.json"))) {
            assert!(json == theirs, "{name}.json отличается от эталона");
            compared += 1;
        }
    }
    assert!(compared >= 2, "эталон есть хотя бы для En_Us и Ru_Ru");
}

#[test]
#[ignore]
fn real_game_webp_equals_program_files() {
    // Файлы программы src/assets/ui/*.webp сделаны из одноимённых текстур: quality 90, alphaQuality 100.
    let (archive, reg) = open();
    let (textures, plan) = ui(&archive, &reg);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src/assets/ui");
    let mut same = 0;
    for file in std::fs::read_dir(&dir).expect("папка src/assets/ui") {
        let path = file.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("webp") {
            continue;
        }
        let name = path.file_stem().unwrap().to_str().unwrap();
        let wanted = UiTarget::File(format!("ui/{name}.png"));
        let at = plan.iter().position(|e| e.target == wanted).unwrap_or_else(|| panic!("нет текстуры {name}"));
        let d = &textures[at].desc;
        let rgba = level0(&archive, &textures[at]);
        let ours = encode_webp(WebpPixels::Rgba(&rgba), d.width, d.height, 90.0, 100).unwrap();
        assert!(ours == std::fs::read(&path).unwrap(), "{name}.webp отличается от файла программы");
        same += 1;
    }
    assert!(same >= 60, "сверено файлов: {same}");
}
