//! «Открыть всю карту»: туман войны персонажа (`fogofwar`) открывается целиком при записи.
//! Синтетика и круг «прочитал — изменил — записал — прочитал» на копии сейва текущей сборки игры
//! (`сейвы-копии/песочница/patch27410447-2026-12-15`, копия во временную папку; нет папки — пропуск).

mod common;

use common::*;
use ens_save::fog::{self, HEADER, OPEN, SIDE};
use ens_save::io::{self, ModelWrite};
use ens_save::rules::NO_RULES;
use ens_save::{parse, DefaultCodec};
use std::fs;
use std::path::PathBuf;

const STAMP: &str = "2026-01-01_00-00-00";

/// Тело тумана: заголовок 13 байт (1..=13) и карта — половина закрыта, половина открыта.
fn fog_body() -> Vec<u8> {
    let mut b: Vec<u8> = (1..=HEADER as u8).collect();
    b.extend((0..SIDE * SIDE).map(|i| if i % 2 == 0 { 0 } else { OPEN }));
    b
}

fn file_with_fog(body: &[u8]) -> Vec<u8> {
    file(&[
        ("character_data", block(10, 3, Pack::Sized, &character_data("Тест", true))),
        ("player_character", block(9, 5, Pack::Sized, &character_full(9))),
        ("fogofwar", block(16, 1, Pack::Streaming, body)),
    ])
}

#[test]
fn reveal_opens_whole_map_and_keeps_everything_else() {
    let codec = DefaultCodec::default();
    let src = file_with_fog(&fog_body());
    let out = fog::reveal(&src, &codec).unwrap();
    assert!(fog::read(&out, &codec).unwrap().iter().all(|&b| b == OPEN));
    let (a, b) = (parse(&src).unwrap(), parse(&out).unwrap());
    // размер файла в заголовке меняется вместе с телом тумана; GUID слота и счётчик сохранений — те же
    assert_eq!(a.header.as_slice()[12..32], b.header.as_slice()[12..32]);
    for (x, y) in a.blocks.iter().zip(&b.blocks) {
        assert_eq!(x.head, y.head, "{}", x.name);
        if x.name == "fogofwar" {
            let body = unpacked(y.raw.as_slice());
            assert_eq!(&body[..HEADER], &fog_body()[..HEADER], "заголовок тела тумана тот же");
            // поточный кадр без размера, как у игры
            assert_eq!(ens_save::FrameMode::of_frame(&x.raw.as_slice()[14..]), ens_save::FrameMode::of_frame(&y.raw.as_slice()[14..]));
        } else {
            assert_eq!(x.raw, y.raw, "{} не тронут", x.name);
        }
    }
    // уже открыт — те же байты
    assert_eq!(fog::reveal(&out, &codec).unwrap(), out);
}

#[test]
fn reveal_refuses_unknown_fog() {
    let codec = DefaultCodec::default();
    // другой размер тела
    assert!(fog::reveal(&file_with_fog(&[0u8; 3000]), &codec).is_err());
    // блока нет
    let none = file(&[("player_character", block(9, 5, Pack::Sized, &character_full(9)))]);
    assert!(fog::reveal(&none, &codec).is_err());
}

#[test]
fn write_refuses_without_fog_and_leaves_file() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("character1.ksd");
    let bytes = file(&[("player_character", block(9, 5, Pack::Sized, &character_full(9)))]);
    fs::write(&p, &bytes).unwrap();
    let model = parse(&bytes).unwrap();
    let w = ModelWrite { path: &p, expect_sha: &io::sha256_hex(&bytes), model: &model, rules: &NO_RULES, reveal_fog: true };
    let e = io::write_one(w, &dir.path().join("bk"), STAMP).unwrap_err();
    assert!(e.starts_with("fog-failed|"), "{e}");
    assert_eq!(fs::read(&p).unwrap(), bytes);
    assert!(!dir.path().join("bk").exists(), "бэкапа нет: записи не было");
}

fn current_save() -> Option<PathBuf> {
    let dir = match std::env::var_os("ENS_SAVE_SANDBOX") {
        Some(v) => PathBuf::from(v),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../сейвы-копии/песочница"),
    }
    .join("patch27410447-2026-12-15");
    let c = dir.join("character0.ksd");
    if c.is_file() {
        Some(c)
    } else {
        eprintln!("пропуск: нет {}", c.display());
        None
    }
}

/// Прочитал — изменил (открыл туман) — записал с бэкапом — прочитал: туман открыт, остальное как было.
#[test]
fn real_save_reveal_round_trip() {
    let Some(src) = current_save() else { return };
    let codec = DefaultCodec::default();
    let orig = fs::read(&src).unwrap();
    let before = fog::read(&orig, &codec).unwrap();
    assert!(before.iter().any(|&b| b != OPEN), "в образце туман открыт не весь");
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("character0.ksd");
    fs::write(&p, &orig).unwrap();
    let root = dir.path().join("bk");

    let opened = io::open(&p, &["fogofwar".to_string()], true).unwrap();
    assert!(opened.problems.is_empty(), "{:?}", opened.problems);
    let model = opened.model.unwrap();
    let w = ModelWrite { path: &p, expect_sha: &opened.sha256, model: &model, rules: &NO_RULES, reveal_fog: true };
    let done = io::write_one(w, &root, STAMP).unwrap();
    // бэкап — точная копия файла до записи
    assert_eq!(fs::read(&done.backup).unwrap(), orig);
    let after = fs::read(&p).unwrap();
    assert_eq!(done.sha256, io::sha256_hex(&after));
    assert!(fog::read(&after, &codec).unwrap().iter().all(|&b| b == OPEN));
    // заново открывается программой, модель (всё, кроме тумана) та же
    let again = io::open(&p, &["fogofwar".to_string()], true).unwrap();
    assert!(again.problems.is_empty(), "{:?}", again.problems);
    let (a, b) = (parse(&orig).unwrap(), parse(&after).unwrap());
    assert_eq!(a.blocks.len(), b.blocks.len());
    for (x, y) in a.blocks.iter().zip(&b.blocks) {
        assert_eq!((&x.name, &x.head, &x.body), (&y.name, &y.head, &y.body));
        if x.name != "fogofwar" {
            assert_eq!(x.raw, y.raw, "{} не тронут", x.name);
        }
    }
    // второй раз — открывать нечего: файл не трогается, бэкапа нет
    let model2 = again.model.unwrap();
    let w2 = ModelWrite { path: &p, expect_sha: &again.sha256, model: &model2, rules: &NO_RULES, reveal_fog: true };
    let done2 = io::write_one(w2, &root, STAMP).unwrap();
    assert_eq!(done2.backup, "");
    assert_eq!(fs::read(&p).unwrap(), after);
    // исходник в песочнице не тронут
    assert_eq!(fs::read(&src).unwrap(), orig);
}
