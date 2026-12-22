//! Мир после патча игры 27063612: `world_metadata` версии 3 и `entity_chunk00` версии 24.
//! Образцы — копия папки сейвов сборки 27063612 (`сейвы-копии/песочница/патч-27063612-1202-1637`,
//! только чтение; запись — во временную папку). Нет папки — тесты пропускаются с сообщением.
#![cfg(feature = "native-zstd")]

use ens_save::world::{apply_edits, world_view, Catalog, Chest, ChestItem, WorldEdit};
use ens_save::{parse, payload, DefaultCodec, KnownItem};
use std::fs;
use std::path::PathBuf;

/// Мир сборки 27063612: текущий файл и бэкапы 0..5 (GUID 24978783…, имя «SR»).
const FRESH: &str = "world0.ksd";
/// Сундуки / записи предметов по файлам (посчитано по байтам отдельным скриптом).
const COUNTS: [(&str, usize, usize); 7] = [
    ("world0.ksd", 36, 185),
    ("backup/world0.ksd.backup-0", 36, 185),
    ("backup/world0.ksd.backup-1", 36, 183),
    ("backup/world0.ksd.backup-2", 36, 185),
    ("backup/world0.ksd.backup-3", 36, 169),
    ("backup/world0.ksd.backup-4", 36, 178),
    ("backup/world0.ksd.backup-5", 36, 133),
];

fn catalog() -> Catalog {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src/data/items.json");
    Catalog::from_items_json(&fs::read_to_string(path).unwrap()).unwrap()
}

fn sample(rel: &str) -> Option<Vec<u8>> {
    let dir = match std::env::var_os("ENS_SAVE_PATCH_SAMPLES") {
        Some(v) => PathBuf::from(v),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../сейвы-копии/песочница/патч-27063612-1202-1637"),
    };
    let p = dir.join(rel);
    if p.is_file() {
        Some(fs::read(p).unwrap())
    } else {
        eprintln!("пропуск: нет {}", p.display());
        None
    }
}

fn version(file: &[u8], block: &str) -> u32 {
    let m = parse(file).unwrap();
    let raw = &m.blocks.iter().find(|b| b.name == block).unwrap().raw;
    u32::from_le_bytes(raw.0[10..14].try_into().unwrap())
}

fn chests(file: &[u8], cat: &Catalog) -> Vec<Chest> {
    world_view(file, cat, &DefaultCodec::default()).unwrap().chests
}

fn edit(file: &[u8], edits: &[WorldEdit], cat: &Catalog) -> Result<Vec<u8>, String> {
    apply_edits(file, edits, cat, &DefaultCodec::default()).map_err(|e| e.to_string())
}

fn find(cs: &[Chest], f: impl Fn(&ChestItem) -> bool) -> (Chest, ChestItem) {
    cs.iter()
        .find_map(|c| c.items.iter().find(|i| f(i)).map(|i| (c.clone(), i.clone())))
        .expect("нет подходящей записи")
}

/// Копия образца во временной папке: правим только её.
fn temp_copy(bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("world0.ksd");
    fs::write(&path, bytes).unwrap();
    (dir, path)
}

#[test]
fn fresh_world_versions_name_and_chests() {
    let Some(w) = sample(FRESH) else { return };
    assert_eq!(version(&w, "world_metadata"), 3);
    assert_eq!(version(&w, "entity_chunk00"), 24);
    let cat = catalog();
    let v = world_view(&w, &cat, &DefaultCodec::default()).unwrap();
    assert_eq!(v.problem, None);
    assert_eq!(v.name.as_deref(), Some("SR"));
    let items: usize = v.chests.iter().map(|c| c.items.len()).sum();
    assert_eq!((v.chests.len(), items), (36, 185), "сундуки / записи предметов");
    assert!(v.chests.iter().all(|c| c.read_only.is_none()), "в образце нет неоднозначных сундуков");
    assert!(v.chests.iter().all(|c| c.capacity == 72 && c.prefab == 0x01D6_411A));
    for c in &v.chests {
        assert!(c.items.windows(2).all(|p| p[0].slot < p[1].slot));
        assert!(c.items.iter().all(|i| u16::from(i.slot) < c.capacity && cat.knows(i.id)));
    }
    // записи с уровнем и с улучшениями читаются (флаги 0x01 и 0x11)
    let flags: Vec<u8> = v.chests.iter().flat_map(|c| &c.items).map(|i| i.flags).filter(|&f| f != 0).collect();
    assert_eq!(flags.iter().filter(|&&f| f == 0x01).count(), 1);
    assert_eq!(flags.iter().filter(|&&f| f == 0x11).count(), 2);
    assert_eq!(flags.len(), 3);
}

#[test]
fn every_new_build_file_reads() {
    let cat = catalog();
    for (rel, n_chests, n_items) in COUNTS {
        let Some(w) = sample(rel) else { continue };
        assert_eq!((version(&w, "world_metadata"), version(&w, "entity_chunk00")), (3, 24), "{rel}");
        let v = world_view(&w, &cat, &DefaultCodec::default()).unwrap();
        assert_eq!(v.problem, None, "{rel}");
        assert_eq!(v.name.as_deref(), Some("SR"), "{rel}");
        let items: usize = v.chests.iter().map(|c| c.items.len()).sum();
        assert_eq!((v.chests.len(), items), (n_chests, n_items), "{rel}");
        assert!(v.chests.iter().all(|c| c.read_only.is_none()), "{rel}");
        // без правок файл возвращается байт в байт
        assert_eq!(edit(&w, &[], &cat).unwrap(), w, "{rel}");
    }
}

/// Файлы той же папки, записанные прежней сборкой, читаются как раньше.
#[test]
fn old_build_files_still_read() {
    let cat = catalog();
    let Some(w) = sample("backup/world1.ksd.backup-0") else { return };
    assert_eq!((version(&w, "world_metadata"), version(&w, "entity_chunk00")), (2, 21));
    let v = world_view(&w, &cat, &DefaultCodec::default()).unwrap();
    assert_eq!(v.problem, None);
    assert_eq!(v.name.as_deref(), Some("Мой мир 2"));
    let out = edit(&w, &[WorldEdit::Rename { name: "Старый".into() }], &cat).unwrap();
    assert_eq!(world_view(&out, &cat, &DefaultCodec::default()).unwrap().name.as_deref(), Some("Старый"));
    // только метаданные, без блока сущностей: имя есть, сундуков нет, и это не ошибка (Н2)
    let Some(w) = sample("backup/world0.ksd.backup-6") else { return };
    let v = world_view(&w, &cat, &DefaultCodec::default()).unwrap();
    assert_eq!(v.name.as_deref(), Some("SR4 Word"));
    assert!(v.chests.is_empty() && v.problem.is_none() && v.unread == 0);
}

#[test]
fn count_edit_on_temp_copy_touches_two_bytes() {
    let Some(w) = sample(FRESH) else { return };
    let cat = catalog();
    let (_dir, path) = temp_copy(&w);
    let file = fs::read(&path).unwrap();
    let cs = chests(&file, &cat);
    let (c, it) = find(&cs, |i| i.count > 1 && cat.max_stack(i.id).is_some_and(|m| m > 1 && u32::from(i.count) <= m));
    let new_count = it.count - 1;
    let edits = [WorldEdit::Count { chest: c.at, prefab: c.prefab, slot: it.slot, item: it.id, count: new_count }];
    let out = edit(&file, &edits, &cat).unwrap();
    fs::write(&path, &out).unwrap();
    let out = fs::read(&path).unwrap();

    // повторный разбор: то же самое, кроме одного количества
    let after = chests(&out, &cat);
    assert_eq!(after.len(), cs.len());
    let mut changed = 0;
    for (x, y) in cs.iter().zip(&after) {
        assert_eq!((x.at, x.prefab, x.capacity, &x.read_only, x.items.len()), (y.at, y.prefab, y.capacity, &y.read_only, y.items.len()));
        for (i, j) in x.items.iter().zip(&y.items) {
            if i != j {
                changed += 1;
                assert_eq!((x.at, i.slot, i.id, i.flags, i.level, j.count), (c.at, it.slot, it.id, it.flags, it.level, new_count));
            }
        }
    }
    assert_eq!(changed, 1);

    // тело блока: отличаются только два байта количества (запись: слот, id, затем u16 количество)
    let (a, b) = (payload(&file, "entity_chunk00").unwrap().unwrap(), payload(&out, "entity_chunk00").unwrap().unwrap());
    assert_eq!(a.len(), b.len());
    let diff: Vec<usize> = (0..a.len()).filter(|&k| a[k] != b[k]).collect();
    assert!(!diff.is_empty() && diff.iter().all(|&k| k >= c.at && k < c.at + 6 + 72 * 20), "{diff:?}");
    let at = diff[0] - usize::from(a[diff[0]..diff[0] + 2] != it.count.to_le_bytes());
    assert_eq!(a[at..at + 2], it.count.to_le_bytes());
    assert_eq!(b[at..at + 2], new_count.to_le_bytes());
    assert_eq!(a[at - 5], it.slot);
    assert_eq!(a[at - 4..at], it.id.to_le_bytes());
    assert!(diff.iter().all(|&k| k == at || k == at + 1), "{diff:?}");

    // заголовки блоков и все остальные блоки — как были
    let (m0, m1) = (parse(&file).unwrap(), parse(&out).unwrap());
    assert_eq!(m0.blocks.len(), m1.blocks.len());
    for (x, y) in m0.blocks.iter().zip(&m1.blocks) {
        assert_eq!(x.name, y.name);
        if x.name == "entity_chunk00" {
            assert_eq!(x.raw.0[..14], y.raw.0[..14]);
        } else {
            assert_eq!(x.raw, y.raw, "блок {} не должен меняться", x.name);
        }
    }

    // правка обратно возвращает исходный файл байт в байт
    let back = [WorldEdit::Count { chest: c.at, prefab: c.prefab, slot: it.slot, item: it.id, count: it.count }];
    assert_eq!(edit(&out, &back, &cat).unwrap(), file);
}

#[test]
fn level_edit_reparses() {
    let Some(w) = sample(FRESH) else { return };
    let cat = catalog();
    let cs = chests(&w, &cat);
    let (c, it) = find(&cs, |i| i.level.is_some() && cat.level_range(i.id).is_some());
    let (lo, hi) = cat.level_range(it.id).unwrap();
    let old = it.level.unwrap();
    let new_level = if old > lo { old - 1 } else { hi };
    assert_ne!(new_level, old);
    let out = edit(&w, &[WorldEdit::Level { chest: c.at, prefab: c.prefab, slot: it.slot, item: it.id, level: new_level }], &cat).unwrap();
    let after = chests(&out, &cat);
    let got = after.iter().find(|x| x.at == c.at).unwrap().items.iter().find(|i| i.slot == it.slot).unwrap();
    assert_eq!(got.level, Some(new_level));
    let (a, b) = (payload(&w, "entity_chunk00").unwrap().unwrap(), payload(&out, "entity_chunk00").unwrap().unwrap());
    assert_eq!(a.len(), b.len());
    assert_eq!((0..a.len()).filter(|&k| a[k] != b[k]).count(), 1);
}

#[test]
fn rename_on_temp_copy_reparses() {
    let Some(w) = sample(FRESH) else { return };
    let cat = catalog();
    let (_dir, path) = temp_copy(&w);
    let file = fs::read(&path).unwrap();
    let before = chests(&file, &cat);
    for name in ["Мир после патча", "X", "SR 2"] {
        let out = edit(&file, &[WorldEdit::Rename { name: name.into() }], &cat).unwrap();
        fs::write(&path, &out).unwrap();
        let out = fs::read(&path).unwrap();
        let v = world_view(&out, &cat, &DefaultCodec::default()).unwrap();
        assert_eq!(v.name.as_deref(), Some(name));
        assert_eq!(v.chests, before, "сундуки не меняются");

        // тело метаданных: до имени и после имени — те же байты; длина сдвинулась на разницу имён
        let (a, b) = (payload(&file, "world_metadata").unwrap().unwrap(), payload(&out, "world_metadata").unwrap().unwrap());
        assert_eq!(a.len(), 114);
        assert_eq!(b.len(), 114 - 2 + name.len());
        assert_eq!(a[..57], b[..57]);
        assert_eq!(b[57..61], (name.len() as u32).to_le_bytes());
        assert_eq!(&b[61..61 + name.len()], name.as_bytes());
        assert_eq!(a[63..], b[61 + name.len()..]);

        let (m0, m1) = (parse(&file).unwrap(), parse(&out).unwrap());
        for (x, y) in m0.blocks.iter().zip(&m1.blocks) {
            assert_eq!(x.name, y.name);
            if x.name == "world_metadata" {
                assert_eq!(x.raw.0[..14], y.raw.0[..14]);
            } else {
                assert_eq!(x.raw, y.raw, "блок {} не должен меняться", x.name);
            }
        }
        // обратно — исходный файл байт в байт
        assert_eq!(edit(&out, &[WorldEdit::Rename { name: "SR".into() }], &cat).unwrap(), file);
    }
}

#[test]
fn bad_edits_are_refused_on_new_versions() {
    let Some(w) = sample(FRESH) else { return };
    let cat = catalog();
    let cs = chests(&w, &cat);
    let (c, it) = find(&cs, |i| i.count > 1 && cat.max_stack(i.id).is_some_and(|m| m > 1));
    let count = |chest: usize, prefab: u32, slot: u8, item: u32, count: u16| WorldEdit::Count { chest, prefab, slot, item, count };
    let refused = |e: WorldEdit| assert!(edit(&w, &[e.clone()], &cat).is_err(), "должно быть отказано: {e:?}");
    refused(count(c.at, c.prefab, it.slot, it.id, 0));
    refused(count(c.at, c.prefab, it.slot, it.id ^ 1, 2));
    refused(count(c.at, c.prefab ^ 1, it.slot, it.id, 2));
    refused(count(c.at + 1, c.prefab, it.slot, it.id, 2));
    refused(count(c.at, c.prefab, 200, it.id, 2));
    refused(WorldEdit::Rename { name: String::new() });
    refused(WorldEdit::Rename { name: " SR".into() });
    refused(WorldEdit::Rename { name: "x".repeat(ens_save::world::NAME_MAX_BYTES + 1) });
    // с отказом в одной правке не применяется ни одна
    let mixed = [WorldEdit::Rename { name: "OK".into() }, count(c.at, c.prefab, it.slot, it.id, 0)];
    assert!(edit(&w, &mixed, &cat).is_err());
}

// ---------------------------------------------------------------- содержимое сундука целиком (сдвиг)

fn contents(c: &Chest) -> Vec<KnownItem> {
    c.items.iter().map(|i| i.item.clone()).collect()
}

fn set_chest(c: &Chest, after: Vec<KnownItem>) -> WorldEdit {
    WorldEdit::Chest { chest: c.at, prefab: c.prefab, before: contents(c), after }
}

fn plain(slot: u8, id: u32, count: u16) -> KnownItem {
    KnownItem { slot, id, count, level: None, durability: None, pair: None, color: None, upgrades: None, gem: None, rest: Default::default() }
}

/// Складываемый предмет из справочника (тот, что уже лежит в сундуках мира).
fn stackable(cs: &[Chest], cat: &Catalog) -> (u32, u16) {
    let (_, it) = find(cs, |i| i.flags == 0 && cat.max_stack(i.id).is_some_and(|m| m >= 10));
    (it.id, cat.max_stack(it.id).unwrap() as u16)
}

#[test]
fn add_to_empty_chest_in_the_middle_shifts_and_reverts() {
    let Some(w) = sample(FRESH) else { return };
    let cat = catalog();
    let (_dir, path) = temp_copy(&w);
    let file = fs::read(&path).unwrap();
    let cs = chests(&file, &cat);
    // пустой сундук не первый и не последний: за ним есть другие сундуки со сдвигом
    let k = (1..cs.len() - 1).find(|&k| cs[k].items.is_empty()).expect("пустой сундук в середине");
    let c = cs[k].clone();
    let (id, max) = stackable(&cs, &cat);
    let after = vec![plain(0, id, max), plain(40, id, 1), plain(71, id, 7)];
    let out = edit(&file, &[set_chest(&c, after.clone())], &cat).unwrap();
    fs::write(&path, &out).unwrap();
    let out = fs::read(&path).unwrap();

    let again = chests(&out, &cat);
    assert_eq!(again.len(), cs.len());
    for (j, (x, y)) in cs.iter().zip(&again).enumerate() {
        assert!(y.read_only.is_none());
        if j == k {
            assert_eq!(contents(y), after);
            assert_eq!(y.at, x.at);
        } else {
            assert_eq!(contents(y), contents(x));
            assert_eq!(y.at, if j > k { x.at + 24 } else { x.at }, "сдвиг на 3 записи по 8 байт");
        }
    }
    // тело: исходное с одной вставкой (n 0 -> 3 и 24 байта записей)
    let (a, b) = (payload(&file, "entity_chunk00").unwrap().unwrap(), payload(&out, "entity_chunk00").unwrap().unwrap());
    assert_eq!(b.len(), a.len() + 24);
    let n_at = c.at + 5;
    assert_eq!(a[..n_at], b[..n_at]);
    assert_eq!((a[n_at], b[n_at]), (0, 3));
    assert_eq!(a[n_at + 1..], b[n_at + 25..]);
    // остальные блоки байт в байт
    let (m0, m1) = (parse(&file).unwrap(), parse(&out).unwrap());
    for (x, y) in m0.blocks.iter().zip(&m1.blocks) {
        assert_eq!(x.name, y.name);
        if x.name == "entity_chunk00" {
            assert_eq!(x.raw.0[..14], y.raw.0[..14]);
        } else {
            assert_eq!(x.raw, y.raw, "блок {} не должен меняться", x.name);
        }
    }
    // обратно — исходный файл
    let back = set_chest(&again[k], vec![]);
    assert_eq!(edit(&out, &[back], &cat).unwrap(), file);
}

#[test]
fn remove_move_and_change_records_revert() {
    let Some(w) = sample(FRESH) else { return };
    let cat = catalog();
    let cs = chests(&w, &cat);
    let k = cs.iter().position(|c| c.items.len() >= 3).unwrap();
    let c = cs[k].clone();
    let mut after = contents(&c);
    after.remove(0); // убрать первую
    let last = after.pop().unwrap();
    let free = (0..72u8).rev().find(|s| !after.iter().any(|i| i.slot == *s) && *s != last.slot).unwrap();
    after.push(KnownItem { slot: free, ..last }); // переложить последнюю в свободную ячейку
    after.sort_by_key(|i| i.slot);
    let out = edit(&w, &[set_chest(&c, after.clone())], &cat).unwrap();
    let again = chests(&out, &cat);
    assert_eq!(contents(&again[k]), after);
    for (j, (x, y)) in cs.iter().zip(&again).enumerate() {
        if j != k {
            assert_eq!(contents(x), contents(y));
        }
    }
    assert_eq!(edit(&out, &[set_chest(&again[k], contents(&c))], &cat).unwrap(), w);

    // запись с уровнем: уровень в пределах справочника
    let (lc, lit) = find(&cs, |i| i.level.is_some() && cat.level_range(i.id).is_some());
    let (lo, _) = cat.level_range(lit.id).unwrap();
    let after: Vec<KnownItem> =
        contents(&lc).into_iter().map(|i| if i.slot == lit.slot { KnownItem { level: Some(lo), ..i } } else { i }).collect();
    let out = edit(&w, &[set_chest(&lc, after.clone())], &cat).unwrap();
    assert_eq!(contents(chests(&out, &cat).iter().find(|x| x.at == lc.at).unwrap()), after);
}

#[test]
fn empty_and_refill_every_chest_in_every_file() {
    let cat = catalog();
    for (rel, _, _) in COUNTS {
        let Some(w) = sample(rel) else { continue };
        let cs = chests(&w, &cat);
        let empty: Vec<WorldEdit> = cs.iter().map(|c| set_chest(c, vec![])).collect();
        let out = edit(&w, &empty, &cat).unwrap();
        let again = chests(&out, &cat);
        assert_eq!(again.len(), cs.len(), "{rel}");
        assert!(again.iter().all(|c| c.items.is_empty() && c.read_only.is_none()), "{rel}");
        // обратно — как новые записи; запись складываемого с количеством 0 новой быть не может
        let odd = |c: &Chest| c.items.iter().any(|i| i.count == 0 && cat.max_stack(i.id).is_some_and(|m| m > 1));
        let refill: Vec<WorldEdit> = again.iter().zip(&cs).map(|(n, o)| set_chest(n, if odd(o) { vec![] } else { contents(o) })).collect();
        let back = edit(&out, &refill, &cat).unwrap();
        if !cs.iter().any(odd) {
            assert_eq!(back, w, "{rel}: обратно байт в байт");
        }
        let fixed: Vec<Vec<KnownItem>> = chests(&back, &cat).iter().map(contents).collect();
        let want: Vec<Vec<KnownItem>> = cs.iter().map(|c| if odd(c) { vec![] } else { contents(c) }).collect();
        assert_eq!(fixed, want, "{rel}");
    }
}

#[test]
fn bad_contents_are_refused() {
    let Some(w) = sample(FRESH) else { return };
    let cat = catalog();
    let cs = chests(&w, &cat);
    let c = cs.iter().find(|c| c.items.len() >= 2).unwrap().clone();
    let (id, max) = stackable(&cs, &cat);
    let refused = |e: Vec<WorldEdit>, why: &str| assert!(edit(&w, &e, &cat).is_err(), "должно быть отказано: {why}");
    let with = |extra: KnownItem| {
        let mut a: Vec<KnownItem> = contents(&c).into_iter().filter(|i| i.slot != extra.slot).collect();
        a.push(extra);
        a.sort_by_key(|i| i.slot);
        a
    };
    let free = (0..72u8).find(|s| !c.items.iter().any(|i| i.slot == *s)).unwrap();
    // годное — проходит
    assert!(edit(&w, &[set_chest(&c, with(plain(free, id, max)))], &cat).is_ok());
    refused(vec![set_chest(&c, with(plain(72, id, 1)))], "ячейка за пределами");
    refused(vec![set_chest(&c, with(plain(free, 4242, 1)))], "неизвестный предмет");
    refused(vec![set_chest(&c, with(plain(free, id, max + 1)))], "больше стопки");
    refused(vec![set_chest(&c, with(plain(free, id, 0)))], "количество 0");
    let mut unsorted = contents(&c);
    unsorted.reverse();
    refused(vec![set_chest(&c, unsorted)], "не по возрастанию");
    let mut dup = contents(&c);
    dup[1].slot = dup[0].slot;
    refused(vec![set_chest(&c, dup)], "повтор ячейки");
    refused(vec![WorldEdit::Chest { chest: c.at, prefab: c.prefab, before: vec![], after: vec![] }], "before не совпадает");
    refused(vec![WorldEdit::Chest { chest: c.at + 1, prefab: c.prefab, before: contents(&c), after: vec![] }], "не сундук");
    refused(vec![WorldEdit::Chest { chest: c.at, prefab: c.prefab ^ 1, before: contents(&c), after: vec![] }], "другой вид");
    refused(vec![set_chest(&c, vec![]), set_chest(&c, vec![])], "сундук дважды");
    let (cc, it) = find(&cs, |i| i.count > 1 && cat.max_stack(i.id).is_some_and(|m| m > 1));
    let count = WorldEdit::Count { chest: cc.at, prefab: cc.prefab, slot: it.slot, item: it.id, count: 1 };
    refused(vec![set_chest(&c, vec![]), count], "смешение с правкой на месте");
    // прежнюю запись нельзя размножить в обход проверок: копия записи с количеством 0 — отказ
    let (zc, zit) = find(&cs, |i| i.count == 0);
    let zfree = (0..72u8).rev().find(|s| !zc.items.iter().any(|i| i.slot == *s)).unwrap();
    let mut twice = contents(&zc);
    twice.push(KnownItem { slot: zfree, ..zit.item.clone() });
    twice.sort_by_key(|i| i.slot);
    refused(vec![set_chest(&zc, twice)], "копия записи с количеством 0");
    // прежняя версия блока — только правка на месте
    for rel in ["backup/world1.ksd.backup-0", "backup/world1.ksd.backup-1"] {
        let Some(old) = sample(rel) else { continue };
        if let Some(c0) = chests(&old, &cat).first() {
            assert!(edit(&old, &[set_chest(c0, vec![])], &cat).is_err(), "версия 21");
        }
    }
    // уровень вне пределов у новой записи (0 — ниже наименьшего, 101 — выше предела записи)
    let (_, lit) = find(&cs, |i| i.level.is_some() && cat.level_range(i.id).is_some());
    for level in [0, 101] {
        refused(vec![set_chest(&c, with(KnownItem { slot: free, level: Some(level), ..lit.item.clone() }))], "уровень вне пределов");
    }
}

/// Второй мир сборки 27063612 (мир «442», созданный после патча): сдвиг на нём тоже обратим.
#[test]
fn second_new_world_add_remove_reverts() {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../сейвы-копии/песочница/локальные-27063612-1202-1720/world0.ksd");
    let Ok(w) = fs::read(&p) else {
        eprintln!("пропуск: нет {}", p.display());
        return;
    };
    let cat = catalog();
    assert_eq!(version(&w, "entity_chunk00"), 24);
    let cs = chests(&w, &cat);
    assert!(!cs.is_empty() && cs.iter().all(|c| c.read_only.is_none()));
    let empty: Vec<WorldEdit> = cs.iter().map(|c| set_chest(c, vec![])).collect();
    let out = edit(&w, &empty, &cat).unwrap();
    let again = chests(&out, &cat);
    assert_eq!(again.len(), cs.len());
    let refill: Vec<WorldEdit> = again.iter().zip(&cs).map(|(n, o)| set_chest(n, contents(o))).collect();
    assert_eq!(edit(&out, &refill, &cat).unwrap(), w, "обратно байт в байт");
    // в первый сундук — новый предмет в последнюю свободную ячейку
    let c = &cs[0];
    let (id, _) = stackable(&cs, &cat);
    let free = (0..c.capacity as u8).rev().find(|s| !c.items.iter().any(|i| i.slot == *s)).unwrap();
    let mut after = contents(c);
    after.push(plain(free, id, 3));
    let out = edit(&w, &[set_chest(c, after.clone())], &cat).unwrap();
    assert_eq!(contents(&chests(&out, &cat)[0]), after);
}
