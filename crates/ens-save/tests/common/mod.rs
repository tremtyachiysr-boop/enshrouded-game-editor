//! Сборка маленьких файлов-примеров по описанию формата, независимо от кода библиотеки.
#![allow(dead_code)]

use std::io::Write;

pub fn u16le(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn u32le(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn read_u32(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(d[at..at + 4].try_into().unwrap())
}

#[derive(Clone, Copy, PartialEq)]
pub enum Pack {
    Plain,
    Sized,
    Streaming,
}

/// Блок: `S2BH`, u32 2, тип, признак сжатия, версия содержимого, тело.
pub fn block(kind: u8, version: u32, pack: Pack, data: &[u8]) -> Vec<u8> {
    let mut out = b"S2BH".to_vec();
    u32le(&mut out, 2);
    out.push(kind);
    out.push(u8::from(pack != Pack::Plain));
    u32le(&mut out, version);
    match pack {
        Pack::Plain => out.extend_from_slice(data),
        Pack::Sized => out.extend_from_slice(&zstd::bulk::compress(data, 3).unwrap()),
        Pack::Streaming => {
            let mut enc = zstd::stream::Encoder::new(Vec::new(), 3).unwrap();
            enc.write_all(data).unwrap();
            out.extend_from_slice(&enc.finish().unwrap());
        }
    }
    out
}

pub const GUID: [u8; 16] = [
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F,
];
pub const COUNTER: u32 = 7;
pub const TIME: u32 = 1_795_000_000;

/// Файл целиком: заголовок, блоки, нули до границы 16, таблица, имена.
pub fn file(blocks: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0u8; 48];
    let mut rows = Vec::new();
    for (_, raw) in blocks {
        let hash = xxhash_rust::xxh3::xxh3_64(raw) as u32;
        rows.push((out.len() as u32, raw.len() as u32, hash));
        out.extend_from_slice(raw);
    }
    while !out.len().is_multiple_of(16) {
        out.push(0);
    }
    let table = out.len();
    let mut names = 0;
    for (i, ((name, _), row)) in blocks.iter().zip(&rows).enumerate() {
        u32le(&mut out, (20 * (blocks.len() - i) + names) as u32);
        u32le(&mut out, name.len() as u32);
        u32le(&mut out, row.0);
        u32le(&mut out, row.1);
        u32le(&mut out, row.2);
        names += name.len();
    }
    for (name, _) in blocks {
        out.extend_from_slice(name.as_bytes());
    }
    let mut head = b"SV2C".to_vec();
    u16le(&mut head, 2);
    u16le(&mut head, 48);
    u32le(&mut head, out.len() as u32);
    head.extend_from_slice(&GUID);
    u32le(&mut head, COUNTER);
    u32le(&mut head, TIME);
    u32le(&mut head, 0);
    u32le(&mut head, (table - 40) as u32);
    u32le(&mut head, blocks.len() as u32);
    out[..48].copy_from_slice(&head);
    out
}

/// Распакованное тело блока из собранного файла.
pub fn unpacked(raw_block: &[u8]) -> Vec<u8> {
    if raw_block[9] == 1 {
        zstd::stream::decode_all(&raw_block[14..]).unwrap()
    } else {
        raw_block[14..].to_vec()
    }
}

// ------------------------------------------------------------ player_character

pub const SKILL_A: u32 = 0xAAAA_0001;
pub const SKILL_B: u32 = 0xAAAA_0002;
pub const ITEM_PANTS: u32 = 0x0100_0001;
pub const ITEM_RING: u32 = 0x0100_0002;
pub const ITEM_WOOD: u32 = 0x0200_0001;
pub const ITEM_SWORD: u32 = 0x0200_0002;
pub const ITEM_PLAN: u32 = 0x0200_0003;
pub const ITEM_BOW: u32 = 0x0300_0001;
pub const GEM: u32 = 0x0400_0001;
pub const TAIL: [u8; 22] = [
    2, 0, 3, 0, 9, 0, 0, 0, 0, 0, 0x2D, 0x59, 0xAE, 0x81, 0xFB, 0x57, 0xBB, 0x0B, 0, 0, 0, 0,
];

/// Начало блока: префикс 70 байт, 2 навыка, 3 эффекта (по одному каждого вида), маска.
pub fn character_start(level: u32) -> Vec<u8> {
    let mut d = vec![1u8];
    for i in 0..9u32 {
        u32le(&mut d, 0x5000_0000 + i);
    }
    d.push(1);
    for f in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
        d.extend_from_slice(&f.to_le_bytes());
    }
    u32le(&mut d, level);
    u32le(&mut d, 5379);
    assert_eq!(d.len(), 66);
    u32le(&mut d, 2);
    u32le(&mut d, SKILL_A);
    d.push(3);
    u32le(&mut d, SKILL_B);
    d.push(0);
    // эффекты: 27, 31 и 30 байт
    u32le(&mut d, 3);
    u32le(&mut d, 0x89CB_0B34);
    d.extend_from_slice(&[0; 16]);
    u16le(&mut d, 0x0C);
    u32le(&mut d, 0x3F80_0000);
    d.push(7);
    u32le(&mut d, 0xA162_C0D2);
    d.extend_from_slice(&0x2F2_5F0C_9000u64.to_le_bytes());
    d.extend_from_slice(&0x2F2_5F0C_A000u64.to_le_bytes());
    u16le(&mut d, 0x0E);
    u32le(&mut d, 1234);
    u32le(&mut d, 0x3F80_0000);
    d.push(7);
    u32le(&mut d, 0xCDBE_9C80);
    d.extend_from_slice(&[0xEE; 16]);
    u16le(&mut d, 0x10);
    u32le(&mut d, 55);
    d.extend_from_slice(&(-3i32).to_le_bytes());
    u32le(&mut d, 0x500); // маска экипировки
    d
}

/// Запись предмета: слот, id, количество, признаки, поля по признакам (уже готовыми байтами).
pub fn item(slot: u8, id: u32, count: u16, flags: u8, fields: &[u8]) -> Vec<u8> {
    let mut d = vec![slot];
    u32le(&mut d, id);
    u16le(&mut d, count);
    d.push(flags);
    d.extend_from_slice(fields);
    d
}

pub fn equipment() -> Vec<u8> {
    let mut d = item(0, ITEM_PANTS, 1, 0x13, &{
        let mut f = vec![4u8];
        u32le(&mut f, 90);
        u32le(&mut f, 100);
        f.extend_from_slice(&[2, 1]);
        f
    });
    d.extend(item(1, ITEM_RING, 0, 0x00, &[]));
    d
}

/// Блок с длинным каталогом: A — 3 записи, B — 1 запись.
pub fn character_full(level: u32) -> Vec<u8> {
    let mut d = character_start(level);
    d.extend(equipment());
    d.extend_from_slice(&[5, 0, 4, 0, 5, 3, 4, 1]);
    d.extend(item(0, ITEM_WOOD, 40, 0x00, &[]));
    d.extend(item(3, ITEM_SWORD, 1, 0x33, &{
        let mut f = vec![7u8];
        u32le(&mut f, 10);
        u32le(&mut f, 250);
        f.extend_from_slice(&[3, 2]);
        u32le(&mut f, GEM);
        f.push(7);
        f
    }));
    d.extend(item(17, ITEM_PLAN, 1, 0x04, &{
        let mut f = Vec::new();
        u32le(&mut f, 77);
        u32le(&mut f, 77);
        f
    }));
    d.extend(item(2, ITEM_BOW, 1, 0x11, &[5, 2, 0]));
    d.extend_from_slice(&TAIL);
    d
}

/// Блок с коротким каталогом: A — 1 запись, B нет.
pub fn character_short() -> Vec<u8> {
    let mut d = character_start(2);
    d.extend(equipment());
    d.extend_from_slice(&[5, 1, 0, 0]);
    d.extend(item(9, ITEM_WOOD, 3, 0x00, &[]));
    d.extend_from_slice(&TAIL);
    d
}

/// Новый персонаж: одна запись экипировки, дальше нули.
pub fn character_new() -> Vec<u8> {
    let mut d = character_start(1);
    d.extend(item(0, ITEM_PANTS, 1, 0x00, &[]));
    d.extend_from_slice(&[0; 26]);
    d
}

// ------------------------------------------------------------ остальные блоки

pub const KNOWLEDGE: [(u32, u32); 5] = [
    (0x0001_0005, 1),
    (0x0002_0100, 3),
    (0x0003_0100, 99),
    (0x0004_2000, 5),
    (0x0005_7FFF, 7),
];

pub fn knowledge(entries: &[(u32, u32)]) -> Vec<u8> {
    let mut d = Vec::new();
    u32le(&mut d, 1);
    u32le(&mut d, entries.len() as u32);
    for e in entries {
        u32le(&mut d, e.0);
    }
    for e in entries {
        u32le(&mut d, e.1);
    }
    d
}

pub const PLACE_TEXT: &str = "Озеро";

/// `character_data`; `full` — маска 0x0F (секция места и три списка), иначе 0x00.
pub fn character_data(name: &str, full: bool) -> Vec<u8> {
    let mut d = vec![1u8];
    u32le(&mut d, 0xB640_7B93);
    u32le(&mut d, name.len() as u32);
    d.extend_from_slice(name.as_bytes());
    d.extend_from_slice(&GUID);
    d.extend_from_slice(&[0; 24]);
    u32le(&mut d, TIME - 5);
    u32le(&mut d, 0);
    d.push(1);
    if full {
        d.push(0x0F);
        u32le(&mut d, 1);
        u16le(&mut d, 0);
        u32le(&mut d, 0x0B65_6CA0);
        d.extend_from_slice(&[0; 12]);
        u32le(&mut d, 0x0796_8880);
        u16le(&mut d, 0);
        d.push(5);
        u32le(&mut d, 0xFE2F_D02D);
        d.push(PLACE_TEXT.len() as u8);
        d.extend_from_slice(PLACE_TEXT.as_bytes());
        for ids in [&[11u32, 12, 13][..], &[21], &[]] {
            u32le(&mut d, ids.len() as u32);
            for &id in ids {
                u32le(&mut d, id);
            }
        }
    } else {
        d.push(0);
    }
    u32le(&mut d, 0);
    d
}

pub fn voiceover() -> Vec<u8> {
    let mut d = Vec::new();
    u32le(&mut d, 2);
    for i in 0..2u8 {
        u32le(&mut d, 0x7000_0000 + u32::from(i));
        d.extend_from_slice(&(-2i32 - i32::from(i)).to_le_bytes());
        d.extend_from_slice(&[0xC0 + i; 16]);
    }
    d
}

/// Файл персонажа со всеми пятью блоками (последний — непонятный библиотеке).
pub fn character_file() -> Vec<u8> {
    file(&[
        (
            "character_data",
            block(10, 3, Pack::Sized, &character_data("Тест", true)),
        ),
        (
            "player_character",
            block(9, 5, Pack::Sized, &character_full(9)),
        ),
        ("voiceover", block(20, 1, Pack::Plain, &voiceover())),
        (
            "player_knowledge",
            block(15, 100, Pack::Sized, &knowledge(&KNOWLEDGE)),
        ),
        ("fogofwar", block(16, 1, Pack::Streaming, &[0x5A; 3000])),
    ])
}
