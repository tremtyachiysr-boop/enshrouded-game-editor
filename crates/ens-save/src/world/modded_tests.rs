//! Сундук, увеличенный модом: размер берётся из самой записи (байт рядов), а не из таблицы.
//! Подделка — на копии мира текущей сборки из песочницы (`patch27410447-2026-12-15/world0.ksd`,
//! только чтение); нет файла — тест пропускается.

use super::*;
use crate::DefaultCodec;
use std::path::PathBuf;

fn catalog() -> Catalog {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src/data/items.json");
    Catalog::from_items_json(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn sample() -> Option<Vec<u8>> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../сейвы-копии/песочница/patch27410447-2026-12-15/world0.ksd");
    match std::fs::read(&p) {
        Ok(b) => Some(b),
        Err(_) => {
            eprintln!("пропуск: нет {}", p.display());
            None
        }
    }
}

/// Файл, в котором тело `entity_chunk00` изменено функцией `f`.
fn with_body(file: &[u8], f: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let codec = DefaultCodec::default();
    let layout = container::read(file).unwrap();
    let (i, raw, _) = find_block(&layout, ENTITY_BLOCK, ENTITY_KIND).unwrap();
    let mut body = unpack(raw, &codec).unwrap();
    f(&mut body);
    let new = repack(raw, &body, &codec, ENTITY_BLOCK).unwrap();
    let blocks: Vec<(&str, &[u8])> = layout.blocks.iter().enumerate().map(|(k, (n, r))| (n.as_str(), if k == i { new.as_slice() } else { *r })).collect();
    container::write(layout.header, &blocks, None).unwrap()
}

fn view(file: &[u8], cat: &Catalog) -> WorldView {
    world_view(file, cat, &DefaultCodec::default()).unwrap()
}

/// Сундук из таблицы, у которого есть предметы и нет названия; его байт рядов в теле.
fn pick(v: &WorldView) -> (Chest, usize) {
    let c = v.chests.iter().find(|c| c.read_only.is_none() && !c.items.is_empty() && c.name_key.is_none() && usual_size(c)).expect("есть обычный сундук").clone();
    let rows = c.at + 4;
    (c, rows)
}

#[test]
fn chest_enlarged_by_a_mod_is_read_shown_and_written() {
    let Some(file) = sample() else { return };
    let cat = catalog();
    let before = view(&file, &cat);
    let (c, rows) = pick(&before);
    let big = c.capacity + 24; // не размер из таблицы
    let modded = with_body(&file, |b| {
        assert_eq!(u16::from(b[rows]) * 8, c.capacity);
        b[rows] = u8::try_from(big / 8).unwrap();
    });
    let after = view(&modded, &cat);
    // тот же набор сундуков: ни один не пропал, лишних не появилось, неразобранных не прибавилось
    assert_eq!(after.chests.len(), before.chests.len());
    assert_eq!(after.unread, before.unread);
    let m = after.chests.iter().find(|x| x.at == c.at).unwrap();
    assert_eq!((m.prefab, m.capacity, m.items.len(), m.read_only.as_deref()), (c.prefab, big, c.items.len(), None));
    // таблица о таком размере не знает: «увеличить» и «зачаровать» не предлагаются
    assert!(m.upgrades.is_empty() && m.enchant.is_none());

    // новая вещь в ячейке, которой у обычного сундука нет
    let before_items: Vec<KnownItem> = m.items.iter().map(|i| i.item.clone()).collect();
    let mut after_items = before_items.clone();
    let mut extra = before_items[0].clone();
    extra.slot = u8::try_from(big - 1).unwrap();
    after_items.push(extra);
    let edit = WorldEdit::Chest { chest: m.at, prefab: m.prefab, before: before_items.clone(), after: after_items.clone() };
    let out = apply_edits(&modded, &[edit], &cat, &DefaultCodec::default()).unwrap();
    let again = view(&out, &cat);
    let n = again.chests.iter().find(|x| x.at == c.at).unwrap();
    assert_eq!(n.capacity, big);
    assert_eq!(n.items.iter().map(|i| i.item.clone()).collect::<Vec<_>>(), after_items);
    assert_eq!(again.chests.len(), before.chests.len());

    // ячейка за пределами записанного размера — отказ
    let mut too_far = before_items.clone();
    let mut x = before_items[0].clone();
    x.slot = u8::try_from(big).unwrap();
    too_far.push(x);
    let e = apply_edits(&modded, &[WorldEdit::Chest { chest: m.at, prefab: m.prefab, before: before_items, after: too_far }], &cat, &DefaultCodec::default()).unwrap_err().to_string();
    assert!(e.contains("edit-invalid|") && e.contains("за пределами сундука"), "{e}");

    // улучшение такого сундука — отказ с причиной, файл не меняется
    let to = upgrade_targets(c.prefab).first().map(|k| k.item);
    if let Some(to) = to {
        let e = apply_edits(&modded, &[WorldEdit::Upgrade { chest: m.at, prefab: m.prefab, to }], &cat, &DefaultCodec::default()).unwrap_err().to_string();
        assert!(e.contains("изменён модом"), "{e}");
    }
}

#[test]
fn other_size_without_chest_anchor_is_not_a_chest() {
    let Some(file) = sample() else { return };
    let cat = catalog();
    let before = view(&file, &cat);
    let (c, rows) = pick(&before);
    // размер не из таблицы и байты перед записью не как у сундуков — такое место сундуком не считается
    let odd = with_body(&file, |b| {
        b[rows] = u8::try_from((c.capacity + 24) / 8).unwrap();
        b[c.at - 6] = 0x11;
    });
    let after = view(&odd, &cat);
    assert!(after.chests.iter().all(|x| x.at != c.at));
    // а того же размера, что в таблице, — по-прежнему сундук (только для чтения, как было)
    let plain = with_body(&file, |b| b[c.at - 6] = 0x11);
    let v = view(&plain, &cat);
    let x = v.chests.iter().find(|x| x.at == c.at).unwrap();
    assert_eq!(x.read_only.as_deref(), Some("chest-odd"));
}

#[test]
fn zero_rows_is_not_a_chest() {
    let Some(file) = sample() else { return };
    let cat = catalog();
    let before = view(&file, &cat);
    let (c, rows) = before.chests.iter().find(|c| c.items.is_empty() && c.name_key.is_none()).map(|c| (c.clone(), c.at + 4)).unwrap_or_else(|| pick(&before));
    let zero = with_body(&file, |b| {
        b[rows] = 0;
        b[rows + 1] = 0;
    });
    assert!(view(&zero, &cat).chests.iter().all(|x| x.at != c.at));
}
