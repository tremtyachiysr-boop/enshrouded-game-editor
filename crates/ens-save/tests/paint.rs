//! Краска вещи (замечание ревью 1.1): ядро пишет только краску из красок игры. Недопустимая краска
//! отклоняется понятным кодом `bad-paint`, файл не меняется. Краска, которая уже лежала в сейве у
//! того же предмета, остаётся как была, байт в байт (чужое значение не «чиним»).
mod common;

use common::*;
use ens_save::io::{self, ModelWrite};
use ens_save::model::Item;
use ens_save::rules::{Rules, NO_RULES};
use ens_save::{build_with_rules, parse, payload, Body, SaveModel};

/// Краска игры (в настоящем справочнике — предмет категории ColorPalette).
const PAINT: u32 = 0x0600_0001;
const OTHER_PAINT: u32 = 0x0600_0002;
/// Значение, которого нет среди красок игры (мод, чужой редактор).
const FOREIGN: u32 = 0xDEAD_BEEF;

fn codec() -> ens_save::DefaultCodec {
    ens_save::DefaultCodec::default()
}

fn game() -> Rules {
    Rules::with_paints([PAINT, OTHER_PAINT])
}

/// Изменить экипировку: штаны (запись 0 экипировки) — `f`.
fn with_pants(model: &SaveModel, f: impl Fn(&mut ens_save::model::KnownItem)) -> SaveModel {
    let mut m = model.clone();
    for b in &mut m.blocks {
        if let Body::Character(ch) = &mut b.body {
            if let Item::Known(it) = &mut ch.equipment[0] {
                f(it);
            }
        }
    }
    m
}

fn pants_color(bytes: &[u8]) -> Option<u32> {
    let m = parse(bytes).unwrap();
    m.blocks.iter().find_map(|b| match &b.body {
        Body::Character(ch) => match &ch.equipment[0] {
            Item::Known(it) => Some(it.color),
            Item::Unknown { .. } => None,
        },
        _ => None,
    })?
}

/// Файл, где у штанов уже лежит чужая краска (как если бы её записал мод).
fn foreign_painted() -> Vec<u8> {
    let bytes = character_file();
    let m = with_pants(&parse(&bytes).unwrap(), |it| it.color = Some(FOREIGN));
    build_with_rules(&bytes, &m, &codec(), &Rules::with_paints([FOREIGN])).unwrap()
}

#[test]
fn game_paint_is_written() {
    let bytes = character_file();
    let m = with_pants(&parse(&bytes).unwrap(), |it| it.color = Some(PAINT));
    let out = io::build_checked_with(&bytes, &m, &game()).unwrap();
    assert_eq!(pants_color(&out), Some(PAINT));
}

#[test]
fn foreign_paint_is_refused_and_file_untouched() {
    let bytes = character_file();
    let m = with_pants(&parse(&bytes).unwrap(), |it| it.color = Some(FOREIGN));
    let err = io::build_checked_with(&bytes, &m, &game()).unwrap_err();
    assert!(err.starts_with("bad-paint|"), "{err}");
    // без списка красок игры новую краску проверить нельзя — тоже отказ
    assert!(io::build_checked(&bytes, &m).unwrap_err().starts_with("bad-paint|"));

    // запись в файл: отказ, файл тот же, бэкапа нет
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("character0.ksd");
    let root = dir.path().join("backups");
    std::fs::write(&path, &bytes).unwrap();
    let sha = io::sha256_hex(&bytes);
    let err = io::write_model_with(&path, &sha, &m, &game(), &root, "2026-12-22_12-00-00").unwrap_err();
    assert!(err.starts_with("bad-paint|"), "{err}");
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert!(!root.exists() || std::fs::read_dir(&root).unwrap().next().is_none(), "бэкапа нет");

    // пара «персонаж + мир»: тот же отказ, ни один файл не меняется
    let w = dir.path().join("world0.ksd");
    std::fs::write(&w, &bytes).unwrap();
    let same = parse(&bytes).unwrap();
    let err = io::write_model_pair(
        ModelWrite { path: &path, expect_sha: &sha, model: &m, rules: &game(), reveal_fog: false },
        ModelWrite { path: &w, expect_sha: &sha, model: &same, rules: &game(), reveal_fog: false },
        &root,
        "2026-12-22_12-00-01",
    )
    .unwrap_err();
    assert!(err.starts_with("bad-paint|"), "{err}");
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn foreign_paint_already_in_save_stays_byte_for_byte() {
    let orig = foreign_painted();
    let body = payload(&orig, "player_character").unwrap().unwrap();
    // запись штанов с краской в теле блока: признак 0x08 и значение
    let painted_len = |b: &[u8]| b.windows(4).filter(|w| *w == FOREIGN.to_le_bytes()).count();
    assert_eq!(painted_len(&body), 1);

    // правка другого поля персонажа (уровень): чужая краска остаётся как есть
    let mut m = parse(&orig).unwrap();
    for b in &mut m.blocks {
        if let Body::Character(ch) = &mut b.body {
            ch.level += 1;
        }
    }
    let out = io::build_checked_with(&orig, &m, &game()).unwrap();
    assert_eq!(pants_color(&out), Some(FOREIGN));
    let body2 = payload(&out, "player_character").unwrap().unwrap();
    let rec = |b: &[u8]| {
        let at = b.windows(4).position(|w| w == FOREIGN.to_le_bytes()).unwrap();
        b[at - 30..at + 4].to_vec()
    };
    assert_eq!(rec(&body2), rec(&body), "запись вещи с чужой краской — байт в байт");
    // и без списка красок игры (справочник не загружен) — тоже
    assert_eq!(pants_color(&io::build_checked(&orig, &m).unwrap()), Some(FOREIGN));

    // правка самой вещи (прочность), краску не меняем — краска остаётся, запись принимается
    let m2 = with_pants(&parse(&orig).unwrap(), |it| {
        if let Some(d) = &mut it.durability {
            d.current = d.max;
        }
    });
    assert_eq!(pants_color(&io::build_checked_with(&orig, &m2, &game()).unwrap()), Some(FOREIGN));

    // без правок файл собирается в те же байты
    assert_eq!(io::build_checked_with(&orig, &parse(&orig).unwrap(), &game()).unwrap(), orig);

    // сменить чужую краску на другую чужую нельзя; на краску игры — можно; снять — можно
    let to_bad = with_pants(&parse(&orig).unwrap(), |it| it.color = Some(FOREIGN + 1));
    assert!(io::build_checked_with(&orig, &to_bad, &game()).unwrap_err().starts_with("bad-paint|"));
    let to_game = with_pants(&parse(&orig).unwrap(), |it| it.color = Some(OTHER_PAINT));
    assert_eq!(pants_color(&io::build_checked_with(&orig, &to_game, &game()).unwrap()), Some(OTHER_PAINT));
    let strip = with_pants(&parse(&orig).unwrap(), |it| it.color = None);
    assert_eq!(pants_color(&io::build_checked_with(&orig, &strip, &NO_RULES).unwrap()), None);
}
