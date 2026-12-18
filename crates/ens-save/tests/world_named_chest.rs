//! Сундук, которому игрок дал название в игре (сборка 27410447): байт признаков `09`
//! вместо `01`, за префабом — 8 байт ключа строки в `custom_strings`. Образцы —
//! `сейвы-копии/песочница/сундуки-с-названием-2026-12-18` (только чтение; запись — во временную папку).
//! Нет папки — тесты пропускаются с сообщением.
#![cfg(feature = "native-zstd")]

use ens_save::world::{apply_edits, world_view, Catalog, Chest, WorldEdit};
use ens_save::{parse, payload, DefaultCodec, KnownItem};
use std::fs;
use std::path::PathBuf;

const NAMED: &str = "world0.ksd";
const BACKUP: &str = "world0.ksd.backup-1";
const BEFORE: &str = "world0-до-названия.ksd";

fn catalog() -> Catalog {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src/data/items.json");
    Catalog::from_items_json(&fs::read_to_string(path).unwrap()).unwrap()
}

fn sample(rel: &str) -> Option<Vec<u8>> {
    let dir = match std::env::var_os("ENS_SAVE_NAMED_SAMPLES") {
        Some(v) => PathBuf::from(v),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../сейвы-копии/песочница/сундуки-с-названием-2026-12-18"),
    };
    let p = dir.join(rel);
    if p.is_file() {
        Some(fs::read(p).unwrap())
    } else {
        eprintln!("пропуск: нет {}", p.display());
        None
    }
}

fn chests(file: &[u8], cat: &Catalog) -> Vec<Chest> {
    let v = world_view(file, cat, &DefaultCodec::default()).unwrap();
    assert!(v.problem.is_none());
    v.chests
}

fn edit(file: &[u8], edits: &[WorldEdit], cat: &Catalog) -> Result<Vec<u8>, String> {
    apply_edits(file, edits, cat, &DefaultCodec::default()).map_err(|e| e.to_string())
}

fn contents(c: &Chest) -> Vec<KnownItem> {
    c.items.iter().map(|i| i.item.clone()).collect()
}

fn set_chest(c: &Chest, after: Vec<KnownItem>) -> WorldEdit {
    WorldEdit::Chest { chest: c.at, prefab: c.prefab, before: contents(c), after }
}

fn items(c: &Chest) -> Vec<(u8, u32, u16)> {
    c.items.iter().map(|i| (i.slot, i.id, i.count)).collect()
}

fn named(cs: &[Chest], name: &str) -> (usize, Chest) {
    let k = cs.iter().position(|c| c.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("нет сундука «{name}»"));
    (k, cs[k].clone())
}

#[test]
fn named_chests_show_their_items_and_names() {
    let cat = catalog();
    for rel in [NAMED, BACKUP] {
        let Some(w) = sample(rel) else { return };
        let cs = chests(&w, &cat);
        assert_eq!(cs.len(), 51, "{rel}");
        assert_eq!(cs.iter().map(|c| c.items.len()).sum::<usize>(), 314, "{rel}");
        assert!(cs.iter().all(|c| c.read_only.is_none()), "{rel}");
        assert_eq!(cs.iter().filter(|c| c.name.is_some()).count(), 2, "{rel}");
        let (_, food) = named(&cs, "Еда");
        assert_eq!(items(&food), [(8, 209_497_692, 9), (51, 2_074_901_818, 11), (65, 2_635_793_540, 9)]);
        let (_, chest) = named(&cs, "chest");
        assert_eq!(items(&chest), [(8, 232_113_931, 9), (9, 677_177_092, 10)]);
    }
    // тот же мир до названий: те же 51 сундук, названий нет
    let Some(b) = sample(BEFORE) else { return };
    let cs = chests(&b, &cat);
    assert_eq!(cs.len(), 51);
    assert!(cs.iter().all(|c| c.name.is_none() && c.read_only.is_none()));
}

#[test]
fn named_chest_edit_keeps_name_and_reverts() {
    let Some(w) = sample(NAMED) else { return };
    let cat = catalog();
    let cs = chests(&w, &cat);
    for name in ["Еда", "chest"] {
        let (k, c) = named(&cs, name);
        // добавить запись (копия первой в свободную ячейку) и убрать первую
        let first = c.items[0].item.clone();
        let mut after = contents(&c);
        after.remove(0);
        let free = (0..72u8).rev().find(|s| !after.iter().any(|i| i.slot == *s)).unwrap();
        after.push(KnownItem { slot: free, ..first.clone() });
        after.push(KnownItem { slot: free - 1, count: 1, ..first });
        after.sort_by_key(|i| i.slot);
        let out = edit(&w, &[set_chest(&c, after.clone())], &cat).unwrap();
        let again = chests(&out, &cat);
        assert_eq!(again.len(), cs.len());
        assert_eq!(again[k].name.as_deref(), Some(name));
        assert_eq!(again[k].at, c.at);
        assert_eq!(contents(&again[k]), after);
        for (j, (x, y)) in cs.iter().zip(&again).enumerate() {
            if j != k {
                assert_eq!((contents(x), &x.name), (contents(y), &y.name));
            }
        }
        // тело: до байта n (с ключом названия) — те же байты
        let (a, b) = (payload(&w, "entity_chunk00").unwrap().unwrap(), payload(&out, "entity_chunk00").unwrap().unwrap());
        assert_eq!(b.len(), a.len() + 8);
        let n_at = c.at + 4 + 8 + 1;
        assert_eq!(a[..n_at], b[..n_at]);
        // остальные блоки, и custom_strings тоже, — байт в байт
        let (m0, m1) = (parse(&w).unwrap(), parse(&out).unwrap());
        for (x, y) in m0.blocks.iter().zip(&m1.blocks) {
            if x.name != "entity_chunk00" {
                assert_eq!(x.raw, y.raw, "блок {} не должен меняться", x.name);
            }
        }
        // обратно — исходный файл
        assert_eq!(edit(&out, &[set_chest(&again[k], contents(&c))], &cat).unwrap(), w, "«{name}» обратно байт в байт");
    }
}

#[test]
fn count_edit_in_named_chest() {
    let Some(w) = sample(NAMED) else { return };
    let cat = catalog();
    let cs = chests(&w, &cat);
    let (k, c) = named(&cs, "Еда");
    let it = &c.items[0];
    let e = WorldEdit::Count { chest: c.at, prefab: c.prefab, slot: it.slot, item: it.id, count: it.count + 1 };
    let out = edit(&w, &[e], &cat).unwrap();
    let again = chests(&out, &cat);
    assert_eq!(again[k].items[0].count, it.count + 1);
    assert_eq!(again[k].name.as_deref(), Some("Еда"));
    let back = WorldEdit::Count { chest: c.at, prefab: c.prefab, slot: it.slot, item: it.id, count: it.count };
    assert_eq!(edit(&out, &[back], &cat).unwrap(), w);
}

#[test]
fn empty_and_refill_every_chest_with_names() {
    let Some(w) = sample(NAMED) else { return };
    let cat = catalog();
    let cs = chests(&w, &cat);
    let out = edit(&w, &cs.iter().map(|c| set_chest(c, vec![])).collect::<Vec<_>>(), &cat).unwrap();
    let again = chests(&out, &cat);
    assert_eq!(again.len(), cs.len());
    assert!(again.iter().all(|c| c.items.is_empty() && c.read_only.is_none()));
    assert_eq!(again.iter().map(|c| c.name.clone()).collect::<Vec<_>>(), cs.iter().map(|c| c.name.clone()).collect::<Vec<_>>());
    let back = edit(&out, &again.iter().zip(&cs).map(|(n, o)| set_chest(n, contents(o))).collect::<Vec<_>>(), &cat).unwrap();
    assert_eq!(back, w, "обратно байт в байт");
}
