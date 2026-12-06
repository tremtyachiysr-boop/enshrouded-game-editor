//! Формат по описанию: маленькие примеры, собранные вручную в `common`.

mod common;

use common::*;
use ens_save::{
    build, from_json, parse, to_json, Body, Bytes, Character, CharacterData, Directory, Durability,
    FrameMode, Gem, Item, Knowledge, KnowledgeEntry, KnownItem, SaveError, SaveModel, Upgrades,
};

fn character(model: &SaveModel) -> &Character {
    match &model.blocks[1].body {
        Body::Character(c) => c,
        other => panic!("ожидался персонаж, получено {other:?}"),
    }
}

fn character_mut(model: &mut SaveModel) -> &mut Character {
    match &mut model.blocks[1].body {
        Body::Character(c) => c,
        other => panic!("ожидался персонаж, получено {other:?}"),
    }
}

fn knowledge_mut(model: &mut SaveModel) -> &mut Knowledge {
    match &mut model.blocks[3].body {
        Body::Knowledge(k) => k,
        other => panic!("ожидались знания, получено {other:?}"),
    }
}

fn character_data_mut(model: &mut SaveModel) -> &mut CharacterData {
    match &mut model.blocks[0].body {
        Body::CharacterData(c) => c,
        other => panic!("ожидался character_data, получено {other:?}"),
    }
}

fn known(item: &Item) -> &KnownItem {
    match item {
        Item::Known(k) => k,
        Item::Unknown { .. } => panic!("запись не разобрана"),
    }
}

fn known_mut(item: &mut Item) -> &mut KnownItem {
    match item {
        Item::Known(k) => k,
        Item::Unknown { .. } => panic!("запись не разобрана"),
    }
}

fn plain_item(slot: u8, id: u32, count: u16) -> Item {
    Item::Known(KnownItem {
        slot,
        id,
        count,
        level: None,
        durability: None,
        pair: None,
        color: None,
        upgrades: None,
        gem: None,
        rest: Bytes::default(),
    })
}

/// Все блоки, кроме перечисленных, совпадают с исходными байт в байт.
fn assert_others_untouched(before: &SaveModel, after: &SaveModel, changed: &[usize]) {
    assert_eq!(before.blocks.len(), after.blocks.len());
    for (i, (a, b)) in before.blocks.iter().zip(&after.blocks).enumerate() {
        assert_eq!(a.name, b.name);
        if changed.contains(&i) {
            assert_ne!(a.raw, b.raw, "блок {} должен был измениться", a.name);
        } else {
            assert_eq!(a.raw, b.raw, "блок {} не должен был измениться", a.name);
        }
    }
}

fn block_error(result: ens_save::Result<Vec<u8>>, block: &str, needle: &str) {
    match result {
        Err(SaveError::Block { block: b, reason }) => {
            assert_eq!(b, block);
            assert!(reason.contains(needle), "причина: {reason}");
        }
        other => panic!("ожидалась ошибка блока {block}, получено {other:?}"),
    }
}

// ------------------------------------------------------------------ контейнер

#[test]
fn container_layout_is_read() {
    let bytes = character_file();
    let model = parse(&bytes).unwrap();
    assert_eq!(model.header.as_slice(), &bytes[..48]);
    let names: Vec<&str> = model.blocks.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "character_data",
            "player_character",
            "voiceover",
            "player_knowledge",
            "fogofwar"
        ]
    );
    let mut at = 48;
    for block in &model.blocks {
        let raw = block.raw.as_slice();
        assert_eq!(raw, &bytes[at..at + raw.len()]);
        assert_eq!(block.head.as_slice(), &raw[..14]);
        assert_eq!(&raw[..4], b"S2BH");
        at += raw.len();
    }
    assert_eq!(model.blocks[4].body, Body::Opaque {});
}

#[test]
fn untouched_model_gives_original_bytes() {
    let bytes = character_file();
    let model = parse(&bytes).unwrap();
    assert_eq!(build(&bytes, &model).unwrap(), bytes);
    let back = from_json(&to_json(&model).unwrap()).unwrap();
    assert_eq!(back, model);
    assert_eq!(build(&bytes, &back).unwrap(), bytes);
}

#[test]
fn file_without_blocks_and_unknown_blocks() {
    let empty = file(&[]);
    let model = parse(&empty).unwrap();
    assert!(model.blocks.is_empty());
    assert_eq!(build(&empty, &model).unwrap(), empty);

    let odd = file(&[
        ("something_new", block(77, 9, Pack::Plain, &[1, 2, 3])),
        ("tiny", vec![1, 2, 3]),
        (
            "player_knowledge",
            block(15, 101, Pack::Sized, &knowledge(&KNOWLEDGE)),
        ),
    ]);
    let model = parse(&odd).unwrap();
    assert!(model.blocks.iter().all(|b| b.body == Body::Opaque {}));
    assert_eq!(model.blocks[1].head.as_slice(), &[1, 2, 3]);
    assert_eq!(build(&odd, &model).unwrap(), odd);
}

#[test]
fn broken_container_is_an_error() {
    let good = character_file();
    assert!(matches!(parse(&[]), Err(SaveError::Container(_))));
    assert!(matches!(parse(&good[..40]), Err(SaveError::Container(_))));

    let mut bad = good.clone();
    bad[0] = b'X';
    assert!(matches!(parse(&bad), Err(SaveError::Container(_))));

    let mut bad = good.clone();
    bad.push(0);
    assert!(matches!(parse(&bad), Err(SaveError::Container(_))));

    // испорченный байт тела блока: не сходится контрольная сумма
    let mut bad = good.clone();
    bad[48 + 20] ^= 0xFF;
    assert!(matches!(parse(&bad), Err(SaveError::Container(_))));

    // таблица за пределами файла
    let mut bad = good.clone();
    bad[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(parse(&bad), Err(SaveError::Container(_))));

    let mut bad = good;
    bad[44..48].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(parse(&bad), Err(SaveError::Container(_))));
}

#[test]
fn rebuilt_container_follows_the_rules() {
    let bytes = character_file();
    let mut model = parse(&bytes).unwrap();
    character_data_mut(&mut model).name = "Имя подлиннее, сдвиг".into();
    let out = build(&bytes, &model).unwrap();

    assert_eq!(&out[..8], &bytes[..8]);
    assert_eq!(read_u32(&out, 8) as usize, out.len());
    assert_eq!(&out[12..40], &bytes[12..40]); // GUID, счётчик, время, ноль
    let table = 40 + read_u32(&out, 40) as usize;
    assert_eq!(table % 16, 0);
    let count = read_u32(&out, 44) as usize;
    assert_eq!(count, 5);

    let after = parse(&out).unwrap();
    let mut offset = 48;
    let mut names_len = 0;
    for (i, block) in after.blocks.iter().enumerate() {
        let entry = table + 20 * i;
        assert_eq!(read_u32(&out, entry) as usize, 20 * (count - i) + names_len);
        assert_eq!(read_u32(&out, entry + 4) as usize, block.name.len());
        assert_eq!(read_u32(&out, entry + 8) as usize, offset);
        assert_eq!(read_u32(&out, entry + 12) as usize, block.raw.len());
        let hash = xxhash_rust::xxh3::xxh3_64(block.raw.as_slice()) as u32;
        assert_eq!(read_u32(&out, entry + 16), hash);
        offset += block.raw.len();
        names_len += block.name.len();
    }
    assert!(offset <= table && table - offset < 16);
    assert!(out[offset..table].iter().all(|&b| b == 0));
    assert_eq!(table + 20 * count + names_len, out.len());
    assert_others_untouched(&parse(&bytes).unwrap(), &after, &[0]);
}

#[test]
fn header_counter_and_time_may_change_but_not_the_rest() {
    let bytes = character_file();
    let mut model = parse(&bytes).unwrap();
    model.header.0[28..32].copy_from_slice(&(COUNTER + 1).to_le_bytes());
    model.header.0[32..36].copy_from_slice(&(TIME + 60).to_le_bytes());
    let out = build(&bytes, &model).unwrap();
    assert_eq!(read_u32(&out, 28), COUNTER + 1);
    assert_eq!(read_u32(&out, 32), TIME + 60);
    assert_eq!(out[48..], bytes[48..]);

    let mut model = parse(&bytes).unwrap();
    model.header.0[12] ^= 1; // GUID
    assert!(matches!(build(&bytes, &model), Err(SaveError::Model(_))));

    let mut model = parse(&bytes).unwrap();
    model.header.0.push(0);
    assert!(matches!(build(&bytes, &model), Err(SaveError::Model(_))));
}

// ------------------------------------------------------------------ player_character

#[test]
fn character_fields_are_read() {
    let model = parse(&character_file()).unwrap();
    let ch = character(&model);
    assert_eq!(ch.variant, 1);
    assert_eq!(ch.appearance.voice_pack_id, 0x5000_0000);
    assert_eq!(ch.appearance.hair, 0x5000_0002);
    assert_eq!(ch.appearance.eye_color_preset_id, 0x5000_0008);
    assert_eq!(ch.marker, 1);
    assert_eq!(ch.sliders.len(), 20);
    assert_eq!(&ch.sliders.as_slice()[16..], &1.0f32.to_le_bytes());
    assert_eq!((ch.level, ch.xp), (9, 5379));
    assert_eq!(ch.skills.len(), 2);
    assert_eq!((ch.skills[0].id, ch.skills[0].rank), (SKILL_A, 3));
    assert_eq!((ch.skills[1].id, ch.skills[1].rank), (SKILL_B, 0));

    let kinds: Vec<(u16, usize)> = ch.effects.iter().map(|e| (e.kind, e.rest.len())).collect();
    assert_eq!(kinds, [(0x0C, 5), (0x0E, 9), (0x10, 8)]);
    assert_eq!(ch.effects[1].id, 0xA162_C0D2);
    assert_eq!(
        &ch.effects[1].span.as_slice()[..8],
        &0x2F2_5F0C_9000u64.to_le_bytes()
    );
    assert_eq!(ch.equip_mask, 0x500);

    assert_eq!(ch.equipment.len(), 2);
    let pants = known(&ch.equipment[0]);
    assert_eq!((pants.slot, pants.id, pants.count), (0, ITEM_PANTS, 1));
    assert_eq!(pants.level, Some(4));
    assert_eq!(
        pants.durability,
        Some(Durability {
            current: 90,
            max: 100
        })
    );
    assert_eq!(pants.upgrades, Some(Upgrades { slots: 2, used: 1 }));
    assert_eq!((pants.pair, &pants.gem), (None, &None));
    assert_eq!(known(&ch.equipment[1]).count, 0);

    assert_eq!(ch.directory, Some(Directory::Long { t: 5, x: 4, tag: 4 }));
    let slots: Vec<u8> = ch.main.iter().map(|i| known(i).slot).collect();
    assert_eq!(slots, [0, 3, 17]);
    let sword = known(&ch.main[1]);
    assert_eq!(sword.gem, Some(Gem { id: GEM, level: 7 }));
    assert_eq!(
        sword.durability,
        Some(Durability {
            current: 10,
            max: 250
        })
    );
    assert_eq!(known(&ch.main[2]).pair, Some([77, 77]));
    assert_eq!(ch.extra.len(), 1);
    assert_eq!(known(&ch.extra[0]).id, ITEM_BOW);
    assert_eq!(ch.tail.as_slice(), &TAIL);
}

#[test]
fn short_directory_and_new_character() {
    for (data, has_dir) in [(character_short(), true), (character_new(), false)] {
        let bytes = file(&[
            (
                "character_data",
                block(10, 3, Pack::Sized, &character_data("A", false)),
            ),
            ("player_character", block(9, 5, Pack::Sized, &data)),
        ]);
        let model = parse(&bytes).unwrap();
        let ch = character(&model);
        if has_dir {
            assert_eq!(ch.directory, Some(Directory::Short));
            assert_eq!(ch.equipment.len(), 2);
            assert_eq!(known(&ch.main[0]).slot, 9);
            assert_eq!(ch.tail.as_slice(), &TAIL);
        } else {
            assert_eq!(ch.directory, None);
            assert_eq!(ch.equipment.len(), 1);
            assert!(ch.main.is_empty());
            assert_eq!(ch.tail.as_slice(), &[0u8; 26]);
        }
        assert!(ch.extra.is_empty());
        assert_eq!(build(&bytes, &model).unwrap(), bytes);

        // правка уровня работает в обоих случаях и не меняет длину тела
        let mut edited = model.clone();
        character_mut(&mut edited).level = 30;
        let out = build(&bytes, &edited).unwrap();
        let after = parse(&out).unwrap();
        assert_eq!(character(&after).level, 30);
        assert_eq!(unpacked(after.blocks[1].raw.as_slice()).len(), data.len());
    }
}

#[test]
fn level_edit_changes_only_its_bytes() {
    let bytes = character_file();
    let before = parse(&bytes).unwrap();
    let mut model = before.clone();
    character_mut(&mut model).level = 25;
    let out = build(&bytes, &model).unwrap();
    let after = parse(&out).unwrap();

    assert_eq!(after, {
        let mut want = model.clone();
        want.header = after.header.clone();
        want.blocks[1].raw = after.blocks[1].raw.clone();
        want
    });
    assert_others_untouched(&before, &after, &[1]);
    assert_eq!(after.blocks[1].head, before.blocks[1].head);

    let mut want = character_full(9);
    want[58..62].copy_from_slice(&25u32.to_le_bytes());
    assert_eq!(unpacked(after.blocks[1].raw.as_slice()), want);
}

#[test]
fn item_count_edit_and_item_insert() {
    let bytes = character_file();
    let before = parse(&bytes).unwrap();
    let mut model = before.clone();
    known_mut(&mut character_mut(&mut model).main[0]).count = 999;
    character_mut(&mut model)
        .main
        .insert(1, plain_item(1, ITEM_RING, 2));
    let out = build(&bytes, &model).unwrap();
    let after = parse(&out).unwrap();

    let ch = character(&after);
    assert_eq!(known(&ch.main[0]).count, 999);
    assert_eq!(ch.main.len(), 4);
    assert_eq!(known(&ch.main[1]).id, ITEM_RING);
    assert_eq!(ch.extra, character(&before).extra);
    assert_others_untouched(&before, &after, &[1]);

    // в теле: K в каталоге вырос, запись вставлена, остальное на месте
    let old = character_full(9);
    let new = unpacked(after.blocks[1].raw.as_slice());
    assert_eq!(new.len(), old.len() + 8);
    let dir = old.len() - 22 - (8 + 24 + 16 + 11) - 8;
    assert_eq!(&old[dir..dir + 8], &[5, 0, 4, 0, 5, 3, 4, 1]);
    assert_eq!(&new[dir..dir + 8], &[5, 0, 4, 0, 5, 4, 4, 1]);
    assert_eq!(new[..dir], old[..dir]);
    assert_eq!(
        &new[dir + 8..dir + 16],
        &item(0, ITEM_WOOD, 999, 0, &[])[..]
    );
    assert_eq!(&new[dir + 16..dir + 24], &item(1, ITEM_RING, 2, 0, &[])[..]);
    assert_eq!(new[dir + 24..], old[dir + 16..]);
}

#[test]
fn item_fields_follow_the_flag_order() {
    let bytes = character_file();
    let mut model = parse(&bytes).unwrap();
    let all = Item::Known(KnownItem {
        slot: 30,
        id: ITEM_SWORD,
        count: 1,
        level: Some(9),
        durability: Some(Durability { current: 1, max: 2 }),
        pair: Some([3, 4]),
        color: None,
        upgrades: Some(Upgrades { slots: 6, used: 5 }),
        gem: Some(Gem { id: GEM, level: 8 }),
        rest: Bytes::default(),
    });
    character_mut(&mut model).main.push(all.clone());
    let out = build(&bytes, &model).unwrap();
    let after = parse(&out).unwrap();
    assert_eq!(character(&after).main[3], all);

    let body = unpacked(after.blocks[1].raw.as_slice());
    let mut want = vec![30];
    u32le(&mut want, ITEM_SWORD);
    u16le(&mut want, 1);
    want.push(0x37);
    want.push(9);
    u32le(&mut want, 1);
    u32le(&mut want, 2);
    u32le(&mut want, 3);
    u32le(&mut want, 4);
    want.extend_from_slice(&[6, 5]);
    u32le(&mut want, GEM);
    want.push(8);
    let at = body.len() - 22 - 11 - want.len();
    assert_eq!(&body[at..at + want.len()], &want[..]);
}

#[test]
fn skill_rank_edit_and_skill_insert() {
    let bytes = character_file();
    let before = parse(&bytes).unwrap();
    let mut model = before.clone();
    let ch = character_mut(&mut model);
    ch.skills[1].rank = 2;
    ch.skills.push(ens_save::SkillNode {
        id: 0xAAAA_0003,
        rank: 1,
    });
    let out = build(&bytes, &model).unwrap();
    let after = parse(&out).unwrap();
    assert_eq!(character(&after).skills, character(&model).skills);
    assert_eq!(character(&after).main, character(&before).main);

    let body = unpacked(after.blocks[1].raw.as_slice());
    assert_eq!(read_u32(&body, 66), 3);
    assert_eq!(body[79], 2);
    assert_eq!(read_u32(&body, 80), 0xAAAA_0003);
    assert_eq!(body.len(), character_full(9).len() + 5);
}

#[test]
fn character_format_checks() {
    let bytes = character_file();
    let model = parse(&bytes).unwrap();
    let try_edit = |edit: &dyn Fn(&mut Character)| {
        let mut m = model.clone();
        edit(character_mut(&mut m));
        build(&bytes, &m)
    };
    let pc = "player_character";

    block_error(
        try_edit(&|c| known_mut(&mut c.main[1]).slot = 0),
        pc,
        "слоты",
    );
    block_error(try_edit(&|c| c.main.swap(0, 1)), pc, "слоты");
    block_error(
        try_edit(&|c| known_mut(&mut c.equipment[1]).slot = 5),
        pc,
        "подряд",
    );
    block_error(
        try_edit(&|c| {
            known_mut(&mut c.main[1]).durability = Some(Durability { current: 9, max: 8 })
        }),
        pc,
        "прочность",
    );
    block_error(
        try_edit(&|c| known_mut(&mut c.main[1]).level = Some(101)),
        pc,
        "уровень",
    );
    block_error(
        try_edit(&|c| known_mut(&mut c.main[1]).upgrades = Some(Upgrades { slots: 1, used: 2 })),
        pc,
        "улучшений",
    );
    block_error(
        try_edit(&|c| known_mut(&mut c.main[0]).rest = Bytes(vec![1])),
        pc,
        "rest",
    );
    block_error(try_edit(&|c| known_mut(&mut c.main[0]).id = 0), pc, "id");
    block_error(try_edit(&|c| c.tail.0.push(0)), pc, "хвост");
    block_error(try_edit(&|c| c.tail.0[0] = 9), pc, "хвост");
    block_error(try_edit(&|c| c.sliders.0.truncate(19)), pc, "ползунки");
    block_error(try_edit(&|c| c.effects[0].kind = 0x0E), pc, "эффект");
    block_error(try_edit(&|c| c.effects[0].kind = 0x55), pc, "эффект");
    block_error(try_edit(&|c| c.directory = None), pc, "каталог");
    block_error(
        try_edit(&|c| c.directory = Some(Directory::Short)),
        pc,
        "каталог",
    );
    // все 40 слотов контейнера A заняты — это допустимо
    let out = try_edit(&|c| c.main = (0..40u8).map(|s| plain_item(s, ITEM_WOOD, 1)).collect());
    assert_eq!(character(&parse(&out.unwrap()).unwrap()).main.len(), 40);
}

#[test]
fn unknown_and_opaque_parts_are_read_only() {
    let bytes = character_file();
    let model = parse(&bytes).unwrap();

    // неразобранную запись предмета нельзя добавить
    let mut m = model.clone();
    character_mut(&mut m).main.push(Item::Unknown {
        raw: Bytes(vec![1; 8]),
    });
    block_error(
        build(&bytes, &m),
        "player_character",
        "неразобранные записи",
    );

    // и нельзя подменить ею разобранную
    let mut m = model.clone();
    character_mut(&mut m).extra[0] = Item::Unknown {
        raw: Bytes(item(2, ITEM_BOW, 1, 0x11, &[5, 2, 0])),
    };
    block_error(
        build(&bytes, &m),
        "player_character",
        "неразобранные записи",
    );

    // сырой блок только для чтения
    let mut m = model.clone();
    m.blocks[4].raw.0[20] ^= 1;
    assert!(matches!(build(&bytes, &m), Err(SaveError::Block { .. })));
    let mut m = model.clone();
    m.blocks[1].head.0[8] = 1;
    assert!(matches!(build(&bytes, &m), Err(SaveError::Block { .. })));

    // неразобранному блоку нельзя дать тело, разобранному — отнять
    let mut m = model.clone();
    m.blocks[4].body = m.blocks[3].body.clone();
    block_error(build(&bytes, &m), "fogofwar", "не разобран");
    let mut m = model.clone();
    m.blocks[3].body = Body::Opaque {};
    block_error(build(&bytes, &m), "player_knowledge", "не разобран");
    let mut m = model.clone();
    m.blocks[3].body = m.blocks[1].body.clone();
    block_error(build(&bytes, &m), "player_knowledge", "вид тела");

    // состав и порядок блоков менять нельзя
    let mut m = model.clone();
    m.blocks.pop();
    assert!(matches!(build(&bytes, &m), Err(SaveError::Model(_))));
    let mut m = model.clone();
    m.blocks.swap(0, 1);
    assert!(matches!(build(&bytes, &m), Err(SaveError::Model(_))));
}

#[test]
fn unreadable_typed_block_stays_opaque() {
    let mut bad_effect = character_start(3);
    let kind_at = 70 + 10 + 4 + 20;
    assert_eq!(bad_effect[kind_at], 0x0C);
    bad_effect[kind_at] = 0x2C;
    bad_effect.extend_from_slice(&[0; 26]);

    let mut bad_flags = character_start(3);
    bad_flags.extend(item(0, ITEM_PANTS, 1, 0x08, &[]));
    bad_flags.extend_from_slice(&[5, 0, 0, 0]);
    bad_flags.extend_from_slice(&TAIL);

    let mut bad_tail = character_short();
    bad_tail.push(0);

    let mut cut = character_full(3);
    cut.truncate(100);

    let mut odd_knowledge = knowledge(&KNOWLEDGE);
    odd_knowledge.extend_from_slice(&[0; 4]);

    let mut odd_data = character_data("A", false);
    let mask_at = odd_data.len() - 5;
    odd_data[mask_at] = 0x10;

    let mut odd_voice = voiceover();
    odd_voice.pop();

    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("player_character", block(9, 5, Pack::Sized, &bad_effect)),
        ("player_character", block(9, 5, Pack::Sized, &bad_flags)),
        ("player_character", block(9, 5, Pack::Sized, &bad_tail)),
        ("player_character", block(9, 5, Pack::Sized, &cut)),
        ("player_character", block(9, 5, Pack::Sized, &[])),
        // признак сжатия стоит, а тело — не кадр zstd
        ("player_character", {
            let mut b = block(9, 5, Pack::Plain, &character_full(3));
            b[9] = 1;
            b
        }),
        (
            "player_character",
            block(9, 6, Pack::Sized, &character_full(3)),
        ),
        (
            "player_knowledge",
            block(15, 100, Pack::Sized, &odd_knowledge),
        ),
        (
            "player_knowledge",
            block(15, 100, Pack::Sized, &[2, 0, 0, 0, 0, 0, 0, 0]),
        ),
        ("character_data", block(10, 3, Pack::Sized, &odd_data)),
        ("voiceover", block(20, 1, Pack::Plain, &odd_voice)),
    ];
    for (i, (name, raw)) in cases.into_iter().enumerate() {
        let bytes = file(&[(name, raw)]);
        let model = parse(&bytes).unwrap();
        // Блок персонажа, где не сошлось то, что идёт после навыков (незнакомый эффект, признак
        // вещи, хвост, чужая раскладка): начало прочитано, остаток заморожен и ничего не показывает.
        if [0, 1, 2, 6].contains(&i) {
            let Body::Character(ch) = &model.blocks[0].body else { panic!("случай {i}: блок не разобран") };
            let frozen = ch.frozen.as_ref().unwrap_or_else(|| panic!("случай {i}: остаток не заморожен"));
            assert!(!frozen.why.is_empty() && !frozen.rest.is_empty(), "случай {i}");
            assert_eq!(ch.skills.len(), 2, "случай {i}");
            assert!(ch.effects.is_empty() && ch.equipment.is_empty() && ch.main.is_empty() && ch.extra.is_empty(), "случай {i}");
            assert_eq!(ch.directory, None, "случай {i}");
            // уровень менять можно, остаток возвращается как есть; трогать остальное нельзя
            let mut up = model.clone();
            let Body::Character(c) = &mut up.blocks[0].body else { unreachable!() };
            c.level = 9;
            let back = parse(&build(&bytes, &up).unwrap()).unwrap();
            assert_eq!(back.blocks[0].body, up.blocks[0].body, "случай {i}");
            // правка навыков: остаток стоит в конце блока байт в байт
            let Body::Character(c) = &mut up.blocks[0].body else { unreachable!() };
            let rest = c.frozen.as_ref().unwrap().rest.clone();
            c.skills.pop();
            let out = build(&bytes, &up).unwrap();
            assert!(unpacked(parse(&out).unwrap().blocks[0].raw.as_slice()).ends_with(rest.as_slice()), "случай {i}");
            // трогать остальное нельзя: ни поля после навыков, ни сам остаток, ни снять заморозку
            for edit in 0..3 {
                let mut bad = up.clone();
                let Body::Character(c) = &mut bad.blocks[0].body else { unreachable!() };
                match edit {
                    0 => c.equip_mask = 1,
                    1 => c.frozen.as_mut().unwrap().rest = ens_save::Bytes::from(vec![0u8; 3]),
                    _ => c.frozen = None,
                }
                assert!(build(&bytes, &up).is_ok() && build(&bytes, &bad).is_err(), "случай {i}, правка {edit}");
            }
        } else {
            assert_eq!(model.blocks[0].body, Body::Opaque {}, "случай {i}");
        }
        assert_eq!(build(&bytes, &model).unwrap(), bytes, "случай {i}");
    }
}

#[test]
fn frame_kind_is_kept_on_rebuild() {
    for pack in [Pack::Sized, Pack::Streaming] {
        let bytes = file(&[
            (
                "character_data",
                block(10, 3, Pack::Sized, &character_data("A", false)),
            ),
            ("player_character", block(9, 5, pack, &character_full(4))),
        ]);
        let want = if pack == Pack::Sized {
            FrameMode::Sized
        } else {
            FrameMode::Streaming
        };
        let mut model = parse(&bytes).unwrap();
        assert_eq!(
            FrameMode::of_frame(&model.blocks[1].raw.as_slice()[14..]),
            want
        );
        assert_eq!(build(&bytes, &model).unwrap(), bytes);
        character_mut(&mut model).xp = 1;
        let out = build(&bytes, &model).unwrap();
        let after = parse(&out).unwrap();
        let raw = after.blocks[1].raw.as_slice();
        assert_eq!(&raw[14..18], &[0x28, 0xB5, 0x2F, 0xFD]);
        assert_eq!(FrameMode::of_frame(&raw[14..]), want);
        assert_eq!(character(&after).xp, 1);
    }
}

// ------------------------------------------------------------------ player_knowledge

#[test]
fn knowledge_entry_removal_keeps_order() {
    let bytes = character_file();
    let before = parse(&bytes).unwrap();
    let mut model = before.clone();
    let k = knowledge_mut(&mut model);
    assert_eq!(k.version, 1);
    let read: Vec<(u32, u32)> = k.entries.iter().map(|e| (e.key, e.value)).collect();
    assert_eq!(read, KNOWLEDGE);
    k.entries.remove(1);
    k.entries.remove(2);

    let out = build(&bytes, &model).unwrap();
    let after = parse(&out).unwrap();
    assert_eq!(after.blocks[3].body, model.blocks[3].body);
    assert_others_untouched(&before, &after, &[3]);

    let left = [KNOWLEDGE[0], KNOWLEDGE[2], KNOWLEDGE[4]];
    let body = unpacked(after.blocks[3].raw.as_slice());
    assert_eq!(body.len(), 8 + 8 * 3);
    assert_eq!(body, knowledge(&left));
}

#[test]
fn knowledge_format_checks() {
    let bytes = character_file();
    let model = parse(&bytes).unwrap();
    let try_edit = |edit: &dyn Fn(&mut Knowledge)| {
        let mut m = model.clone();
        edit(knowledge_mut(&mut m));
        build(&bytes, &m)
    };
    let pk = "player_knowledge";
    block_error(
        try_edit(&|k| k.entries[1].key = KNOWLEDGE[0].0),
        pk,
        "повторяется",
    );
    block_error(try_edit(&|k| k.entries[1].value = 0), pk, "вне пределов");
    block_error(try_edit(&|k| k.entries[1].value = 100), pk, "вне пределов");
    block_error(try_edit(&|k| k.version = 2), pk, "версия");
    block_error(
        try_edit(&|k| {
            k.entries.push(KnowledgeEntry {
                key: 5,
                value: 1000,
            })
        }),
        pk,
        "вне пределов",
    );
    let out = try_edit(&|k| {
        k.entries.insert(
            1,
            KnowledgeEntry {
                key: 0x0009_0050,
                value: 1,
            },
        );
        k.entries[0].value = 99;
        k.entries.clear();
    });
    let body = unpacked(parse(&out.unwrap()).unwrap().blocks[3].raw.as_slice());
    assert_eq!(body, knowledge(&[]));
}

// ------------------------------------------------------------------ character_data, voiceover

#[test]
fn character_data_fields_and_rename() {
    let bytes = character_file();
    let before = parse(&bytes).unwrap();
    let mut model = before.clone();
    let cd = character_data_mut(&mut model);
    assert_eq!((cd.variant, cd.k1), (1, 0xB640_7B93));
    assert_eq!(cd.name, "Тест");
    assert_eq!(cd.guid.as_slice(), &GUID);
    assert_eq!(cd.guid.as_slice(), &before.header.as_slice()[12..28]);
    assert_eq!(cd.reserved.as_slice(), &[0u8; 24]);
    assert_eq!(
        (cd.time, cd.flag_a, cd.flag_b, cd.last),
        (TIME - 5, 0, 1, 0)
    );
    let place = cd.place.as_ref().unwrap().as_slice();
    assert_eq!(place.len(), 34 + PLACE_TEXT.len());
    assert_eq!(&place[34..], PLACE_TEXT.as_bytes());
    assert_eq!(cd.list1.as_deref(), Some(&[11, 12, 13][..]));
    assert_eq!(cd.list2.as_deref(), Some(&[21][..]));
    assert_eq!(cd.list3.as_deref(), Some(&[][..]));

    cd.name = "Новое имя".into();
    cd.time = TIME;
    let out = build(&bytes, &model).unwrap();
    let after = parse(&out).unwrap();
    assert_eq!(after.blocks[0].body, model.blocks[0].body);
    assert_others_untouched(&before, &after, &[0]);

    let body = unpacked(after.blocks[0].raw.as_slice());
    let name = "Новое имя".as_bytes();
    assert_eq!(read_u32(&body, 5) as usize, name.len());
    assert_eq!(&body[9..9 + name.len()], name);
    assert_eq!(body[58 + name.len()], 0x0F);

    let mut m = before.clone();
    character_data_mut(&mut m).guid.0.pop();
    block_error(build(&bytes, &m), "character_data", "GUID");
    let mut m = before.clone();
    character_data_mut(&mut m)
        .place
        .as_mut()
        .unwrap()
        .0
        .push(b'!');
    block_error(build(&bytes, &m), "character_data", "секция места");
}

#[test]
fn character_data_without_sections() {
    let data = character_data("Имя", false);
    let bytes = file(&[("character_data", block(10, 3, Pack::Sized, &data))]);
    let model = parse(&bytes).unwrap();
    let Body::CharacterData(cd) = &model.blocks[0].body else {
        panic!("блок не разобран");
    };
    assert_eq!(cd.name, "Имя");
    assert!(cd.place.is_none() && cd.list1.is_none() && cd.list2.is_none() && cd.list3.is_none());
    assert_eq!(data.len(), 9 + cd.name.len() + 16 + 24 + 4 + 5 + 1 + 4);
}

#[test]
fn voiceover_records() {
    let bytes = character_file();
    let before = parse(&bytes).unwrap();
    let mut model = before.clone();
    let Body::Voiceover(v) = &mut model.blocks[2].body else {
        panic!("блок не разобран");
    };
    assert_eq!(v.records.len(), 2);
    assert_eq!((v.records[1].id, v.records[1].value), (0x7000_0001, -3));
    assert_eq!(v.records[1].rest.as_slice(), &[0xC1; 16]);
    v.records.remove(0);
    let out = build(&bytes, &model).unwrap();
    let after = parse(&out).unwrap();
    assert_others_untouched(&before, &after, &[2]);
    // блок не сжат: тело лежит как есть
    let raw = after.blocks[2].raw.as_slice();
    assert_eq!(raw[9], 0);
    assert_eq!(raw.len(), 14 + 4 + 24);
    assert_eq!(&raw[14..18], &[1, 0, 0, 0]);
    assert_eq!(&raw[18..], &voiceover()[28..]);
}

// ------------------------------------------------------------------ JSON

#[test]
fn json_shape() {
    let bytes = character_file();
    let model = parse(&bytes).unwrap();
    let json: serde_json::Value = serde_json::from_str(&to_json(&model).unwrap()).unwrap();

    assert!(json["header"].is_string());
    assert_eq!(json["header"].as_str().unwrap().len(), 64); // 48 байт в base64
    let pc = &json["blocks"][1];
    assert_eq!(pc["name"], "player_character");
    assert_eq!(pc["head"], "UzJCSAIAAAAJAQUAAAA=");
    assert!(pc["raw"].is_string());
    let body = &pc["body"];
    assert_eq!(body["kind"], "character");
    assert_eq!(body["level"], 9);
    assert_eq!(body["equipMask"], 0x500);
    assert_eq!(body["appearance"]["voicePackId"], 0x5000_0000u32);
    assert_eq!(body["appearance"]["eyeBrowColorPresetId"], 0x5000_0007u32);
    assert_eq!(body["skills"][0]["rank"], 3);
    assert_eq!(body["directory"]["kind"], "long");
    assert_eq!(body["directory"]["tag"], 4);
    assert_eq!(body["main"][1]["kind"], "known");
    assert_eq!(body["main"][1]["durability"]["max"], 250);
    assert_eq!(body["main"][1]["gem"]["id"], GEM);
    assert_eq!(body["main"][0]["level"], serde_json::Value::Null);
    assert_eq!(body["main"][0]["rest"], "");
    assert_eq!(body["tail"], "AgADAAkAAAAAAC1ZroH7V7sLAAAAAA==");

    assert_eq!(json["blocks"][0]["body"]["kind"], "characterData");
    assert_eq!(json["blocks"][0]["body"]["flagB"], 1);
    assert_eq!(json["blocks"][0]["body"]["list1"][2], 13);
    assert_eq!(json["blocks"][2]["body"]["kind"], "voiceover");
    assert_eq!(json["blocks"][3]["body"]["kind"], "knowledge");
    assert_eq!(json["blocks"][3]["body"]["entries"][2]["value"], 99);
    assert_eq!(
        json["blocks"][4]["body"],
        serde_json::json!({ "kind": "opaque" })
    );
}

#[test]
fn json_edit_reaches_the_file() {
    let bytes = character_file();
    let mut json: serde_json::Value =
        serde_json::from_str(&to_json(&parse(&bytes).unwrap()).unwrap()).unwrap();
    json["blocks"][1]["body"]["level"] = 12.into();
    json["blocks"][1]["body"]["main"][0]["count"] = 5.into();
    json["blocks"][1]["body"]["main"][1]["level"] = 2.into();
    let model = from_json(&json.to_string()).unwrap();
    let after = parse(&build(&bytes, &model).unwrap()).unwrap();
    let ch = character(&after);
    assert_eq!(ch.level, 12);
    assert_eq!(
        (known(&ch.main[0]).count, known(&ch.main[1]).level),
        (5, Some(2))
    );

    // неразобранная запись, пришедшая из JSON, отклоняется
    json["blocks"][1]["body"]["main"][0] = serde_json::json!({ "kind": "unknown", "raw": "AAAA" });
    let model = from_json(&json.to_string()).unwrap();
    block_error(
        build(&bytes, &model),
        "player_character",
        "неразобранные записи",
    );
}

#[test]
fn bad_json_is_an_error() {
    let bytes = character_file();
    let good = to_json(&parse(&bytes).unwrap()).unwrap();
    assert!(matches!(from_json("{"), Err(SaveError::Json(_))));
    assert!(matches!(
        from_json("{\"header\":\"*\",\"blocks\":[]}"),
        Err(SaveError::Json(_))
    ));
    let extra = good.replacen("\"level\":9", "\"level\":9,\"surprise\":1", 1);
    assert_ne!(extra, good);
    assert!(matches!(from_json(&extra), Err(SaveError::Json(_))));
    let big = good.replacen("\"level\":9", "\"level\":4294967296", 1);
    assert!(matches!(from_json(&big), Err(SaveError::Json(_))));
}
