//! Сейв, в котором мод оставил значения сверх наших пределов: правка другого места проходит,
//! правка самого «странного» места ведёт себя предсказуемо. «Модовые» значения подделываются на
//! копии персонажа из песочницы (`сейвы-копии/песочница/patch27410447-2026-12-15`, только чтение;
//! нет папки — тест пропускается).

use super::*;
use crate::model::{Body, Character, Item, Knowledge, KnowledgeEntry, SkillNode};

fn sample() -> Option<Vec<u8>> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../сейвы-копии/песочница/patch27410447-2026-12-15/character0.ksd");
    match fs::read(&p) {
        Ok(b) => Some(b),
        Err(_) => {
            eprintln!("пропуск: нет {}", p.display());
            None
        }
    }
}

fn parse(b: &[u8]) -> SaveModel {
    parse_with(b, &DefaultCodec::default()).unwrap()
}

fn character(m: &mut SaveModel) -> &mut Character {
    m.blocks.iter_mut().find_map(|b| match &mut b.body {
        Body::Character(c) => Some(c),
        _ => None,
    }).expect("player_character разобран")
}

fn knowledge(m: &mut SaveModel) -> &mut Knowledge {
    m.blocks.iter_mut().find(|b| b.name == "player_knowledge").and_then(|b| match &mut b.body {
        Body::Knowledge(k) => Some(k),
        _ => None,
    }).expect("player_knowledge разобран")
}

/// Подделать байты: правка модели без наших проверок (как если бы её сделал мод).
fn forge(orig: &[u8], f: impl FnOnce(&mut SaveModel)) -> Vec<u8> {
    let mut m = parse(orig);
    f(&mut m);
    let out = crate::build::build_unchecked(orig, &m, &DefaultCodec::default()).unwrap();
    // подделка читается обратно ровно тем, что задано (иначе тест проверял бы не то)
    let back = parse(&out);
    assert_eq!(back.blocks.iter().map(|b| &b.body).collect::<Vec<_>>(), m.blocks.iter().map(|b| &b.body).collect::<Vec<_>>());
    out
}

/// Номер записи основного контейнера с уровнем, куда кладём «уровень 150».
fn leveled(c: &Character) -> usize {
    c.main.iter().position(|i| matches!(i, Item::Known(k) if k.level.is_some())).expect("в сумке есть вещь с уровнем")
}

/// Все «модовые» значения сразу: уровень вещи 150, ранг навыка 15, вещь в ячейке 70 (сумка на 71
/// ячейку), повтор ключа знаний, повтор узла навыка.
fn modded(orig: &[u8]) -> Vec<u8> {
    forge(orig, |m| {
        let c = character(m);
        let i = leveled(c);
        if let Item::Known(k) = &mut c.main[i] {
            k.level = Some(150);
        }
        c.skills[0].rank = 15;
        let dup = c.skills[1].clone();
        c.skills.push(dup);
        let Some(Item::Known(mut far)) = c.main.iter().rev().find(|i| matches!(i, Item::Known(_))).cloned() else { panic!() };
        assert!(far.slot < 70);
        far.slot = 70;
        c.main.push(Item::Known(far));
        let k = knowledge(m);
        let e = k.entries[0].clone();
        k.entries.push(e);
    })
}

/// Сырые байты блоков по именам.
fn raws(b: &[u8]) -> Vec<(String, Vec<u8>)> {
    crate::container::read(b).unwrap().blocks.iter().map(|(n, r)| (n.clone(), r.to_vec())).collect()
}

/// Блоки `a` и `b`, байты которых отличаются.
fn changed(a: &[u8], b: &[u8]) -> Vec<String> {
    raws(a).into_iter().zip(raws(b)).filter(|(x, y)| x != y).map(|(x, _)| x.0).collect()
}

fn flame(m: &mut SaveModel) {
    // как запись Пламени: новая запись знаний в конце списка
    let k = knowledge(m);
    let key = k.entries.iter().map(|e| e.key).max().unwrap() + 1;
    k.entries.push(KnowledgeEntry { key, value: 2 });
}

fn level_up(m: &mut SaveModel) {
    let c = character(m);
    c.level = if c.level < 50 { c.level + 1 } else { c.level - 1 };
}

#[test]
fn untouched_save_gives_the_same_bytes() {
    let Some(orig) = sample() else { return };
    for b in [orig.clone(), modded(&orig)] {
        assert_eq!(build_checked(&b, &parse(&b)).unwrap(), b, "без правок — тот же файл байт в байт");
    }
}

#[test]
fn edit_of_one_block_keeps_bytes_of_the_others() {
    let Some(orig) = sample() else { return };
    for b in [orig.clone(), modded(&orig)] {
        let mut m = parse(&b);
        flame(&mut m);
        let out = build_checked(&b, &m).unwrap();
        assert_eq!(changed(&b, &out), ["player_knowledge"]);
        let mut m = parse(&b);
        level_up(&mut m);
        let out = build_checked(&b, &m).unwrap();
        assert_eq!(changed(&b, &out), ["player_character"]);
        // круг чтение -> запись -> чтение: файл читается тем, что задано
        let back = parse(&out);
        assert_eq!(back.blocks.iter().map(|x| &x.body).collect::<Vec<_>>(), m.blocks.iter().map(|x| &x.body).collect::<Vec<_>>());
    }
}

#[test]
fn modded_values_do_not_block_flame_and_level() {
    let Some(orig) = sample() else { return };
    let b = modded(&orig);
    let mut m = parse(&b);
    flame(&mut m);
    level_up(&mut m);
    let out = build_checked(&b, &m).unwrap();
    assert_eq!(changed(&b, &out), ["player_character", "player_knowledge"]);
    // «модовые» значения перенесены как были
    let mut back = parse(&out);
    let c = character(&mut back);
    assert_eq!(c.skills[0].rank, 15);
    assert!(c.main.iter().any(|i| matches!(i, Item::Known(k) if k.slot == 70)));
    assert!(c.main.iter().any(|i| matches!(i, Item::Known(k) if k.level == Some(150))));
}

#[test]
fn edits_of_the_odd_place_are_predictable() {
    let Some(orig) = sample() else { return };
    let b = modded(&orig);
    let try_edit = |f: &dyn Fn(&mut SaveModel)| {
        let mut m = parse(&b);
        f(&mut m);
        build_checked(&b, &m)
    };
    // вещь с уровнем 150: другое поле (количество) — проходит, уровень остаётся 150
    let out = try_edit(&|m| {
        let c = character(m);
        let i = leveled_at(c, 150);
        if let Item::Known(k) = &mut c.main[i] {
            k.count = if k.count > 1 { k.count - 1 } else { k.count + 1 };
        }
    });
    assert!(out.is_ok(), "{out:?}");
    // новый уровень сверх предела — отказ с точной причиной
    let e = try_edit(&|m| {
        let c = character(m);
        let i = leveled_at(c, 150);
        if let Item::Known(k) = &mut c.main[i] {
            k.level = Some(160);
        }
    })
    .unwrap_err();
    assert!(e.starts_with("build-failed|") && e.contains("player_character") && e.contains("уровень 160 больше 100") && e.contains("контейнер A"), "{e}");
    // вернуть уровень в пределы — проходит
    assert!(try_edit(&|m| {
        let c = character(m);
        let i = leveled_at(c, 150);
        if let Item::Known(k) = &mut c.main[i] {
            k.level = Some(40);
        }
    })
    .is_ok());
    // ранг 15: поднять — отказ, опустить — проходит
    let e = try_edit(&|m| character(m).skills[0].rank = 16).unwrap_err();
    assert!(e.contains("ранг 16 больше 10"), "{e}");
    assert!(try_edit(&|m| character(m).skills[0].rank = 2).is_ok());
    // повтор узла навыка, бывший в файле, остаётся; новый повтор — отказ
    let e = try_edit(&|m| {
        let c = character(m);
        let s = SkillNode { id: c.skills[2].id, rank: c.skills[2].rank };
        c.skills.push(s);
    })
    .unwrap_err();
    assert!(e.contains("повторяется 2 раз (в файле было 1)"), "{e}");
    // ключ знаний: повтор из файла остаётся; ещё один повтор — отказ; правка значения повторённого ключа — проходит
    let e = try_edit(&|m| {
        let k = knowledge(m);
        let x = k.entries[0].clone();
        k.entries.push(x);
    })
    .unwrap_err();
    assert!(e.contains("player_knowledge") && e.contains("повторяется 3 раз (в файле было 2)"), "{e}");
    assert!(try_edit(&|m| {
        let k = knowledge(m);
        let last = k.entries.len() - 1;
        k.entries[last].value = 5;
    })
    .is_ok());
    // сумка на 71 ячейку: вещь в ячейке 70 можно поменять; ячейка 71 — дальше всего, что было, — отказ
    assert!(try_edit(&|m| {
        let c = character(m);
        if let Some(Item::Known(k)) = c.main.last_mut() {
            k.count = 1;
        }
    })
    .is_ok());
    let e = try_edit(&|m| {
        let c = character(m);
        if let Some(Item::Known(k)) = c.main.last_mut() {
            k.slot = 71;
        }
    })
    .unwrap_err();
    assert!(e.contains("слот больше 70"), "{e}");
}

fn leveled_at(c: &Character, level: u8) -> usize {
    c.main.iter().position(|i| matches!(i, Item::Known(k) if k.level == Some(level))).unwrap()
}

#[test]
fn refusal_details_name_the_file_and_the_block() {
    let Some(orig) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("character0.ksd");
    fs::write(&path, &orig).unwrap();
    let mut m = parse(&orig);
    character(&mut m).skills[0].rank = 40;
    let w = ModelWrite { path: &path, expect_sha: &sha256_hex(&orig), model: &m, rules: &NO_RULES, reveal_fog: false };
    let e = write_one(w, &tmp.path().join("bk"), "2026-12-27_00-00-00").unwrap_err();
    assert!(e.starts_with("build-failed|файл персонажа character0.ksd; блок player_character: навык 0x"), "{e}");
    assert!(e.contains("ранг 40 больше 10"), "{e}");
    assert_eq!(fs::read(&path).unwrap(), orig, "файл не тронут");
    // мир: код и подробности правки, перед ними — какой файл
    let world = tmp.path().join("world3.ksd");
    assert_eq!(about_file(&world, "edit-invalid|блок entity_chunk00: сундук @5: ячейка 3: x".into()), "edit-invalid|файл мира world3.ksd; блок entity_chunk00: сундук @5: ячейка 3: x");
    // другие коды и уже помеченный текст не меняются
    assert_eq!(about_file(&world, "changed".into()), "changed");
    assert_eq!(about_file(&world, "game-running|enshrouded.exe".into()), "game-running|enshrouded.exe");
    assert_eq!(about_file(&world, e.clone()), e);
    assert_eq!(about_file(&world, "verify-failed".into()), "verify-failed|файл мира world3.ksd");
}

#[test]
fn verify_names_the_fields_that_differ() {
    let Some(orig) = sample() else { return };
    let base = parse(&orig);
    let mut want = base.clone();
    character(&mut want).level += 1;
    // собранный файл = исходник, а модель просит другой уровень: сверка называет блок и поле
    let e = verify_build(&orig, &want, &orig).unwrap_err();
    assert_eq!(e, "verify-failed|блок «player_character» читается иначе, чем задано (поля: level)");
}
