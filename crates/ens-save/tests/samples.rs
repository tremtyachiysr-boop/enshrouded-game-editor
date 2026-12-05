//! Проверка на настоящих файлах сохранений (только чтение).
//! Папка: переменная `ENS_SAVE_SAMPLES`, по умолчанию `../../../сейвы-копии` от крейта.
//! Если папки нет, тесты пропускаются с сообщением.

use ens_save::{build, check, parse, Body};
use std::path::PathBuf;

fn samples_dir() -> Option<PathBuf> {
    let dir = match std::env::var_os("ENS_SAVE_SAMPLES") {
        Some(v) => PathBuf::from(v),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../сейвы-копии"),
    };
    if dir.is_dir() {
        Some(dir)
    } else {
        eprintln!("пропуск: нет папки с образцами {}", dir.display());
        None
    }
}

#[test]
fn every_sample_roundtrips_byte_for_byte() {
    let Some(dir) = samples_dir() else { return };
    let report = check::roundtrip_dir(&dir).unwrap();
    eprint!("{report}");
    assert!(report.files > 0, "в папке нет файлов сохранений");
    assert!(
        report.failures.is_empty(),
        "есть файлы, не прошедшие сверку"
    );
    assert_eq!(report.direct_ok, report.files);
    assert_eq!(report.json_ok, report.files);
    assert_eq!(report.unknown_items, 0);
    assert!(report.fallbacks.is_empty(), "описанный блок не разобрался");
}

#[test]
fn level_edit_on_every_character_sample() {
    let Some(dir) = samples_dir() else { return };
    let mut edited = 0;
    for path in check::list_saves(&dir).unwrap() {
        let bytes = std::fs::read(&path).unwrap();
        let before = parse(&bytes).unwrap();
        let mut model = before.clone();
        let mut target = None;
        for (i, block) in model.blocks.iter_mut().enumerate() {
            if let Body::Character(ch) = &mut block.body {
                ch.level += 1;
                target = Some(i);
            }
        }
        let Some(target) = target else { continue };
        let out = build(&bytes, &model).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let after = parse(&out).unwrap();
        assert_eq!(after.blocks.len(), before.blocks.len());
        for (i, (a, b)) in before.blocks.iter().zip(&after.blocks).enumerate() {
            if i == target {
                assert_eq!(b.body, model.blocks[i].body, "{}", path.display());
            } else {
                assert_eq!(a.raw, b.raw, "{}: блок {}", path.display(), a.name);
            }
        }
        assert_eq!(
            after.header.as_slice()[12..40],
            before.header.as_slice()[12..40]
        );
        edited += 1;
    }
    eprintln!("правка уровня проверена на {edited} файлах");
}

/// Сейв из отчёта об ошибке (покрашенные вещи): персонаж читается целиком, сборка без правок
/// даёт те же байты, краска сохраняется при правке. Файла нет — тест пропускается.
#[test]
fn painted_items_are_read() {
    let Some(dir) = samples_dir() else { return };
    let path = dir.join("чужие/issue1-Proxy1Nick/files/remote/character0.ksd");
    if !path.is_file() {
        eprintln!("пропуск: нет {}", path.display());
        return;
    }
    let bytes = std::fs::read(&path).unwrap();
    let model = parse(&bytes).unwrap();
    let ch = model
        .blocks
        .iter()
        .find_map(|b| match &b.body {
            Body::Character(ch) => Some(ch),
            _ => None,
        })
        .expect("player_character не разобран");
    let painted = ch
        .equipment
        .iter()
        .chain(&ch.main)
        .chain(&ch.extra)
        .filter(|i| matches!(i, ens_save::model::Item::Known(k) if k.color.is_some()))
        .count();
    assert!(painted > 0, "в образце есть покрашенные вещи");
    assert_eq!(build(&bytes, &model).unwrap(), bytes);

    let mut edited = model.clone();
    for block in &mut edited.blocks {
        if let Body::Character(ch) = &mut block.body {
            ch.level += 1;
        }
    }
    let out = build(&bytes, &edited).unwrap();
    let again = parse(&out).unwrap();
    let ch2 = again
        .blocks
        .iter()
        .find_map(|b| match &b.body {
            Body::Character(ch) => Some(ch),
            _ => None,
        })
        .unwrap();
    assert_eq!(ch2.main, ch.main);
    assert_eq!(ch2.equipment, ch.equipment);
    for i in ch.equipment.iter().chain(&ch.main).chain(&ch.extra) {
        if let ens_save::model::Item::Known(k) = i {
            if let Some(c) = k.color {
                eprintln!("покрашено: {} краска {} флаги {:?}", k.id, c, (k.level, k.durability.is_some(), k.upgrades.is_some()));
            }
        }
    }
    eprintln!("покрашенных вещей: {painted}");
}
