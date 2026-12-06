//! Патч игры 27063612: `character_data` версии 4 и `player_character` версии 6.
//!
//! Первая часть — на маленьких файлах, собранных по описанию формата. Вторая — на копиях
//! настоящих сохранений (только чтение, правки — на копии во временной папке). Папка образцов:
//! переменная `ENS_SAVE_PATCH`, по умолчанию
//! `../../../сейвы-копии/песочница/патч-27063612-1202-1637` от крейта. Если папки нет, эти
//! тесты пропускаются с сообщением.

mod common;

use common::*;
use ens_save::{
    build, check, io, parse, Body, Bytes, Character, CharacterData, Directory, Item, SaveError,
    SaveModel,
};
use std::fs;
use std::path::PathBuf;

const STAMP: &str = "2026-01-01_00-00-00";
const TAIL_V6: [u8; 30] = [
    2, 0, 3, 0, 0, 0x85, 0x42, 0xD9, 0x95, 0xB0, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFB,
    0x57, 0xBB, 0x0B, 0, 0, 0, 0,
];

fn character(model: &SaveModel) -> &Character {
    model
        .blocks
        .iter()
        .find_map(|b| match &b.body {
            Body::Character(c) => Some(c),
            _ => None,
        })
        .expect("блок персонажа не разобран")
}

fn character_mut(model: &mut SaveModel) -> &mut Character {
    model
        .blocks
        .iter_mut()
        .find_map(|b| match &mut b.body {
            Body::Character(c) => Some(c),
            _ => None,
        })
        .expect("блок персонажа не разобран")
}

fn data(model: &SaveModel) -> &CharacterData {
    model
        .blocks
        .iter()
        .find_map(|b| match &b.body {
            Body::CharacterData(c) => Some(c),
            _ => None,
        })
        .expect("блок character_data не разобран")
}

fn data_mut(model: &mut SaveModel) -> &mut CharacterData {
    model
        .blocks
        .iter_mut()
        .find_map(|b| match &mut b.body {
            Body::CharacterData(c) => Some(c),
            _ => None,
        })
        .expect("блок character_data не разобран")
}

fn version(model: &SaveModel, name: &str) -> u32 {
    let block = model.blocks.iter().find(|b| b.name == name).unwrap();
    read_u32(block.head.as_slice(), 10)
}

fn is_typed(model: &SaveModel, name: &str) -> bool {
    let block = model.blocks.iter().find(|b| b.name == name).unwrap();
    !matches!(block.body, Body::Opaque {})
}

// ------------------------------------------------------------ файлы по описанию формата

/// `character_data` версии 4: раскладка версии 3 и один байт в конце.
fn data_v4(full: bool) -> Vec<u8> {
    let mut d = character_data("Тест", full);
    d.push(0);
    d
}

/// `player_character` версии 6: маска `mask`, две записи экипировки, числа `refs`,
/// каталог `05 K tag M`, контейнер A (2 записи), контейнер B (1 запись при `extra`), хвост 30 байт.
fn character_v6(mask: u32, refs: &[u16], extra: bool) -> Vec<u8> {
    let mut d = character_start(9);
    let at = d.len() - 4;
    d[at..].copy_from_slice(&mask.to_le_bytes());
    d.extend(equipment());
    for &r in refs {
        u16le(&mut d, r);
    }
    d.extend_from_slice(&[5, 2, if extra { 4 } else { 0 }, u8::from(extra)]);
    d.extend(item(0, ITEM_WOOD, 40, 0x00, &[]));
    d.extend(item(17, ITEM_SWORD, 1, 0x11, &[7, 3, 2]));
    if extra {
        d.extend(item(2, ITEM_BOW, 1, 0x11, &[5, 2, 0]));
    }
    d.extend_from_slice(&TAIL_V6);
    d
}

fn file_v(data_version: u32, data: &[u8], char_version: u32, ch: &[u8]) -> Vec<u8> {
    file(&[
        ("character_data", block(10, data_version, Pack::Sized, data)),
        ("player_character", block(9, char_version, Pack::Sized, ch)),
        ("fogofwar", block(16, 1, Pack::Streaming, &[0x5A; 3000])),
    ])
}

#[test]
fn v4_and_v6_are_typed_and_roundtrip() {
    for full in [false, true] {
        let bytes = file_v(4, &data_v4(full), 6, &character_v6(0x000B_0500, &[16, 15, 0], true));
        let model = parse(&bytes).unwrap();
        assert!(is_typed(&model, "character_data") && is_typed(&model, "player_character"));
        assert_eq!(build(&bytes, &model).unwrap(), bytes);

        let cd = data(&model);
        assert_eq!((cd.name.as_str(), cd.extra.as_slice()), ("Тест", &[0u8][..]));
        assert_eq!(cd.place.is_some(), full);

        let ch = character(&model);
        assert_eq!((ch.level, ch.equip_mask), (9, 0x000B_0500));
        assert_eq!(ch.directory, Some(Directory::Wide { refs: vec![16, 15, 0], tag: 4 }));
        assert_eq!((ch.equipment.len(), ch.main.len(), ch.extra.len()), (2, 2, 1));
        assert_eq!(ch.tail.as_slice(), &TAIL_V6);
    }
}

#[test]
fn v6_directory_kinds_follow_the_mask() {
    let cases: [(u32, &[u16], bool, Directory); 5] = [
        (0x500, &[], false, Directory::Short),
        (0x0003_0500, &[14, 13], true, Directory::Long { t: 14, x: 13, tag: 4 }),
        (0x0003_0500, &[14, 13], false, Directory::Long { t: 14, x: 13, tag: 0 }),
        (0x0003_0500, &[0x0100, 13], true, Directory::Wide { refs: vec![0x0100, 13], tag: 4 }),
        (0x0008_0500, &[7], false, Directory::Wide { refs: vec![7], tag: 0 }),
    ];
    for (mask, refs, extra, want) in cases {
        let body = character_v6(mask, refs, extra);
        let bytes = file_v(4, &data_v4(false), 6, &body);
        let mut model = parse(&bytes).unwrap();
        assert_eq!(character(&model).directory, Some(want), "маска {mask:#X}");
        assert_eq!(build(&bytes, &model).unwrap(), bytes);

        // Правка уровня: блок пересобирается и читается обратно.
        character_mut(&mut model).level = 25;
        let out = build(&bytes, &model).unwrap();
        let back = parse(&out).unwrap();
        assert_eq!(character(&back), character(&model));
        let mut want_body = body.clone();
        want_body[58..62].copy_from_slice(&25u32.to_le_bytes());
        assert_eq!(unpacked(back.blocks[1].raw.as_slice()), want_body);
        assert_eq!(back.blocks[1].head, model.blocks[1].head);
        assert_eq!(back.blocks[0].raw, model.blocks[0].raw);
    }
}

#[test]
fn v6_new_character_has_no_directory() {
    let mut body = character_start(1);
    let at = body.len() - 4;
    body[at..].copy_from_slice(&0x100u32.to_le_bytes());
    body.extend(item(0, ITEM_PANTS, 1, 0x00, &[]));
    body.extend_from_slice(&[0; 26]);
    let bytes = file_v(4, &data_v4(false), 6, &body);
    let model = parse(&bytes).unwrap();
    let ch = character(&model);
    assert_eq!((ch.directory.clone(), ch.equipment.len(), ch.tail.len()), (None, 1, 26));
    assert_eq!(build(&bytes, &model).unwrap(), bytes);
}

/// Тело версии 6 с дополнительными записями эффектов (id, 16 байт, вид, остаток) в начале списка.
fn with_effects(mut body: Vec<u8>, extra: &[(u16, &[u8])]) -> Vec<u8> {
    const COUNT_AT: usize = 80; // префикс 66, счётчик навыков 4, два навыка по 5
    let n = read_u32(&body, COUNT_AT) + extra.len() as u32;
    body[COUNT_AT..COUNT_AT + 4].copy_from_slice(&n.to_le_bytes());
    let mut add = Vec::new();
    for (i, (kind, rest)) in extra.iter().enumerate() {
        u32le(&mut add, 0xFE11_0000 + i as u32);
        add.extend_from_slice(&[0x77; 16]);
        u16le(&mut add, *kind);
        add.extend_from_slice(rest);
    }
    body.splice(COUNT_AT + 4..COUNT_AT + 4, add);
    body
}

#[test]
fn v6_unknown_effect_kind_is_kept_as_is() {
    let base = character_v6(0x000B_0500, &[16, 15, 0], true);
    // Маска 0x2C = бит 0x20 (длина поля неизвестна) + 0x04 (4) + 0x08 (1); 0x30 = 0x20 + 0x10 (8);
    // 0x06 = 0x02 + 0x04 — известные биты в новом сочетании.
    let one: &[(u16, &[u8])] = &[(0x2C, &[1, 2, 3, 4, 5, 6, 7])];
    let two: &[(u16, &[u8])] = &[(0x2C, &[9; 13]), (0x2C, &[8; 13])];
    let mixed: &[(u16, &[u8])] = &[(0x2C, &[7; 58]), (0x30, &[6; 61]), (0x06, &[5; 8])];
    for extra in [one, two, mixed] {
        let bytes = file_v(4, &data_v4(false), 6, &with_effects(base.clone(), extra));
        let mut model = parse(&bytes).unwrap();
        let why = ens_save::opaque_reasons(&bytes, &ens_save::DefaultCodec::default()).unwrap();
        assert!(matches!(&why[..], [(name, w)] if name == "player_character" && w.contains("подобрана")), "{why:?}");
        let ch = character(&model);
        assert_eq!(ch.effects.len(), 3 + extra.len());
        for (e, (kind, rest)) in ch.effects.iter().zip(extra) {
            assert_eq!((e.kind, e.rest.as_slice()), (*kind, *rest));
        }
        // остальное прочитано так же, как без этих записей
        assert_eq!((ch.equipment.len(), ch.main.len(), ch.extra.len()), (2, 2, 1));
        assert_eq!(build(&bytes, &model).unwrap(), bytes);

        // правка уровня проходит, запись незнакомого вида остаётся байт в байт
        character_mut(&mut model).level = 25;
        let back = parse(&build(&bytes, &model).unwrap()).unwrap();
        assert_eq!(character(&back), character(&model));

        // саму запись менять нельзя
        let mut changed = model.clone();
        character_mut(&mut changed).effects[0].rest = Bytes::from(vec![0u8; 7]);
        assert!(build(&bytes, &changed).is_err());
        let mut added = model.clone();
        let copy = character(&added).effects[0].clone();
        character_mut(&mut added).effects.push(ens_save::Effect { id: 1, ..copy });
        assert!(build(&bytes, &added).is_err());
    }
}

#[test]
fn v6_unknown_effect_last_in_the_list_and_item_edit() {
    // Запись незнакомого вида — последняя, сразу перед маской: длину подтверждает только остаток блока.
    let start = character_start(9).len();
    let mut body = character_v6(0x000B_0500, &[16, 15, 0], true);
    body[80..84].copy_from_slice(&4u32.to_le_bytes());
    let mut last = Vec::new();
    u32le(&mut last, 0xFE11_0000);
    last.extend_from_slice(&[0x77; 16]);
    u16le(&mut last, 0x2C);
    last.extend_from_slice(&[0xC1; 5 + 53]);
    body.splice(start - 4..start - 4, last.clone());
    let bytes = file_v(4, &data_v4(false), 6, &body);
    let mut model = parse(&bytes).unwrap();
    let ch = character(&model);
    assert_eq!((ch.effects.len(), ch.effects[3].kind, ch.effects[3].rest.len()), (4, 0x2C, 58));
    assert_eq!((ch.equip_mask, ch.equipment.len(), ch.main.len(), ch.extra.len()), (0x000B_0500, 2, 2, 1));
    assert_eq!(build(&bytes, &model).unwrap(), bytes);

    // Длина поля подобрана, а не известна: всё после навыков заморожено.
    assert!(ch.frozen.is_some());
    // Правка уровня: в блоке меняется только байт уровня, остаток — байт в байт.
    character_mut(&mut model).level = 10;
    let out = build(&bytes, &model).unwrap();
    let got = unpacked(parse(&out).unwrap().blocks[1].raw.as_slice());
    let diff: Vec<usize> = (0..body.len()).filter(|&i| body[i] != got[i]).collect();
    assert_eq!(got.len(), body.len());
    assert_eq!(diff, [58]);
    let at = start - 4;
    assert_eq!(&got[at..at + last.len()], &last[..]);
    // Правка предмета отклоняется.
    let mut item_edit = model.clone();
    let Item::Known(wood) = &mut character_mut(&mut item_edit).main[0] else { panic!("предмет не разобран") };
    assert_eq!(wood.count, 40);
    wood.count = 41;
    assert!(build(&bytes, &item_edit).is_err());

    // список эффектов с такой записью заморожен: ни удалить, ни переставить, ни убрать соседнюю
    for edit in [0usize, 1, 2] {
        let mut m = model.clone();
        let e = &mut character_mut(&mut m).effects;
        match edit {
            0 => drop(e.remove(3)),
            1 => e.swap(0, 3),
            _ => drop(e.remove(0)),
        }
        assert!(build(&bytes, &m).is_err(), "правка {edit}");
    }
}

#[test]
fn v6_unknown_effect_kind_without_one_answer_stays_unread() {
    // Новый персонаж: после экипировки только нули — длина записи подходит не одна.
    // Запись незнакомого вида — последняя в списке, сразу перед маской.
    let mut fresh = character_start(1);
    let at = fresh.len() - 4;
    fresh[80..84].copy_from_slice(&4u32.to_le_bytes());
    let mut last = Vec::new();
    u32le(&mut last, 0xFE11_0000);
    last.extend_from_slice(&[0x77; 16]);
    u16le(&mut last, 0x2C);
    last.extend_from_slice(&[0, 0, 0]);
    fresh.splice(at..at, last);
    let at = fresh.len() - 4;
    fresh[at..].copy_from_slice(&0x100u32.to_le_bytes());
    fresh.extend(item(0, ITEM_PANTS, 1, 0x00, &[]));
    fresh.extend_from_slice(&[0; 26]);
    // Версия 5 длину не подбирает. Слишком длинное поле, запись короче известных полей, поле
    // одного бита разной длины в двух записях, два незнакомых бита, бит вне ожидаемых — тоже.
    let v6 = character_v6(0x000B_0500, &[16, 15, 0], true);
    let long = [0xAB; 5 + 81];
    let cases: [(u32, Vec<u8>); 9] = [
        (6, fresh),
        (5, with_effects(character_full(9), &[(0x2C, &[1, 2, 3, 4, 5, 6])])),
        // бит 0x01 известен только для версии 6
        (5, with_effects(character_full(9), &[(0x0D, &[1, 2, 3, 4, 5, 6])])),
        (6, with_effects(v6.clone(), &[(0x2C, &long)])),
        (6, with_effects(v6.clone(), &[(0x2C, &[1, 2])])),
        (6, with_effects(v6.clone(), &[(0x2C, &[1; 6]), (0x2C, &[3; 7])])),
        (6, with_effects(v6.clone(), &[(0x2C, &[1; 7]), (0x30, &[3; 9])])),
        (6, with_effects(v6.clone(), &[(0x6C, &[1; 9])])),
        (6, with_effects(v6, &[(0x0140, &[1, 2, 3])])),
    ];
    for (version, body) in cases {
        let data = if version == 6 { data_v4(false) } else { character_data("Тест", true) };
        let bytes = file_v(if version == 6 { 4 } else { 3 }, &data, version, &body);
        let model = parse(&bytes).unwrap();
        // начало блока прочитано, после навыков ничего не показано, остаток заморожен
        let ch = character(&model);
        assert!(ch.frozen.is_some());
        assert!(ch.effects.is_empty() && ch.equipment.is_empty() && ch.main.is_empty() && ch.directory.is_none());
        assert_eq!(ch.skills.len(), 2);
        assert_eq!(build(&bytes, &model).unwrap(), bytes);
    }
}

/// Две вещи в одной ячейке уже в файле: остальное менять можно, сам контейнер — нет; завести
/// такой дубль правкой нельзя.
#[test]
fn slot_disorder_from_the_file_is_kept_but_not_made() {
    let clean = file_v(4, &data_v4(false), 6, &character_v6(0x000B_0500, &[16, 15, 0], true));
    // контейнер A: ячейки 0 и 17; вторую вещь ставим в ячейку 0
    let mut body = character_v6(0x000B_0500, &[16, 15, 0], true);
    let sword = item(17, ITEM_SWORD, 1, 0x11, &[7, 3, 2]);
    let at = body.windows(sword.len()).position(|w| w == sword).unwrap();
    body[at] = 0;
    let bytes = file_v(4, &data_v4(false), 6, &body);
    let mut model = parse(&bytes).unwrap();
    let ch = character(&model);
    assert!(ch.frozen.is_none());
    assert_eq!(ch.main.len(), 2);
    assert_eq!(build(&bytes, &model).unwrap(), bytes);
    // правка уровня проходит
    character_mut(&mut model).level = 30;
    let back = parse(&build(&bytes, &model).unwrap()).unwrap();
    assert_eq!(character(&back), character(&model));
    // правка вещи в этом контейнере — нет
    let mut edit = model.clone();
    let Item::Known(wood) = &mut character_mut(&mut edit).main[0] else { panic!("предмет не разобран") };
    wood.count = 41;
    assert!(build(&bytes, &edit).is_err());
    // в чистом файле завести дубль нельзя
    let mut made = parse(&clean).unwrap();
    let Item::Known(second) = &mut character_mut(&mut made).main[1] else { panic!("предмет не разобран") };
    second.slot = 0;
    assert!(build(&clean, &made).is_err());
}

#[test]
fn version_and_layout_must_match() {
    let v5 = character_full(9);
    let v6 = character_v6(0x000B_0500, &[16, 15, 0], true);
    // (версия character_data, тело, версия player_character, тело). Неописанная версия — блок
    // не разобран. Чужая раскладка: у `character_data` лишний байт в конце хранится как есть, а
    // недостающий — блок не разобран; у `player_character` начало читается, остаток заморожен.
    // Файл в любом случае собирается байт в байт.
    let cases = [
        (3, data_v4(true), 5, v6.clone(), true, true),
        (4, character_data("Тест", true), 6, v5.clone(), false, true),
        (5, data_v4(true), 7, v6.clone(), false, false),
    ];
    for (dv, d, cv, c, data_typed, char_typed) in cases {
        let bytes = file_v(dv, &d, cv, &c);
        let model = parse(&bytes).unwrap();
        assert_eq!(is_typed(&model, "character_data"), data_typed, "character_data версии {dv}");
        assert_eq!(is_typed(&model, "player_character"), char_typed, "player_character версии {cv}");
        if char_typed {
            let ch = character(&model);
            assert!(ch.frozen.is_some() && ch.main.is_empty() && ch.equipment.is_empty());
        }
        assert_eq!(build(&bytes, &model).unwrap(), bytes);
    }
    // Хвост версии 6 короче или длиннее 30 байт; число записей экипировки не по маске.
    let mut short_tail = v6.clone();
    short_tail.truncate(v6.len() - 8);
    let mut long_tail = v6.clone();
    long_tail.push(0);
    let wrong_mask = character_v6(0x000B_0100, &[16, 15, 0], true);
    for body in [short_tail, long_tail, wrong_mask] {
        let bytes = file_v(4, &data_v4(false), 6, &body);
        let model = parse(&bytes).unwrap();
        let ch = character(&model);
        assert!(ch.frozen.is_some() && ch.main.is_empty() && ch.equipment.is_empty());
        assert_eq!((ch.level, ch.skills.len()), (9, 2));
        assert_eq!(build(&bytes, &model).unwrap(), bytes);
    }
}

#[test]
fn v4_and_v6_guards() {
    let bytes = file_v(4, &data_v4(true), 6, &character_v6(0x000B_0500, &[16, 15, 0], true));
    let base = parse(&bytes).unwrap();
    let refused = |edit: &dyn Fn(&mut SaveModel), what: &str| {
        let mut model = base.clone();
        edit(&mut model);
        match build(&bytes, &model) {
            Err(SaveError::Block { reason, .. }) => assert!(reason.contains(what), "{reason}"),
            other => panic!("ожидался отказ «{what}», получено {other:?}"),
        }
    };
    refused(&|m| data_mut(m).extra = Bytes(vec![1]), "после завершающего числа");
    refused(&|m| data_mut(m).extra = Bytes(Vec::new()), "после завершающего числа");
    refused(&|m| character_mut(m).tail.0.truncate(22), "хвост");
    refused(
        &|m| character_mut(m).directory = Some(Directory::Wide { refs: vec![16, 15, 1], tag: 4 }),
        "каталог",
    );
    refused(
        &|m| character_mut(m).directory = Some(Directory::Long { t: 16, x: 15, tag: 4 }),
        "каталог",
    );
    refused(&|m| character_mut(m).equip_mask = 0x0003_0500, "маска экипировки");

    // Имя в character_data версии 4 правится, байт в конце остаётся.
    let mut model = base.clone();
    data_mut(&mut model).name = "Новое имя".into();
    let back = parse(&build(&bytes, &model).unwrap()).unwrap();
    assert_eq!(data(&back), data(&model));
    let mut want = character_data("Новое имя", true);
    want.push(0);
    assert_eq!(unpacked(back.blocks[0].raw.as_slice()), want);
}

// ------------------------------------------------------------ настоящие сохранения (копии)

fn patch_dir() -> Option<PathBuf> {
    let dir = match std::env::var_os("ENS_SAVE_PATCH") {
        Some(v) => PathBuf::from(v),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../сейвы-копии/песочница/патч-27063612-1202-1637"),
    };
    if dir.join("character0.ksd").is_file() {
        Some(dir)
    } else {
        eprintln!("пропуск: нет образцов патча в {}", dir.display());
        None
    }
}

#[test]
fn every_patch_sample_roundtrips_byte_for_byte() {
    let Some(dir) = patch_dir() else { return };
    let report = check::roundtrip_dir(&dir).unwrap();
    eprint!("{report}");
    assert!(report.files >= 50, "файлов в папке патча: {}", report.files);
    assert!(report.failures.is_empty(), "есть файлы, не прошедшие сверку");
    assert_eq!(report.direct_ok, report.files);
    assert_eq!(report.json_ok, report.files);
    assert_eq!(report.unknown_items, 0);
    assert!(report.fallbacks.is_empty(), "описанный блок не разобрался");
    for name in ["character_data", "player_character"] {
        let (typed, opaque) = report.by_name[name];
        assert!(typed > 0 && opaque == 0, "{name}: типизировано {typed}, не разобрано {opaque}");
    }
}

#[test]
fn patch_samples_are_typed_in_both_versions() {
    let Some(dir) = patch_dir() else { return };
    let mut seen = std::collections::BTreeMap::new();
    let files = (0..10)
        .flat_map(|i| {
            [
                format!("backup/character0.ksd.backup-{i}"),
                format!("backup/character1.ksd.backup-{i}"),
            ]
        })
        .chain(["character0.ksd".to_string()]);
    for rel in files {
        let model = parse(&fs::read(dir.join(&rel)).unwrap()).unwrap();
        let versions = (version(&model, "character_data"), version(&model, "player_character"));
        assert!(matches!(versions, (3, 5) | (4, 6)), "{rel}: версии {versions:?}");
        let (cd, ch) = (data(&model), character(&model));
        if versions == (4, 6) {
            assert_eq!(cd.name, "SergeiRomanovi4", "{rel}");
            assert_eq!(cd.extra.as_slice(), &[0], "{rel}");
            assert_eq!(ch.tail.len(), 30, "{rel}");
            assert_eq!((ch.equip_mask & 0xFFFF).count_ones() as usize, ch.equipment.len(), "{rel}");
            let refs = match ch.directory.as_ref().expect(&rel) {
                Directory::Short => 0,
                Directory::Long { .. } => 2,
                Directory::Wide { refs, .. } => refs.len(),
            };
            assert_eq!((ch.equip_mask >> 16).count_ones() as usize, refs, "{rel}");
        } else {
            assert!(cd.extra.is_empty(), "{rel}");
            assert!(ch.directory.is_none() || ch.tail.len() == 22, "{rel}");
        }
        *seen.entry(versions).or_insert(0) += 1;
    }
    // Новые версии: текущий файл и бэкапы 0..4 первого персонажа.
    assert_eq!(seen[&(4, 6)], 6, "{seen:?}");
    assert_eq!(seen[&(3, 5)], 15, "{seen:?}");
    // В бэкапе 4 взведён бит 19 маски: перед каталогом три числа.
    let model = parse(&fs::read(dir.join("backup/character0.ksd.backup-4")).unwrap()).unwrap();
    assert_eq!(character(&model).equip_mask, 0x000B_FFFF);
    assert_eq!(
        character(&model).directory,
        Some(Directory::Wide { refs: vec![16, 15, 0], tag: 4 })
    );
}

#[test]
fn patch_summary_reads_name_and_level() {
    let Some(dir) = patch_dir() else { return };
    let path = dir.join("character0.ksd");
    let summary = io::summary(&path).unwrap();
    assert_eq!((summary.name.as_str(), summary.level), ("SergeiRomanovi4", 6));
    let opened = io::open(&path, &[], true).unwrap();
    assert!(opened.problems.is_empty(), "{:?}", opened.problems);
}

/// Правки на копии во временной папке: уровень, ранг навыка, количество и прочность предметов,
/// новый предмет в инвентаре, имя. Запись через `io::write_model`, затем повторный разбор.
#[test]
fn patch_edits_are_written_and_read_back() {
    let Some(dir) = patch_dir() else { return };
    for rel in ["character0.ksd", "backup/character0.ksd.backup-4"] {
        let original = fs::read(dir.join(rel)).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("character0.ksd");
        fs::write(&path, &original).unwrap();
        let root = tmp.path().join("bk");

        let opened = io::open(&path, &[], true).unwrap();
        let before = opened.model.unwrap();
        let mut model = before.clone();

        let ch = character_mut(&mut model);
        ch.level += 3;
        ch.skills[0].rank = 1;
        let Item::Known(first) = &mut ch.main[0] else { panic!("{rel}: запись не разобрана") };
        first.count = 77;
        let worn = ch
            .equipment
            .iter_mut()
            .find_map(|i| match i {
                Item::Known(it) => it.durability.as_mut(),
                Item::Unknown { .. } => None,
            })
            .expect("в экипировке нет предмета с прочностью");
        worn.current = worn.max - 1;
        // Новый предмет в свободном слоте контейнера A: копия первой записи.
        let used: Vec<u8> = ch
            .main
            .iter()
            .map(|i| match i {
                Item::Known(it) => it.slot,
                Item::Unknown { .. } => panic!("{rel}: запись не разобрана"),
            })
            .collect();
        let free = (0..40u8).find(|s| !used.contains(s)).unwrap();
        let Item::Known(mut added) = ch.main[0].clone() else { unreachable!() };
        added.slot = free;
        added.count = 5;
        let at = used.iter().position(|&s| s > free).unwrap_or(used.len());
        ch.main.insert(at, Item::Known(added));
        data_mut(&mut model).name = "Проверка".into();

        let done = io::write_model(&path, &opened.sha256, &model, &root, STAMP).unwrap();
        assert_eq!(fs::read(&done.backup).unwrap(), original, "{rel}");

        let back = io::open(&path, &[], true).unwrap();
        assert!(back.problems.is_empty(), "{rel}: {:?}", back.problems);
        assert_eq!(back.sha256, done.sha256);
        let after = back.model.unwrap();
        assert_eq!(after, done.model);
        assert_eq!(character(&after), character(&model), "{rel}");
        assert_eq!(data(&after), data(&model), "{rel}");
        let summary = io::summary(&path).unwrap();
        assert_eq!(
            (summary.name.as_str(), summary.level),
            ("Проверка", character(&before).level + 3)
        );
        // Заголовки блоков (тип, версия) и остальные блоки не изменились.
        for (a, b) in before.blocks.iter().zip(&after.blocks) {
            assert_eq!(a.head, b.head, "{rel}: {}", a.name);
            if !matches!(a.name.as_str(), "character_data" | "player_character") {
                assert_eq!(a.raw, b.raw, "{rel}: {}", a.name);
            }
        }
        assert_eq!(
            (version(&after, "character_data"), version(&after, "player_character")),
            (4, 6)
        );
        // Неизменяемые части новых версий остались байт в байт.
        assert_eq!(data(&after).extra, data(&before).extra);
        assert_eq!(character(&after).tail, character(&before).tail);
        assert_eq!(character(&after).directory, character(&before).directory);
        // Исходник в папке образцов не тронут.
        assert_eq!(fs::read(dir.join(rel)).unwrap(), original);
    }
}

/// Файлы, записанные сборкой 27063612: текущие и бэкапы 0..4. Все блоки, для которых есть
/// разбор, типизированы; версии содержимого — те, что пишет эта сборка.
#[test]
fn files_written_by_the_current_game_have_all_typed_blocks() {
    let Some(dir) = patch_dir() else { return };
    let typed = [
        ("character_data", 4),
        ("player_character", 6),
        ("voiceover", 1),
        ("player_knowledge", 100),
        ("world_knowledge", 100),
    ];
    let mut count = std::collections::BTreeMap::new();
    for stem in ["character0", "world0", "global"] {
        let files = (0..5)
            .map(|i| format!("backup/{stem}.ksd.backup-{i}"))
            .chain([format!("{stem}.ksd")]);
        for rel in files {
            let bytes = fs::read(dir.join(&rel)).unwrap();
            let model = parse(&bytes).unwrap();
            assert_eq!(build(&bytes, &model).unwrap(), bytes, "{rel}");
            assert!(io::open(&dir.join(&rel), &[], false).unwrap().problems.is_empty(), "{rel}");
            for (name, want) in typed {
                if model.blocks.iter().any(|b| b.name == name) {
                    assert_eq!(version(&model, name), want, "{rel}: {name}");
                    assert!(is_typed(&model, name), "{rel}: {name} не разобран");
                    *count.entry(name).or_insert(0) += 1;
                }
            }
            if stem == "character0" {
                assert_eq!(model.blocks.len(), 5, "{rel}");
                assert_eq!(model.blocks.iter().filter(|b| !matches!(b.body, Body::Opaque {})).count(), 4);
            }
        }
    }
    for (name, _) in typed {
        assert_eq!(count.get(name), Some(&6), "{name}: {count:?}");
    }
}
