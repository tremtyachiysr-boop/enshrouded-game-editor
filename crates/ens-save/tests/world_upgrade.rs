//! Улучшение сундука ([`WorldEdit::Upgrade`]) на копиях локального мира «442» сборки 27063612:
//! - до: `сейвы-копии/перед-проверки-1.0-1202-1748/local-default/world0.ksd` (9 сундуков, 9 шаблонов);
//! - после улучшения в игре: `сейвы-копии/песочница/сундуки-улучшения-1202-1821/world0.ksd` (первый
//!   сундук Box 24 -> 32, второй 24 -> 40; игра дописала два шаблона в таблицу).
//!
//! Файлы только читаются. Нет файла — тест пропускается с сообщением.
#![cfg(feature = "native-zstd")]

use ens_save::world::{apply_edits, world_view, Catalog, Chest, WorldEdit};
use ens_save::{parse, DefaultCodec, KnownItem};
use std::fs;
use std::path::PathBuf;

const BOX_24: u32 = 213_939_880;
const BOX_32: u32 = 3_642_338_342;
const BOX_40: u32 = 4_204_849_649;
const BOX_56: u32 = 2_834_235_854;
const MAGIC_24: u32 = 4_044_650_321;
const MAGIC_72: u32 = 30_818_586;

fn catalog() -> Catalog {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src/data/items.json");
    Catalog::from_items_json(&fs::read_to_string(path).unwrap()).unwrap()
}

fn sample(rel: &str) -> Option<Vec<u8>> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../сейвы-копии").join(rel);
    if p.is_file() {
        Some(fs::read(p).unwrap())
    } else {
        eprintln!("пропуск: нет {}", p.display());
        None
    }
}

fn before() -> Option<Vec<u8>> {
    sample("перед-проверки-1.0-1202-1748/local-default/world0.ksd")
}

fn game_after() -> Option<Vec<u8>> {
    sample("песочница/сундуки-улучшения-1202-1821/world0.ksd")
}

fn chests(file: &[u8], cat: &Catalog) -> Vec<Chest> {
    world_view(file, cat, &DefaultCodec::default()).unwrap().chests
}

fn edit(file: &[u8], edits: &[WorldEdit], cat: &Catalog) -> Result<Vec<u8>, String> {
    apply_edits(file, edits, cat, &DefaultCodec::default()).map_err(|e| e.to_string())
}

fn items(c: &Chest) -> Vec<KnownItem> {
    c.items.iter().map(|i| i.item.clone()).collect()
}

/// Сырые блоки файла: имя и байты целиком.
fn blocks(file: &[u8]) -> Vec<(String, Vec<u8>)> {
    parse(file).unwrap().blocks.iter().map(|b| (b.name.clone(), b.raw.0.clone())).collect()
}

/// Распакованное тело `entity_chunk00`.
fn entity_body(file: &[u8]) -> Vec<u8> {
    let raw = blocks(file).into_iter().find(|(n, _)| n == "entity_chunk00").unwrap().1;
    assert_eq!(raw[9], 1, "блок сжат");
    zstd::decode_all(&raw[14..]).unwrap()
}

fn table(body: &[u8]) -> Vec<[u8; 16]> {
    let n = usize::from(u16::from_le_bytes([body[0], body[1]]));
    (0..n).map(|i| body[2 + 16 * i..18 + 16 * i].try_into().unwrap()).collect()
}

/// Все блоки, кроме `entity_chunk00`, — байт в байт.
fn other_blocks_same(a: &[u8], b: &[u8]) {
    let (x, y) = (blocks(a), blocks(b));
    assert_eq!(x.len(), y.len());
    for ((n1, r1), (n2, r2)) in x.iter().zip(&y) {
        assert_eq!(n1, n2);
        if n1 != "entity_chunk00" {
            assert!(r1 == r2, "блок {n1} изменился");
        }
    }
}

/// Первый сундук вида `prefab` с предметами (или любой, если с предметами нет).
fn pick(cs: &[Chest], prefab: u32) -> Chest {
    let of: Vec<&Chest> = cs.iter().filter(|c| c.prefab == prefab).collect();
    (*of.iter().find(|c| !c.items.is_empty()).or(of.first()).expect("нет сундука нужного вида")).clone()
}

#[test]
fn box_24_to_32_keeps_contents_and_other_bytes() {
    let Some(file) = before() else { return };
    let cat = catalog();
    let cs = chests(&file, &cat);
    assert_eq!(cs.len(), 9);
    let c = pick(&cs, BOX_24);
    assert!(!c.items.is_empty() && c.read_only.is_none());
    assert_eq!(c.upgrades.iter().map(|u| (u.prefab, u.capacity)).collect::<Vec<_>>(), [(BOX_32, 32), (BOX_40, 40), (BOX_56, 56)]);

    let out = edit(&file, &[WorldEdit::Upgrade { chest: c.at, prefab: BOX_24, to: BOX_32 }], &cat).unwrap();
    other_blocks_same(&file, &out);

    // сундук на 32 ячейки с тем же содержимым; остальные — как были (адреса сдвинуты на шаблон в таблице)
    let after = chests(&out, &cat);
    assert_eq!(after.len(), cs.len());
    for (old, new) in cs.iter().zip(&after) {
        assert_eq!(new.at, old.at + 16);
        assert!(new.read_only.is_none());
        assert_eq!(items(new), items(old));
        if old.at == c.at {
            assert_eq!((new.prefab, new.capacity), (BOX_32, 32));
            assert_eq!(new.upgrades.iter().map(|u| u.prefab).collect::<Vec<_>>(), [BOX_40, BOX_56]);
        } else {
            assert_eq!((new.prefab, new.capacity), (old.prefab, old.capacity));
        }
    }

    // тело: прежняя таблица + шаблон сундука 32 в конце; дальше — прежние байты, кроме номера шаблона,
    // префаба и байта рядов этого сундука
    let (b0, b1) = (entity_body(&file), entity_body(&out));
    let (t0, t1) = (table(&b0), table(&b1));
    assert_eq!(t1.len(), t0.len() + 1);
    assert_eq!(t1[..t0.len()], t0[..]);
    let gb = table(&entity_body(&game_after().unwrap_or_else(|| file.clone())));
    assert!(gb.contains(&t1[t0.len()]) || gb.len() == t0.len(), "дописан шаблон сундука 32 (есть и в таблице игры)");
    let (s0, s1) = (2 + 16 * t0.len(), 2 + 16 * t1.len());
    assert_eq!(b1.len() - s1, b0.len() - s0);
    let diff: Vec<usize> = (0..b0.len() - s0).filter(|&k| b0[s0 + k] != b1[s1 + k]).map(|k| s0 + k).collect();
    let idx = (c.at - 3..c.at - 1).collect::<Vec<_>>();
    assert!(diff.iter().all(|k| idx.contains(k) || (c.at..c.at + 5).contains(k)), "лишние изменения: {diff:?}");
    assert_eq!(u16::from_le_bytes([b1[c.at + 16 - 3], b1[c.at + 16 - 2]]) as usize, t0.len());
    assert_eq!(b1[c.at + 16 + 4], 4, "рядов 4");
}

#[test]
fn record_matches_what_the_game_wrote() {
    // первый сундук Box игра улучшила до 32: запись сундука (с префаба до конца предметов) у нас та же
    let (Some(file), Some(game)) = (before(), game_after()) else { return };
    let cat = catalog();
    let cs = chests(&file, &cat);
    let gs = chests(&game, &cat);
    let c = cs.iter().find(|c| c.prefab == BOX_24).unwrap().clone();
    let g = gs.iter().find(|g| g.prefab == BOX_32).unwrap();
    assert_eq!(items(&c), items(g));
    let out = edit(&file, &[WorldEdit::Upgrade { chest: c.at, prefab: BOX_24, to: BOX_32 }], &cat).unwrap();
    let ours = chests(&out, &cat).into_iter().find(|x| x.at == c.at + 16).unwrap();
    let (bo, bg) = (entity_body(&out), entity_body(&game));
    assert_eq!(bo[ours.at - 1..ours.end], bg[g.at - 1..g.end]);
}

#[test]
fn two_steps_at_once_add_only_the_final_template() {
    let Some(file) = before() else { return };
    let cat = catalog();
    let cs = chests(&file, &cat);
    let c = pick(&cs, BOX_24);
    let out = edit(&file, &[WorldEdit::Upgrade { chest: c.at, prefab: BOX_24, to: BOX_40 }], &cat).unwrap();
    other_blocks_same(&file, &out);
    let new = chests(&out, &cat).into_iter().find(|x| x.at == c.at + 16).unwrap();
    assert_eq!((new.prefab, new.capacity), (BOX_40, 40));
    assert_eq!(items(&new), items(&c));
    assert_eq!(table(&entity_body(&out)).len(), table(&entity_body(&file)).len() + 1);
}

#[test]
fn template_already_in_table_is_reused() {
    // в мире после игры шаблоны 32 и 40 уже есть: улучшение Box 24 -> 32 таблицу не меняет
    let Some(file) = game_after() else { return };
    let cat = catalog();
    let cs = chests(&file, &cat);
    let c = pick(&cs, BOX_24);
    let out = edit(&file, &[WorldEdit::Upgrade { chest: c.at, prefab: BOX_24, to: BOX_32 }], &cat).unwrap();
    other_blocks_same(&file, &out);
    let (b0, b1) = (entity_body(&file), entity_body(&out));
    assert_eq!(b0.len(), b1.len());
    assert_eq!(table(&b0), table(&b1));
    let diff: Vec<usize> = (0..b0.len()).filter(|&k| b0[k] != b1[k]).collect();
    assert!(diff.iter().all(|&k| (c.at - 3..c.at + 5).contains(&k)), "{diff:?}");
    let new = chests(&out, &cat).into_iter().find(|x| x.at == c.at).unwrap();
    assert_eq!((new.prefab, new.capacity, items(&new)), (BOX_32, 32, items(&c)));
    // магический сундук — до 72 одним шагом
    let m = pick(&cs, MAGIC_24);
    let out = edit(&file, &[WorldEdit::Upgrade { chest: m.at, prefab: MAGIC_24, to: MAGIC_72 }], &cat).unwrap();
    let new = chests(&out, &cat).into_iter().find(|x| x.at == m.at + 16).unwrap();
    assert_eq!((new.prefab, new.capacity, items(&new)), (MAGIC_72, 72, items(&m)));
    assert!(new.upgrades.is_empty(), "72 — последний");
}

#[test]
fn upgrade_with_new_items_in_new_cells() {
    let Some(file) = before() else { return };
    let cat = catalog();
    let cs = chests(&file, &cat);
    let c = pick(&cs, BOX_24);
    let before_items = items(&c);
    let mut after_items = before_items.clone();
    after_items.push(KnownItem { slot: 31, ..before_items[0].clone() });
    let edits = [
        WorldEdit::Upgrade { chest: c.at, prefab: BOX_24, to: BOX_32 },
        WorldEdit::Chest { chest: c.at, prefab: BOX_24, before: before_items, after: after_items.clone() },
    ];
    let out = edit(&file, &edits, &cat).unwrap();
    let new = chests(&out, &cat).into_iter().find(|x| x.at == c.at + 16).unwrap();
    assert_eq!((new.prefab, new.capacity), (BOX_32, 32));
    assert_eq!(items(&new), after_items);
}

#[test]
fn enchant_and_enchant_with_upgrade_keep_items() {
    // Box 24 -> Magic 24 и Box 24 -> Magic 72 одной правкой: предметы те же, шаблон дописан
    let Some(file) = before() else { return };
    let cat = catalog();
    let cs = chests(&file, &cat);
    let c = pick(&cs, BOX_24);
    for (to, cap) in [(MAGIC_24, 24), (MAGIC_72, 72)] {
        let out = edit(&file, &[WorldEdit::Upgrade { chest: c.at, prefab: BOX_24, to }], &cat).unwrap();
        other_blocks_same(&file, &out);
        // шаблон Magic в таблице мог уже быть (тогда ничего не сдвигается) — ищем по номеру среди сундуков
        let idx = cs.iter().position(|x| x.at == c.at).unwrap();
        let new = chests(&out, &cat).into_iter().nth(idx).unwrap();
        assert_eq!((new.prefab, new.capacity), (to, cap));
        assert_eq!(items(&new), items(&c));
    }
}

#[test]
fn bad_upgrades_are_refused_and_file_is_untouched() {
    let Some(file) = before() else { return };
    let cat = catalog();
    let cs = chests(&file, &cat);
    let c = pick(&cs, BOX_24);
    let m = pick(&cs, MAGIC_24);
    let cases = [
        // не по цепочке: в деревянный, вниз, в себя
        vec![WorldEdit::Upgrade { chest: c.at, prefab: BOX_24, to: 1_302_084_846 }],
        vec![WorldEdit::Upgrade { chest: m.at, prefab: MAGIC_24, to: BOX_32 }],
        vec![WorldEdit::Upgrade { chest: c.at, prefab: BOX_24, to: BOX_24 }],
        // не тот вид сундука по адресу
        vec![WorldEdit::Upgrade { chest: m.at, prefab: BOX_24, to: BOX_32 }],
        // нет сундука
        vec![WorldEdit::Upgrade { chest: c.at + 1, prefab: BOX_24, to: BOX_32 }],
        // правка на месте вместе с улучшением
        vec![
            WorldEdit::Upgrade { chest: c.at, prefab: BOX_24, to: BOX_32 },
            WorldEdit::Count { chest: m.at, prefab: MAGIC_24, slot: 0, item: 1, count: 1 },
        ],
    ];
    for e in &cases {
        assert!(edit(&file, e, &cat).is_err(), "{e:?}");
    }
}

#[test]
fn all_box_chests_at_once() {
    // все Box 24 мира — в 32 одной записью: шаблон дописан один раз, содержимое всех на месте
    let Some(file) = before() else { return };
    let cat = catalog();
    let cs = chests(&file, &cat);
    let boxes: Vec<&Chest> = cs.iter().filter(|c| c.prefab == BOX_24).collect();
    assert!(boxes.len() >= 2);
    let edits: Vec<WorldEdit> = boxes.iter().map(|c| WorldEdit::Upgrade { chest: c.at, prefab: BOX_24, to: BOX_32 }).collect();
    let out = edit(&file, &edits, &cat).unwrap();
    other_blocks_same(&file, &out);
    assert_eq!(table(&entity_body(&out)).len(), table(&entity_body(&file)).len() + 1);
    let after = chests(&out, &cat);
    for (old, new) in cs.iter().zip(&after) {
        let want = if old.prefab == BOX_24 { (BOX_32, 32) } else { (old.prefab, old.capacity) };
        assert_eq!((new.prefab, new.capacity), want);
        assert_eq!(items(new), items(old));
    }
}
