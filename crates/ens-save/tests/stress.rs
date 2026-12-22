//! Стресс-тесты разбора и записи на копиях настоящих сохранений и их испорченных вариантах.
//!
//! Цель — не найти «правильный» ответ, а убедиться в безопасности: никаких паник и зависаний,
//! незнакомое сохраняется побайтно, сборка без правок даёт исходные байты, правка одного поля
//! не трогает остальное. Что именно случилось с каждым вариантом (разобран / не разобран и
//! почему), тесты печатают (`--nocapture`); выводы — в `разработка/стресс-тесты-2026-12-06.md`.
//!
//! Образцы: `ENS_SAVE_SAMPLES` или `../../../сейвы-копии` от крейта. Файлы только читаются,
//! запись — во временную папку. Нет образцов — тесты пропускаются с сообщением.

mod common;

use common::{block, file, Pack};
use ens_save::model::{Character, Item, KnownItem};
use ens_save::world::{world_view, Catalog};
use ens_save::{build, check, io, opaque_reasons, parse, Body, DefaultCodec, FrameMode, SaveModel};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

// ------------------------------------------------------------------ образцы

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

/// Файлы персонажа для мутаций: старый формат (v5), сейвы после патча 27063612 (v6),
/// чужой сейв из issue #1 (краска), свежий локальный слот. Каких нет — пропускаются.
const CHARACTER_SAMPLES: [&str; 6] = [
    "песочница/character0.ksd",
    "песочница/патч-27063612-1202-1637/character0.ksd",
    "песочница/локальные-27063612-1202-1720/character0.ksd",
    "чужие/issue1-Proxy1Nick/files/remote/character0.ksd",
    "песочница/local-2026-12-06/character0.ksd",
    "песочница/проклятие-2026-12-06/character0.ksd",
];

const WORLD_SAMPLES: [&str; 3] = [
    "песочница/world0.ksd",
    "песочница/локальные-27063612-1202-1720/world0.ksd",
    "чужие/issue1-Proxy1Nick/files/remote/world0.ksd",
];

fn existing(dir: &Path, list: &[&str]) -> Vec<(String, Vec<u8>)> {
    list.iter()
        .filter_map(|rel| {
            let p = dir.join(rel);
            if p.is_file() {
                Some((rel.to_string(), std::fs::read(p).unwrap()))
            } else {
                eprintln!("пропуск: нет {rel}");
                None
            }
        })
        .collect()
}

fn catalog() -> Option<Catalog> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src/data/items.json");
    match std::fs::read_to_string(&path) {
        Ok(s) => Some(Catalog::from_items_json(&s).unwrap()),
        Err(_) => {
            eprintln!("пропуск: нет {}", path.display());
            None
        }
    }
}

// ------------------------------------------------------------------ разбор файла на блоки

/// Блок файла: имя, заголовок блока (14 байт), распакованное тело и вид кадра.
#[derive(Clone)]
struct RawBlock {
    name: String,
    head: Vec<u8>,
    body: Vec<u8>,
    pack: Pack,
}

fn split(bytes: &[u8]) -> (Vec<u8>, Vec<RawBlock>) {
    let model = parse(bytes).unwrap();
    let blocks = model
        .blocks
        .iter()
        .map(|b| {
            let raw = b.raw.as_slice();
            let head = raw[..14].to_vec();
            let (body, pack) = if raw[9] == 1 {
                let pack = match FrameMode::of_frame(&raw[14..]) {
                    FrameMode::Sized => Pack::Sized,
                    FrameMode::Streaming => Pack::Streaming,
                };
                (zstd::stream::decode_all(&raw[14..]).unwrap(), pack)
            } else {
                (raw[14..].to_vec(), Pack::Plain)
            };
            RawBlock { name: b.name.clone(), head, body, pack }
        })
        .collect();
    (model.header.as_slice().to_vec(), blocks)
}

/// Собрать файл заново: тот же заголовок файла (кроме вычисляемых полей), блоки с заданными телами.
fn join(header: &[u8], blocks: &[RawBlock]) -> Vec<u8> {
    let raws: Vec<(&str, Vec<u8>)> = blocks
        .iter()
        .map(|b| {
            let kind = b.head[8];
            let version = u32::from_le_bytes(b.head[10..14].try_into().unwrap());
            (b.name.as_str(), block(kind, version, b.pack, &b.body))
        })
        .collect();
    let mut out = file(&raws);
    out[12..40].copy_from_slice(&header[12..40]);
    out
}

/// Файл, где тело блока `name` заменено.
fn with_body(header: &[u8], blocks: &[RawBlock], name: &str, body: Vec<u8>) -> Vec<u8> {
    let mut b = blocks.to_vec();
    let i = b.iter().position(|x| x.name == name).unwrap();
    b[i].body = body;
    join(header, &b)
}

fn character_of(model: &SaveModel) -> Option<&Character> {
    model.blocks.iter().find_map(|b| match &b.body {
        Body::Character(c) => Some(c),
        _ => None,
    })
}

fn character_mut(model: &mut SaveModel) -> &mut Character {
    model
        .blocks
        .iter_mut()
        .find_map(|b| match &mut b.body {
            Body::Character(c) => Some(c),
            _ => None,
        })
        .unwrap()
}

/// Итог разбора варианта: «персонаж» / «не разобран: причина».
fn outcome(bytes: &[u8]) -> String {
    let codec = DefaultCodec::default();
    match parse(bytes) {
        Err(e) => format!("файл не читается: {e}"),
        Ok(m) => match character_of(&m) {
            Some(_) => "персонаж разобран".into(),
            None => {
                let why = opaque_reasons(bytes, &codec).unwrap();
                format!("персонаж НЕ разобран: {why:?}")
            }
        },
    }
}

/// Главная проверка безопасности для любого варианта файла: разбор без паники и за разумное
/// время; если контейнер читается — сборка модели без правок даёт исходные байты, а модель
/// переживает JSON без потерь.
fn assert_safe(label: &str, bytes: &[u8]) -> Option<SaveModel> {
    let start = Instant::now();
    let res = catch_unwind(AssertUnwindSafe(|| parse(bytes)));
    let spent = start.elapsed();
    let Ok(res) = res else { panic!("{label}: паника при разборе") };
    assert!(spent < Duration::from_secs(5), "{label}: разбор шёл {spent:?}");
    let model = res.ok()?;
    let rebuilt = build(bytes, &model).unwrap_or_else(|e| panic!("{label}: сборка без правок: {e}"));
    assert!(rebuilt == bytes, "{label}: сборка без правок изменила байты");
    let json = ens_save::to_json(&model).unwrap();
    assert_eq!(ens_save::from_json(&json).unwrap(), model, "{label}: модель не пережила JSON");
    Some(model)
}

// ------------------------------------------------------------------ поиск записей предметов

/// Смещение записи предмета в распакованном теле `player_character` (по байтам начала записи).
fn item_offset(body: &[u8], it: &KnownItem) -> Option<usize> {
    let mut pat = vec![it.slot];
    pat.extend_from_slice(&it.id.to_le_bytes());
    pat.extend_from_slice(&it.count.to_le_bytes());
    let hits: Vec<usize> = body.windows(pat.len()).enumerate().filter(|(_, w)| *w == pat).map(|(i, _)| i).collect();
    (hits.len() == 1).then(|| hits[0])
}

fn known_items(ch: &Character) -> Vec<KnownItem> {
    ch.equipment
        .iter()
        .chain(&ch.main)
        .chain(&ch.extra)
        .filter_map(|i| match i {
            Item::Known(k) => Some(k.clone()),
            Item::Unknown { .. } => None,
        })
        .collect()
}

/// Смещение поля уровня персонажа: после variant(1) + 9×u32 + marker(1) + 20 байт ползунков.
const LEVEL_AT: usize = 1 + 36 + 1 + 20;

// ------------------------------------------------------------------ 1. все сейвы

/// Все сейвы и бэкапы игры из образцов: побайтный roundtrip всех блоков (`check`), причины
/// неразобранных блоков, имя мира и сундуки для каждого файла мира — без паник.
#[test]
fn every_sample_is_safe_and_reasons_are_listed() {
    let Some(dir) = samples_dir() else { return };
    let cat = catalog();
    let codec = DefaultCodec::default();
    let (mut files, mut worlds, mut chests, mut read_only, mut no_entities) = (0, 0, 0, 0, 0);
    let mut reasons = std::collections::BTreeMap::<String, usize>::new();
    for path in check::list_saves(&dir).unwrap() {
        let bytes = std::fs::read(&path).unwrap();
        let label = path.display().to_string();
        assert_safe(&label, &bytes).unwrap_or_else(|| panic!("{label}: не читается"));
        for (name, why) in opaque_reasons(&bytes, &codec).unwrap() {
            *reasons.entry(format!("{name}: {why}")).or_default() += 1;
        }
        files += 1;
        let is_world = path.file_name().unwrap().to_string_lossy().starts_with("world");
        if let (true, Some(cat)) = (is_world, &cat) {
            let v = world_view(&bytes, cat, &codec).unwrap();
            worlds += 1;
            chests += v.chests.len();
            read_only += v.chests.iter().filter(|c| c.read_only.is_some()).count();
            // Бэкапы игры, где есть только `world_metadata` (мир ещё без сущностей): сундуков нет, и
            // это не отказ разбора (Н2).
            let only_meta = parse(&bytes).unwrap().blocks.iter().all(|b| b.name != "entity_chunk00");
            if only_meta {
                no_entities += 1;
                assert!(v.problem.is_none() && v.chests.is_empty(), "{label}: мир без блока сущностей — {:?}", v.problem);
            } else if let Some(p) = v.problem {
                *reasons.entry(format!("мир: {p}")).or_default() += 1;
            }
        }
    }
    eprintln!("файлов {files}, миров {worlds} (без блока сущностей {no_entities}), сундуков {chests}, из них только для чтения {read_only}");
    for (r, n) in &reasons {
        eprintln!("  {n} × {r}");
    }
    assert!(files > 0);
    assert!(reasons.is_empty(), "у описанных блоков есть причины отказа: {reasons:?}");
}

// ------------------------------------------------------------------ 2. мутации персонажа

/// Неизвестные биты признаков у одной записи предмета. Сейчас из-за одной такой вещи не
/// читается весь персонаж (как было с краской `0x08`); тест следит, что это хотя бы безопасно:
/// без паники, сборка без правок даёт те же байты.
#[test]
fn unknown_item_flag_bits() {
    let Some(dir) = samples_dir() else { return };
    for (rel, bytes) in existing(&dir, &CHARACTER_SAMPLES) {
        let (header, blocks) = split(&bytes);
        let model = parse(&bytes).unwrap();
        let Some(ch) = character_of(&model) else { continue };
        let pc = blocks.iter().find(|b| b.name == "player_character").unwrap();
        let Some((it, at)) = known_items(ch).into_iter().find_map(|it| Some((it.clone(), item_offset(&pc.body, &it)?))) else {
            eprintln!("{rel}: нет однозначной записи предмета");
            continue;
        };
        for bit in [0x40u8, 0x80] {
            let mut body = pc.body.clone();
            body[at + 7] |= bit;
            let v = with_body(&header, &blocks, "player_character", body);
            let label = format!("{rel}: предмет {:08X}, бит 0x{bit:02X}", it.id);
            assert_safe(&label, &v);
            eprintln!("{label}: {}", outcome(&v));
        }
    }
}

/// Обрезанные и удлинённые тела всех описанных блоков персонажа: на каждом байте конца и
/// с лишними байтами в конце. Без паник; разобранная модель собирается в те же байты.
#[test]
fn truncated_and_extended_bodies() {
    let Some(dir) = samples_dir() else { return };
    for (rel, bytes) in existing(&dir, &CHARACTER_SAMPLES) {
        let (header, blocks) = split(&bytes);
        for b in &blocks {
            if !["player_character", "character_data", "player_knowledge", "voiceover"].contains(&b.name.as_str()) {
                continue;
            }
            let n = b.body.len();
            // Все длины для маленьких тел, иначе шаг: начало, конец и середина.
            let cuts: Vec<usize> = if n <= 600 { (0..n).collect() } else { (0..n).step_by(n / 300 + 1).chain(n.saturating_sub(64)..n).collect() };
            let mut parsed_short = 0;
            for cut in cuts {
                let v = with_body(&header, &blocks, &b.name, b.body[..cut].to_vec());
                if let Some(m) = assert_safe(&format!("{rel} {} до {cut}", b.name), &v) {
                    let still = m.blocks.iter().any(|x| x.name == b.name && !matches!(x.body, Body::Opaque {}));
                    parsed_short += usize::from(still);
                }
            }
            let mut extended = Vec::new();
            for extra in [1usize, 2, 8, 30, 100] {
                let mut body = b.body.clone();
                body.extend(std::iter::repeat_n(0u8, extra));
                let v = with_body(&header, &blocks, &b.name, body);
                assert_safe(&format!("{rel} {} +{extra}", b.name), &v);
                let m = parse(&v).unwrap();
                let still = m.blocks.iter().any(|x| x.name == b.name && !matches!(x.body, Body::Opaque {}));
                extended.push(format!("+{extra}:{}", if still { "разобран" } else { "НЕ разобран" }));
            }
            eprintln!("{rel} {}: обрезанных разобрано {parsed_short}; лишние нули {}", b.name, extended.join(" "));
        }
    }
}

/// Огромные счётчики навыков и эффектов: без паники и без попытки выделить гигабайты.
#[test]
fn huge_counters() {
    let Some(dir) = samples_dir() else { return };
    for (rel, bytes) in existing(&dir, &CHARACTER_SAMPLES) {
        let (header, blocks) = split(&bytes);
        let model = parse(&bytes).unwrap();
        let Some(ch) = character_of(&model) else { continue };
        let pc = blocks.iter().find(|b| b.name == "player_character").unwrap();
        let skills_at = LEVEL_AT + 8;
        let effects_at = skills_at + 4 + 5 * ch.skills.len();
        for (what, at) in [("навыки", skills_at), ("эффекты", effects_at)] {
            for n in [u32::MAX, 0x8000_0000, 0x0100_0000, 65_536] {
                let mut body = pc.body.clone();
                body[at..at + 4].copy_from_slice(&n.to_le_bytes());
                let v = with_body(&header, &blocks, "player_character", body);
                assert_safe(&format!("{rel}: счётчик {what} = {n}"), &v);
            }
        }
        // character_data: длина имени
        let cd = blocks.iter().find(|b| b.name == "character_data").unwrap();
        let mut body = cd.body.clone();
        body[5..9].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_safe(&format!("{rel}: длина имени u32::MAX"), &with_body(&header, &blocks, "character_data", body));
    }
}

/// Нули и наибольшие значения уровня, опыта, количества, прочности, уровня предмета, чужой id:
/// игра (или мод) может записать что угодно. Персонаж должен читаться, а правка другого поля —
/// собираться, не трогая эти значения.
#[test]
fn extreme_values_are_read_and_kept() {
    let Some(dir) = samples_dir() else { return };
    for (rel, bytes) in existing(&dir, &CHARACTER_SAMPLES) {
        let (header, blocks) = split(&bytes);
        let model = parse(&bytes).unwrap();
        let Some(ch) = character_of(&model) else { continue };
        let pc = blocks.iter().find(|b| b.name == "player_character").unwrap();

        let mut variants: Vec<(String, Vec<u8>)> = Vec::new();
        for (what, at) in [("уровень", LEVEL_AT), ("опыт", LEVEL_AT + 4)] {
            for v in [0u32, u32::MAX] {
                let mut body = pc.body.clone();
                body[at..at + 4].copy_from_slice(&v.to_le_bytes());
                variants.push((format!("{what} = {v}"), body));
            }
        }
        for it in known_items(ch) {
            let Some(at) = item_offset(&pc.body, &it) else { continue };
            for count in [0u16, u16::MAX] {
                let mut body = pc.body.clone();
                body[at + 5..at + 7].copy_from_slice(&count.to_le_bytes());
                variants.push((format!("предмет {:08X} количество {count}", it.id), body));
            }
            let mut body = pc.body.clone();
            body[at + 1..at + 5].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
            variants.push((format!("предмет {:08X} -> чужой id DEADBEEF", it.id), body));
            let mut p = at + 8;
            if it.level.is_some() {
                for lvl in [0u8, 255] {
                    let mut body = pc.body.clone();
                    body[p] = lvl;
                    variants.push((format!("предмет {:08X} уровень {lvl}", it.id), body));
                }
                p += 1;
            }
            if it.durability.is_some() {
                for (cur, max) in [(0u32, 0u32), (u32::MAX, u32::MAX), (500, 1), (0, u32::MAX)] {
                    let mut body = pc.body.clone();
                    body[p..p + 4].copy_from_slice(&cur.to_le_bytes());
                    body[p + 4..p + 8].copy_from_slice(&max.to_le_bytes());
                    variants.push((format!("предмет {:08X} прочность {cur}/{max}", it.id), body));
                }
            }
            break; // одной записи с полями достаточно; остальные устроены так же
        }

        for (what, body) in variants {
            let label = format!("{rel}: {what}");
            let v = with_body(&header, &blocks, "player_character", body);
            let mut m = assert_safe(&label, &v).unwrap();
            assert!(character_of(&m).is_some(), "{label}: персонаж не разобран ({})", outcome(&v));
            // Правка другого поля (уровень +1, а при уровне u32::MAX — −1) собирается и не трогает
            // остальное.
            let c = character_mut(&mut m);
            c.level = if c.level == u32::MAX { c.level - 1 } else { c.level + 1 };
            let before = character_of(&parse(&v).unwrap()).unwrap().clone();
            match io::build_checked(&v, &m) {
                Ok(out) => {
                    let after = parse(&out).unwrap();
                    let a = character_of(&after).unwrap();
                    assert_eq!((&a.main, &a.extra, &a.equipment), (&before.main, &before.extra, &before.equipment), "{label}");
                }
                Err(e) => eprintln!("{label}: правка уровня ОТКЛОНЕНА: {e}"),
            }
        }
    }
}

/// Пустой инвентарь, полный (слоты 0..39 контейнера A) и «переполненный» (слот 40, больше 255
/// записей): запись, повторное чтение; отказ — без паники и без изменения файла.
#[test]
fn empty_and_overfull_inventory() {
    let Some(dir) = samples_dir() else { return };
    for (rel, bytes) in existing(&dir, &CHARACTER_SAMPLES) {
        let model = parse(&bytes).unwrap();
        let Some(ch) = character_of(&model) else { continue };
        if ch.directory.is_none() {
            eprintln!("{rel}: у персонажа нет каталога контейнеров — пропуск");
            continue;
        }
        let Some(sample) = ch.main.iter().find_map(|i| match i {
            Item::Known(k) if k.count > 0 && k.durability.is_none() && k.level.is_none() => Some(k.clone()),
            _ => None,
        }) else {
            continue;
        };
        let fill = |slots: std::ops::Range<u16>| -> Vec<Item> {
            slots.map(|s| Item::Known(KnownItem { slot: s as u8, ..sample.clone() })).collect()
        };
        let cases: Vec<(&str, Vec<Item>)> = vec![
            ("пустой", vec![]),
            ("полный 0..39", fill(0..40)),
            ("слот 40", fill(0..41)),
            ("256 записей", (0..256).map(|_| Item::Known(sample.clone())).collect()),
        ];
        for (what, main) in cases {
            let mut m = model.clone();
            character_mut(&mut m).main = main.clone();
            let label = format!("{rel}: инвентарь {what}");
            match catch_unwind(AssertUnwindSafe(|| io::build_checked(&bytes, &m))) {
                Err(_) => panic!("{label}: паника"),
                Ok(Ok(out)) => {
                    let back = parse(&out).unwrap();
                    assert_eq!(character_of(&back).unwrap().main, main, "{label}: перечитано не то");
                    assert_safe(&label, &out);
                    eprintln!("{label}: записано");
                }
                Ok(Err(e)) => {
                    eprintln!("{label}: отказ: {e}");
                    // Н3: 256 записей — отказ по числу записей, а не по порядку ячеек
                    if what == "256 записей" {
                        assert!(e.contains("до 255"), "{label}: {e}");
                    }
                }
            }
        }
    }
}

/// Незнакомый вид записи эффекта (бит `0x20`, маска `0x2C`) с разной длиной остатка, один и
/// несколько подряд: без паники и без долгого перебора.
#[test]
fn unknown_effect_kinds() {
    let Some(dir) = samples_dir() else { return };
    let mut wrong_lengths = 0;
    for (rel, bytes) in existing(&dir, &CHARACTER_SAMPLES) {
        let (header, blocks) = split(&bytes);
        let model = parse(&bytes).unwrap();
        let Some(ch) = character_of(&model) else { continue };
        let pc = blocks.iter().find(|b| b.name == "player_character").unwrap();
        let effects_at = LEVEL_AT + 8 + 4 + 5 * ch.skills.len();
        let n = u32::from_le_bytes(pc.body[effects_at..effects_at + 4].try_into().unwrap()) as usize;
        let list_end = effects_at + 4 + ch.effects.iter().map(|e| 4 + 16 + 2 + e.rest.len()).sum::<usize>();
        for (count, rest_len) in [(1usize, 0usize), (1, 6), (1, 13), (1, 32), (1, 40), (2, 6), (3, 9), (4, 4)] {
            let mut body = pc.body[..effects_at].to_vec();
            body.extend_from_slice(&((n + count) as u32).to_le_bytes());
            body.extend_from_slice(&pc.body[effects_at + 4..list_end]);
            for k in 0..count {
                body.extend_from_slice(&(0x1234_0000u32 + k as u32).to_le_bytes());
                body.extend_from_slice(&[0x11; 16]);
                body.extend_from_slice(&0x2Cu16.to_le_bytes());
                body.extend((0..rest_len).map(|i| (i * 37 + k) as u8));
            }
            body.extend_from_slice(&pc.body[list_end..]);
            let v = with_body(&header, &blocks, "player_character", body);
            let label = format!("{rel}: {count} эффект(а) вида 0x2C, остаток {rest_len} байт");
            let start = Instant::now();
            let m = assert_safe(&label, &v).unwrap();
            let spent = start.elapsed();
            // Если длина угадана, она обязана быть верной: иначе предметы после эффектов читаются
            // со сдвигом, и правка инвентаря испортит сейв.
            let wrong = character_of(&m).map(|c| {
                c.effects.iter().filter(|e| e.kind == 0x2C).filter(|e| e.rest.len() != rest_len).count()
            });
            eprintln!("{label}: {} ({spent:?}){}", outcome(&v), match wrong {
                Some(w) if w > 0 => format!(" — НЕВЕРНАЯ длина у {w}"),
                _ => String::new(),
            });
            wrong_lengths += wrong.unwrap_or(0);
        }
    }
    eprintln!("неверно угаданных длин: {wrong_lengths}");
}

/// Простой fuzz: случайные байты в распакованных телах блоков персонажа и в самом файле
/// (заголовок, таблица, сжатые кадры). Детерминированный генератор — повторяемо.
#[test]
fn random_byte_fuzz() {
    let Some(dir) = samples_dir() else { return };
    let iterations: usize = std::env::var("ENS_FUZZ_ITER").ok().and_then(|v| v.parse().ok()).unwrap_or(150);
    let mut rng = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let (mut parsed, mut opaque, mut broken) = (0, 0, 0);
    for (rel, bytes) in existing(&dir, &CHARACTER_SAMPLES) {
        let (header, blocks) = split(&bytes);
        for i in 0..iterations {
            // тела блоков
            let bi = (next() as usize) % blocks.len();
            let mut bs = blocks.clone();
            let body = &mut bs[bi].body;
            if body.is_empty() {
                continue;
            }
            for _ in 0..1 + next() % 4 {
                let at = (next() as usize) % body.len();
                body[at] = next() as u8;
            }
            let v = join(&header, &bs);
            match assert_safe(&format!("{rel} fuzz тела {i} ({})", bs[bi].name), &v) {
                Some(m) if matches!(m.blocks[bi].body, Body::Opaque {}) => opaque += 1,
                Some(_) => parsed += 1,
                None => broken += 1,
            }
            // сам файл
            let mut raw = bytes.clone();
            for _ in 0..1 + next() % 3 {
                let at = (next() as usize) % raw.len();
                raw[at] = next() as u8;
            }
            if assert_safe(&format!("{rel} fuzz файла {i}"), &raw).is_none() {
                broken += 1;
            }
        }
    }
    eprintln!("fuzz: блок разобран {parsed}, блок не разобран {opaque}, файл не читается {broken}");
}

/// Отсутствующие блоки: файл персонажа без каждого из блоков по очереди. Имя и уровень для
/// списка слотов — отказ «нет персонажа», а не паника.
#[test]
fn missing_blocks() {
    let Some(dir) = samples_dir() else { return };
    for (rel, bytes) in existing(&dir, &CHARACTER_SAMPLES[..2]) {
        let (header, blocks) = split(&bytes);
        for skip in 0..blocks.len() {
            let rest: Vec<RawBlock> = blocks.iter().enumerate().filter(|(i, _)| *i != skip).map(|(_, b)| b.clone()).collect();
            let v = join(&header, &rest);
            let label = format!("{rel} без {}", blocks[skip].name);
            let m = assert_safe(&label, &v).unwrap();
            let summary = io::summary_of(&m);
            eprintln!("{label}: имя и уровень {:?}", summary.as_ref().map(|s| s.level));
        }
        // Пустой файл: контейнер без блоков.
        let v = join(&header, &[]);
        let m = assert_safe(&format!("{rel}: без блоков"), &v).unwrap();
        assert!(io::summary_of(&m).is_err());
        // Блок персонажа дважды.
        let mut twice = blocks.clone();
        let pc = twice.iter().find(|b| b.name == "player_character").unwrap().clone();
        twice.push(pc);
        assert_safe(&format!("{rel}: два блока персонажа"), &join(&header, &twice));
    }
}

/// Мир: испорченное тело `entity_chunk00` (случайные байты, обрезка) и отсутствие блоков —
/// имя и сундуки читаются без паники и быстро; сборка без правок даёт те же байты.
#[test]
fn world_mutations() {
    let Some(dir) = samples_dir() else { return };
    let Some(cat) = catalog() else { return };
    let codec = DefaultCodec::default();
    let mut rng = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    for (rel, bytes) in existing(&dir, &WORLD_SAMPLES) {
        let (header, blocks) = split(&bytes);
        let base = world_view(&bytes, &cat, &codec).unwrap();
        let Some(ei) = blocks.iter().position(|b| b.name == "entity_chunk00") else { continue };
        assert_eq!(base.unread, 0, "{rel}: в целом мире все сундуки прочитаны");
        let (mut lost, mut unread) = (0, 0);
        for i in 0..20 {
            let mut bs = blocks.clone();
            let body = &mut bs[ei].body;
            for _ in 0..1 + next() % 8 {
                let at = (next() as usize) % body.len();
                body[at] = next() as u8;
            }
            if i % 5 == 4 {
                let cut = (next() as usize) % body.len();
                body.truncate(cut);
            }
            let v = join(&header, &bs);
            assert_safe(&format!("{rel} мир fuzz {i}"), &v);
            let start = Instant::now();
            let view = catch_unwind(AssertUnwindSafe(|| world_view(&v, &cat, &codec))).unwrap_or_else(|_| panic!("{rel} мир fuzz {i}: паника"));
            assert!(start.elapsed() < Duration::from_secs(10), "{rel}: сундуки читались {:?}", start.elapsed());
            let view = view.unwrap();
            lost += base.chests.len().saturating_sub(view.chests.len());
            unread += view.unread;
        }
        eprintln!("{rel}: сундуков {}, при порче пропало в сумме {lost}, из них видно как «не прочитано» {unread}", base.chests.len());
        for skip in ["entity_chunk00", "world_metadata"] {
            let rest: Vec<RawBlock> = blocks.iter().filter(|b| b.name != skip).cloned().collect();
            let v = join(&header, &rest);
            let view = world_view(&v, &cat, &codec).unwrap();
            eprintln!("{rel} без {skip}: имя {:?}, сундуков {}, проблема {:?}", view.name, view.chests.len(), view.problem);
            if skip == "entity_chunk00" {
                assert!(view.problem.is_none() && view.chests.is_empty(), "{rel}: мир без сущностей — пустой, не ошибка (Н2)");
            }
        }
    }
}

// ------------------------------------------------------------------ 3. окружение

/// Запись на диск по длинному пути (больше 260 знаков) с кириллицей и пробелами, бэкап в
/// такую же папку; повторное чтение. Папка бэкапов недоступна (на её месте файл) — отказ,
/// сейв не изменён. Сейв изменился после открытия — отказ «changed».
#[test]
fn write_long_cyrillic_paths_and_failures() {
    let Some(dir) = samples_dir() else { return };
    let Some((rel, bytes)) = existing(&dir, &CHARACTER_SAMPLES).into_iter().find(|(_, b)| character_of(&parse(b).unwrap()).is_some()) else { return };
    let tmp = tempfile::tempdir().unwrap();
    let mut save_dir = tmp.path().join("Мои документы с пробелами");
    while save_dir.as_os_str().len() < 300 {
        save_dir = save_dir.join("Очень длинная папка сохранений Enshrouded");
    }
    std::fs::create_dir_all(&save_dir).unwrap();
    let target = save_dir.join("character0.ksd");
    std::fs::write(&target, &bytes).unwrap();
    let root = save_dir.join("Бэкапы программы");
    let sha = io::sha256_hex(&bytes);

    let mut m = parse(&bytes).unwrap();
    character_mut(&mut m).level += 1;
    let w = io::write_model(&target, &sha, &m, &root, "2026-12-06_12-00-00").unwrap_or_else(|e| panic!("{rel}: {e}"));
    assert!(!w.backup.is_empty());
    assert_eq!(std::fs::read(&w.backup).unwrap(), bytes, "бэкап = исходный файл");
    let now = std::fs::read(&target).unwrap();
    assert_eq!(character_of(&parse(&now).unwrap()).unwrap().level, character_of(&m).unwrap().level);
    assert_eq!(io::sha256_hex(&now), w.sha256);

    // Сейв изменился после открытия (старый отпечаток) — отказ, файл не тронут.
    let err = io::write_model(&target, &sha, &m, &root, "2026-12-06_12-00-01").unwrap_err();
    assert_eq!(err, io::CHANGED_MSG);
    assert_eq!(std::fs::read(&target).unwrap(), now);

    // Папка бэкапов недоступна: на месте корня — файл.
    let blocked = save_dir.join("нет-папки");
    std::fs::write(&blocked, b"x").unwrap();
    let mut m2 = w.model.clone();
    character_mut(&mut m2).level += 1;
    let err = io::write_model(&target, &w.sha256, &m2, &blocked, "2026-12-06_12-00-02").unwrap_err();
    eprintln!("папка бэкапов недоступна: {err}");
    assert!(err.starts_with("backup-failed"), "{err}");
    assert_eq!(std::fs::read(&target).unwrap(), now, "сейв не изменён");
    assert!(!PathBuf::from(format!("{}.tmp", target.display())).exists());
}

/// Два предмета в одной ячейке или ячейки не по порядку в исходном файле (так может записать
/// мод или будущая версия игры): персонаж читается, а правка уровня — собирается ли?
#[test]
fn duplicate_slots_in_original() {
    let Some(dir) = samples_dir() else { return };
    for (rel, bytes) in existing(&dir, &CHARACTER_SAMPLES) {
        let (header, blocks) = split(&bytes);
        let model = parse(&bytes).unwrap();
        let Some(ch) = character_of(&model) else { continue };
        let pc = blocks.iter().find(|b| b.name == "player_character").unwrap();
        let known: Vec<KnownItem> = ch.main.iter().filter_map(|i| match i {
            Item::Known(k) => Some(k.clone()),
            Item::Unknown { .. } => None,
        }).collect();
        let (Some(a), Some(b)) = (known.first(), known.get(1)) else { continue };
        let Some(at) = item_offset(&pc.body, b) else { continue };
        let mut body = pc.body.clone();
        body[at] = a.slot;
        let v = with_body(&header, &blocks, "player_character", body);
        let label = format!("{rel}: два предмета в ячейке {}", a.slot);
        let mut m = assert_safe(&label, &v).unwrap();
        assert!(character_of(&m).is_some(), "{label}: персонаж не разобран");
        character_mut(&mut m).level += 1;
        match io::build_checked(&v, &m) {
            Ok(_) => eprintln!("{label}: правка уровня записана"),
            Err(e) => eprintln!("{label}: правка уровня ОТКЛОНЕНА: {e}"),
        }
    }
    // Ячейка дальше 39 у последней вещи (моды на размер инвентаря).
    for (rel, bytes) in existing(&dir, &CHARACTER_SAMPLES) {
        let (header, blocks) = split(&bytes);
        let model = parse(&bytes).unwrap();
        let Some(ch) = character_of(&model) else { continue };
        let pc = blocks.iter().find(|b| b.name == "player_character").unwrap();
        let Some(Item::Known(last)) = ch.main.last() else { continue };
        let Some(at) = item_offset(&pc.body, last) else { continue };
        let mut body = pc.body.clone();
        body[at] = 60;
        let v = with_body(&header, &blocks, "player_character", body);
        let label = format!("{rel}: вещь в ячейке 60");
        let mut m = assert_safe(&label, &v).unwrap();
        assert!(character_of(&m).is_some(), "{label}: персонаж не разобран");
        let moved = |m: &ens_save::SaveModel, slot: u8| {
            let mut m = m.clone();
            if let Some(Item::Known(k)) = character_mut(&mut m).main.last_mut() {
                k.slot = slot;
            }
            m
        };
        // Н1: предел ячейки — наибольшая ячейка исходника; переложить в 59 можно, в 61 — нет
        let prev = ch.main.iter().rev().nth(1).and_then(|i| if let Item::Known(k) = i { Some(k.slot) } else { None });
        if prev.is_none_or(|p| p < 59) {
            io::build_checked(&v, &moved(&m, 59)).unwrap_or_else(|e| panic!("{label}: в ячейку 59 не переложено: {e}"));
            let e = io::build_checked(&v, &moved(&m, 61)).unwrap_err();
            assert!(e.contains("слот больше 60"), "{label}: {e}");
            eprintln!("{label}: в ячейку 59 переложено, в 61 — отказ");
        }
        character_mut(&mut m).level += 1;
        match io::build_checked(&v, &m) {
            Ok(_) => eprintln!("{label}: правка уровня записана"),
            Err(e) => eprintln!("{label}: правка уровня ОТКЛОНЕНА: {e}"),
        }
    }
}
