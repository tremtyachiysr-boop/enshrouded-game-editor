//! Проверки при сборке: правки, которые формат не допускает, дают ошибку.

mod common;

use common::*;
use ens_save::{
    build, build_with, from_json, parse, parse_with, to_json, Body, Bytes, Character,
    CharacterData, Codec, Directory, FrameMode, Item, Knowledge, KnowledgeEntry, KnownItem,
    NativeZstd, PureZstd, SaveError, SaveModel, SkillNode,
};

fn character_mut(model: &mut SaveModel) -> &mut Character {
    match &mut model.blocks[1].body {
        Body::Character(c) => c,
        other => panic!("ожидался персонаж, получено {other:?}"),
    }
}

fn data_mut(model: &mut SaveModel) -> &mut CharacterData {
    match &mut model.blocks[0].body {
        Body::CharacterData(c) => c,
        other => panic!("ожидался character_data, получено {other:?}"),
    }
}

fn knowledge_mut(model: &mut SaveModel) -> &mut Knowledge {
    match &mut model.blocks[3].body {
        Body::Knowledge(k) => k,
        other => panic!("ожидались знания, получено {other:?}"),
    }
}

fn known_mut(item: &mut Item) -> &mut KnownItem {
    match item {
        Item::Known(k) => k,
        Item::Unknown { .. } => panic!("запись не разобрана"),
    }
}

fn plain_item(slot: u8, id: u32) -> Item {
    Item::Known(KnownItem {
        slot,
        id,
        count: 1,
        level: None,
        durability: None,
        pair: None,
        color: None,
        upgrades: None,
        gem: None,
        rest: Bytes::default(),
    })
}

fn expect_block_error(result: ens_save::Result<Vec<u8>>, needle: &str) {
    match result {
        Err(SaveError::Block { reason, .. }) => {
            assert!(reason.contains(needle), "причина: {reason}")
        }
        other => panic!("ожидалась ошибка блока «{needle}», получено {other:?}"),
    }
}

fn edit_character(edit: &dyn Fn(&mut Character)) -> ens_save::Result<Vec<u8>> {
    let bytes = character_file();
    let mut model = parse(&bytes).unwrap();
    edit(character_mut(&mut model));
    build(&bytes, &model)
}

fn edit_data(edit: &dyn Fn(&mut CharacterData)) -> ens_save::Result<Vec<u8>> {
    let bytes = character_file();
    let mut model = parse(&bytes).unwrap();
    edit(data_mut(&mut model));
    build(&bytes, &model)
}

fn edit_knowledge(edit: &dyn Fn(&mut Knowledge)) -> ens_save::Result<Vec<u8>> {
    let bytes = character_file();
    let mut model = parse(&bytes).unwrap();
    edit(knowledge_mut(&mut model));
    build(&bytes, &model)
}

// 1
#[test]
fn character_data_guid_and_reserved_are_fixed() {
    expect_block_error(edit_data(&|d| d.guid.0[3] ^= 1), "GUID");
    expect_block_error(edit_data(&|d| d.reserved.0[0] = 1), "reserved");
    expect_block_error(
        edit_data(&|d| d.place.as_mut().unwrap().0[4] ^= 1),
        "секция места",
    );
}

// 2
#[test]
fn new_character_tail_is_fixed() {
    let bytes = file(&[
        (
            "character_data",
            block(10, 3, Pack::Sized, &character_data("A", false)),
        ),
        (
            "player_character",
            block(9, 5, Pack::Sized, &character_new()),
        ),
    ]);
    for edit in [
        (|c: &mut Character| c.tail.0.truncate(10)) as fn(&mut Character),
        |c| c.tail.0.push(0),
        |c| c.tail.0.clear(),
    ] {
        let mut model = parse(&bytes).unwrap();
        edit(character_mut(&mut model));
        expect_block_error(build(&bytes, &model), "хвост");
    }
}

// 3
#[test]
fn as_is_fields_of_character_are_fixed() {
    let long = |t, x, tag| Some(Directory::Long { t, x, tag });
    expect_block_error(edit_character(&|c| c.directory = long(6, 4, 4)), "каталог");
    expect_block_error(edit_character(&|c| c.directory = long(5, 3, 4)), "каталог");
    expect_block_error(
        edit_character(&|c| c.directory = long(5, 4, 0x10)),
        "каталог",
    );
    expect_block_error(
        edit_character(&|c| c.directory = Some(Directory::Short)),
        "каталог",
    );
    expect_block_error(edit_character(&|c| c.tail.0[4] = 1), "хвост");
    expect_block_error(edit_character(&|c| c.tail.0[21] = 1), "хвост");
    expect_block_error(edit_character(&|c| c.equip_mask = 0x3FFFF), "старшие 16 бит");
    // контейнер B нельзя завести там, где каталог его не описывает
    let bytes = file(&[
        (
            "character_data",
            block(10, 3, Pack::Sized, &character_data("A", false)),
        ),
        (
            "player_character",
            block(9, 5, Pack::Sized, &character_short()),
        ),
    ]);
    let mut model = parse(&bytes).unwrap();
    character_mut(&mut model)
        .extra
        .push(plain_item(0, ITEM_BOW));
    expect_block_error(build(&bytes, &model), "контейнера B");
}

// 4
#[test]
fn optional_fields_must_be_present_and_keep_their_set() {
    let bytes = character_file();
    let good = to_json(&parse(&bytes).unwrap()).unwrap();
    for key in [
        "\"level\":null,",
        "\"durability\":null,",
        "\"pair\":null,",
        "\"upgrades\":null,",
        "\"gem\":null,",
        "\"directory\":{\"kind\":\"long\",\"t\":5,\"x\":4,\"tag\":4},",
        "\"list2\":[21],",
        "\"place\":",
    ] {
        assert!(good.contains(key), "{key}");
        let cut = if key.ends_with(':') {
            good.replacen(key, "\"placeX\":", 1)
        } else {
            good.replacen(key, "", 1)
        };
        assert!(
            matches!(from_json(&cut), Err(SaveError::Json(_))),
            "без ключа {key} модель не должна читаться"
        );
    }

    // набор необязательных полей записи можно менять (смена редкости добавляет улучшения и гнездо)
    edit_character(&|c| known_mut(&mut c.main[0]).level = Some(3)).unwrap();
    edit_character(&|c| known_mut(&mut c.main[1]).gem = None).unwrap();
    // значения существующих полей менять можно
    edit_character(&|c| known_mut(&mut c.main[1]).level = Some(3)).unwrap();
}

// 5
#[test]
fn unknown_json_keys_are_rejected_everywhere() {
    let bytes = character_file();
    let good = to_json(&parse(&bytes).unwrap()).unwrap();
    for (from, to) in [
        ("{\"kind\":\"opaque\"}", "{\"kind\":\"opaque\",\"zz\":1}"),
        ("\"kind\":\"long\",", "\"kind\":\"long\",\"zz\":1,"),
        ("\"kind\":\"known\",", "\"kind\":\"known\",\"zz\":1,"),
        (
            "\"kind\":\"character\",",
            "\"kind\":\"character\",\"zz\":1,",
        ),
        (
            "\"kind\":\"knowledge\",",
            "\"kind\":\"knowledge\",\"zz\":1,",
        ),
        (
            "\"kind\":\"voiceover\",",
            "\"kind\":\"voiceover\",\"zz\":1,",
        ),
        (
            "\"kind\":\"characterData\",",
            "\"kind\":\"characterData\",\"zz\":1,",
        ),
        ("\"current\":", "\"zz\":1,\"current\":"),
        ("\"slots\":", "\"zz\":1,\"slots\":"),
        ("\"rank\":", "\"zz\":1,\"rank\":"),
        ("\"key\":", "\"zz\":1,\"key\":"),
        ("\"span\":", "\"zz\":1,\"span\":"),
        ("\"voicePackId\":", "\"zz\":1,\"voicePackId\":"),
        ("\"name\":", "\"zz\":1,\"name\":"),
        ("{\"header\":", "{\"zz\":1,\"header\":"),
    ] {
        assert!(good.contains(from), "{from}");
        let bad = good.replacen(from, to, 1);
        assert!(
            matches!(from_json(&bad), Err(SaveError::Json(_))),
            "лишний ключ рядом с {from} должен быть ошибкой"
        );
    }
    let unknown_item = good.replacen(
        "{\"kind\":\"known\",\"slot\":0,\"id\":33554433,",
        "{\"kind\":\"unknown\",\"raw\":\"\",\"slot\":0,\"id\":33554433,",
        1,
    );
    assert_ne!(unknown_item, good);
    assert!(matches!(from_json(&unknown_item), Err(SaveError::Json(_))));
}

// 6
#[test]
fn frame_must_fill_the_whole_payload() {
    let data = character_full(4);
    for codec in [&NativeZstd as &dyn Codec, &PureZstd] {
        let mut frame = codec.compress(&data, FrameMode::Sized).unwrap();
        assert_eq!(codec.decompress(&frame).unwrap(), data);
        frame.extend_from_slice(&[0xAB; 7]);
        assert!(matches!(codec.decompress(&frame), Err(SaveError::Codec(_))));
    }
    // блок с мусором после кадра не разбирается, а не теряет мусор при сборке
    let mut raw = block(9, 5, Pack::Sized, &data);
    raw.extend_from_slice(&[0xAB; 7]);
    let bytes = file(&[("player_character", raw)]);
    for codec in [&NativeZstd as &dyn Codec, &PureZstd] {
        let model = parse_with(&bytes, codec).unwrap();
        assert_eq!(model.blocks[0].body, Body::Opaque {});
        assert_eq!(build_with(&bytes, &model, codec).unwrap(), bytes);
    }
}

/// Кодек, который портит сжатые данные.
struct Faulty(bool);

impl Codec for Faulty {
    fn decompress(&self, frame: &[u8]) -> ens_save::Result<Vec<u8>> {
        NativeZstd.decompress(frame)
    }
    fn compress(&self, data: &[u8], mode: FrameMode) -> ens_save::Result<Vec<u8>> {
        if self.0 {
            // корректный кадр, но от других данных
            NativeZstd.compress(&data[..data.len() - 1], mode)
        } else {
            let mut frame = NativeZstd.compress(data, mode)?;
            frame.truncate(frame.len() - 3);
            Ok(frame)
        }
    }
}

// 7
#[test]
fn compressed_body_is_checked_after_compression() {
    let bytes = character_file();
    let mut model = parse(&bytes).unwrap();
    character_mut(&mut model).level = 2;
    expect_block_error(build_with(&bytes, &model, &Faulty(true)), "в другие байты");
    expect_block_error(
        build_with(&bytes, &model, &Faulty(false)),
        "не распаковывается",
    );
    build_with(&bytes, &model, &NativeZstd).unwrap();
}

// 8
#[test]
fn limits_of_lists_and_fields() {
    expect_block_error(
        edit_character(&|c| {
            c.skills.push(SkillNode {
                id: SKILL_A,
                rank: 1,
            })
        }),
        "повторяется",
    );
    expect_block_error(edit_character(&|c| c.skills[0].rank = 11), "ранг");
    edit_character(&|c| c.skills[0].rank = 10).unwrap();

    expect_block_error(
        edit_character(&|c| c.main.push(plain_item(40, ITEM_WOOD))),
        "слот",
    );
    edit_character(&|c| c.main.push(plain_item(39, ITEM_WOOD))).unwrap();
    expect_block_error(
        edit_character(&|c| c.extra.push(plain_item(32, ITEM_WOOD))),
        "слот",
    );
    edit_character(&|c| c.extra.push(plain_item(31, ITEM_WOOD))).unwrap();
    expect_block_error(
        edit_character(&|c| c.equipment = (0..17).map(|s| plain_item(s, 0x1122_3344)).collect()),
        "экипировка",
    );
    edit_character(&|c| {
        c.equipment = (0..16).map(|s| plain_item(s, 0x1122_3344)).collect();
        c.equip_mask = 0xFFFF;
    })
    .unwrap();

    expect_block_error(edit_data(&|d| d.name = "я".repeat(33)), "имя");
    expect_block_error(edit_data(&|d| d.name.clear()), "имя");
    edit_data(&|d| d.name = "я".repeat(32)).unwrap();
    expect_block_error(edit_data(&|d| d.list2 = None), "список 2");
    expect_block_error(edit_data(&|d| d.list3 = None), "список 3");
    edit_data(&|d| d.list2 = Some(vec![1, 2, 3])).unwrap();

    let bytes = file(&[(
        "character_data",
        block(10, 3, Pack::Sized, &character_data("A", false)),
    )]);
    let mut model = parse(&bytes).unwrap();
    let Body::CharacterData(d) = &mut model.blocks[0].body else {
        panic!("блок не разобран");
    };
    d.list1 = Some(vec![1]);
    expect_block_error(build(&bytes, &model), "список 1");
}

// 8: порядок записей знаний
#[test]
fn knowledge_order_is_kept() {
    let entry = |key, value| KnowledgeEntry { key, value };
    expect_block_error(edit_knowledge(&|k| k.entries.swap(0, 1)), "порядок");
    expect_block_error(edit_knowledge(&|k| k.entries.reverse()), "порядок");
    expect_block_error(
        edit_knowledge(&|k| {
            let e = k.entries.remove(0);
            k.entries.push(e);
        }),
        "порядок",
    );
    // новая запись: в конец — можно при любом ключе
    edit_knowledge(&|k| k.entries.push(entry(0x0009_0001, 1))).unwrap();
    // по месту: младшие 15 бит между соседями (0x0100 … 0x2000)
    edit_knowledge(&|k| k.entries.insert(3, entry(0x0009_1000, 1))).unwrap();
    edit_knowledge(&|k| k.entries.insert(0, entry(0x0009_0001, 1))).unwrap();
    // не по месту
    expect_block_error(
        edit_knowledge(&|k| k.entries.insert(3, entry(0x0009_3000, 1))),
        "новая запись",
    );
    expect_block_error(
        edit_knowledge(&|k| k.entries.insert(0, entry(0x0009_0006, 1))),
        "новая запись",
    );
    // удаление с одновременной вставкой в конец
    edit_knowledge(&|k| {
        k.entries.remove(2);
        k.entries.push(entry(7, 2));
        k.entries.push(entry(3, 2));
    })
    .unwrap();
}

/// Файл с нестандартным заполнением перед таблицей: `extra` лишних нулевых байт.
fn with_odd_padding(extra: usize) -> Vec<u8> {
    let good = character_file();
    let table = 40 + read_u32(&good, 40) as usize;
    let mut out = good[..table].to_vec();
    out.extend(std::iter::repeat_n(0u8, extra));
    out.extend_from_slice(&good[table..]);
    let total = out.len() as u32;
    out[8..12].copy_from_slice(&total.to_le_bytes());
    out[40..44].copy_from_slice(&((table + extra - 40) as u32).to_le_bytes());
    out
}

// 9
#[test]
fn padding_is_aligned_once_any_block_changes() {
    let bytes = with_odd_padding(8);
    assert_ne!((40 + read_u32(&bytes, 40)) % 16, 0);
    let mut model = parse(&bytes).unwrap();
    assert_eq!(build(&bytes, &model).unwrap(), bytes);

    // правка, не меняющая размер блока (блок не сжат): таблица всё равно встаёт на границу 16
    let Body::Voiceover(v) = &mut model.blocks[2].body else {
        panic!("блок не разобран");
    };
    v.records[0].id += 1;
    let out = build(&bytes, &model).unwrap();
    assert_eq!(out.len(), bytes.len() - 8);
    assert_eq!((40 + read_u32(&out, 40)) % 16, 0);
    let after = parse(&out).unwrap();
    assert_eq!(after.blocks[2].body, model.blocks[2].body);
    assert_eq!(after.blocks[2].raw.len(), model.blocks[2].raw.len());

    // правка только заголовка файла блоков не трогает: раскладка исходная
    let mut model = parse(&bytes).unwrap();
    model.header.0[28] += 1;
    assert_eq!(build(&bytes, &model).unwrap().len(), bytes.len());
}

// 10
#[test]
fn unpacked_size_is_limited() {
    let limit = ens_save::codec::MAX_UNPACKED;
    assert_eq!(limit, 64 << 20);
    let big = vec![0u8; limit + 1];
    let over = zstd::bulk::compress(&big, 3).unwrap();
    let exact = zstd::bulk::compress(&big[..limit], 3).unwrap();
    drop(big);
    for codec in [&NativeZstd as &dyn Codec, &PureZstd] {
        assert!(matches!(codec.decompress(&over), Err(SaveError::Codec(_))));
        assert_eq!(codec.decompress(&exact).unwrap().len(), limit);
    }
    // такой блок остаётся неразобранным
    let mut raw = block(15, 100, Pack::Plain, &[]);
    raw[9] = 1;
    raw.extend_from_slice(&over);
    let bytes = file(&[("player_knowledge", raw)]);
    let model = parse(&bytes).unwrap();
    assert_eq!(model.blocks[0].body, Body::Opaque {});
    assert_eq!(build(&bytes, &model).unwrap(), bytes);
}

// Маска экипировки: младшие 16 бит — ячейки куклы, по биту на запись.
#[test]
fn equipment_mask_follows_doll_slots() {
    // перенос записи в другую ячейку куклы: число бит прежнее
    assert!(edit_character(&|c| c.equip_mask = 0x300).is_ok());
    // снятая запись гасит свой бит
    assert!(edit_character(&|c| {
        c.equipment.pop();
        c.equip_mask = 0x100;
    })
    .is_ok());
    expect_block_error(edit_character(&|c| c.equip_mask = 0x700), "взведено 3");
    expect_block_error(edit_character(&|c| { c.equipment.pop(); }), "маска");
}

// Блок, где число бит маски не равно числу записей («не кукла»): экипировку не трогаем вовсе.
#[test]
fn equipment_of_a_non_doll_block_is_read_only() {
    let bytes = file(&[
        (
            "character_data",
            block(10, 3, Pack::Sized, &character_data("A", false)),
        ),
        (
            "player_character",
            block(9, 5, Pack::Sized, &character_new()),
        ),
    ]);
    let base = parse(&bytes).unwrap();
    let Body::Character(orig) = &base.blocks[1].body else {
        panic!("ожидался персонаж")
    };
    assert_ne!(
        (orig.equip_mask & 0xFFFF).count_ones() as usize,
        orig.equipment.len(),
        "пример должен быть «не куклой»"
    );
    for edit in [
        (|c: &mut Character| known_mut(&mut c.equipment[0]).count = 2) as fn(&mut Character),
        |c| known_mut(&mut c.equipment[0]).id = ITEM_RING,
        |c| c.equipment.push(plain_item(1, ITEM_RING)),
        |c| c.equipment.clear(),
    ] {
        let mut model = base.clone();
        edit(character_mut(&mut model));
        expect_block_error(build(&bytes, &model), "экипировку этого блока менять нельзя");
    }
    // остальное в таком блоке править можно
    let mut model = base.clone();
    character_mut(&mut model).level = 3;
    assert!(build(&bytes, &model).is_ok());
}

// Количество 0: завести такую запись или обнулить другую нельзя; запись с нулём из исходного
// файла (игра пишет такие сама) остаётся и может менять остальные поля.
#[test]
fn zero_count_is_refused_for_new_and_changed_items() {
    expect_block_error(
        edit_character(&|c| known_mut(&mut c.main[0]).count = 0),
        "количество",
    );
    expect_block_error(
        edit_character(&|c| {
            let mut it = plain_item(1, ITEM_WOOD);
            known_mut(&mut it).count = 0;
            c.main.insert(1, it);
        }),
        "количество",
    );
    // кольцо с количеством 0 уже лежит в исходном файле: само по себе не мешает правкам
    assert!(edit_character(&|c| {
        assert_eq!(known_mut(&mut c.equipment[1]).count, 0);
        known_mut(&mut c.main[0]).count = 41;
    })
    .is_ok());
    assert!(edit_character(&|c| known_mut(&mut c.equipment[1]).level = Some(3)).is_ok());
    // другой предмет с количеством 0 — уже новая запись
    expect_block_error(
        edit_character(&|c| known_mut(&mut c.equipment[1]).id = ITEM_PANTS),
        "количество",
    );
}
