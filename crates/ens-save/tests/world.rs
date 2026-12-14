//! Сундуки и имя мира на копиях настоящих сохранений (песочница, только чтение; запись — во
//! временную папку). Нет папки — тесты пропускаются с сообщением.

use ens_save::world::{apply_edits, world_view, Catalog, Chest, WorldEdit, NAME_MAX_BYTES};
use ens_save::{io, parse, DefaultCodec};
use std::fs;
use std::path::PathBuf;

fn catalog() -> Catalog {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src/data/items.json");
    Catalog::from_items_json(&fs::read_to_string(path).unwrap()).unwrap()
}

fn sandbox() -> Option<PathBuf> {
    let dir = match std::env::var_os("ENS_SAVE_SANDBOX") {
        Some(v) => PathBuf::from(v),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../сейвы-копии/песочница"),
    };
    if dir.join("world0.ksd").is_file() {
        Some(dir)
    } else {
        eprintln!("пропуск: нет копий сохранений в {}", dir.display());
        None
    }
}

fn world(rel: &str) -> Option<Vec<u8>> {
    let p = sandbox()?.join(rel);
    if p.is_file() {
        Some(fs::read(p).unwrap())
    } else {
        eprintln!("пропуск: нет {rel}");
        None
    }
}

fn chests(file: &[u8], cat: &Catalog) -> Vec<Chest> {
    world_view(file, cat, &DefaultCodec::default()).unwrap().chests
}

fn edit(file: &[u8], edits: &[WorldEdit], cat: &Catalog) -> Result<Vec<u8>, String> {
    apply_edits(file, edits, cat, &DefaultCodec::default()).map_err(|e| e.to_string())
}

/// Первая запись, подходящая под условие: сундук и предмет.
fn find(cs: &[Chest], f: impl Fn(&ens_save::world::ChestItem) -> bool) -> (Chest, ens_save::world::ChestItem) {
    cs.iter()
        .find_map(|c| c.items.iter().find(|i| f(i)).map(|i| (c.clone(), i.clone())))
        .expect("нет подходящей записи")
}

#[test]
fn world0_chests_and_name() {
    let Some(w) = world("world0.ksd") else { return };
    let cat = catalog();
    let v = world_view(&w, &cat, &DefaultCodec::default()).unwrap();
    assert_eq!(v.name.as_deref(), Some("SR"));
    assert!(v.problem.is_none());
    let items: usize = v.chests.iter().map(|c| c.items.len()).sum();
    assert_eq!((v.chests.len(), items), (38, 293), "сундуки / записи предметов");
    assert!(v.chests.iter().all(|c| c.read_only.is_none()), "в образце нет неоднозначных сундуков");
    assert!(v.chests.iter().all(|c| matches!(c.capacity, 24 | 32)));
    for c in &v.chests {
        assert!(c.items.windows(2).all(|p| p[0].slot < p[1].slot));
        assert!(c.items.iter().all(|i| u16::from(i.slot) < c.capacity));
    }
}

#[test]
fn reset_world_has_72_slot_chests() {
    let Some(w) = world("сброс-рецептов/world0.ksd") else { return };
    let cs = chests(&w, &catalog());
    assert_eq!(cs.len(), 36);
    assert!(cs.iter().all(|c| c.capacity == 72 && c.prefab == 0x01D6_411A));
    let mut sizes: Vec<usize> = cs.iter().map(|c| c.items.len()).filter(|&n| n > 0).collect();
    sizes.sort_unstable();
    assert_eq!(sizes.len(), 11, "непустых сундуков");
    assert!(cs.iter().all(|c| c.read_only.is_none()));
}

#[test]
fn no_edits_keep_file_byte_for_byte() {
    let Some(w) = world("world0.ksd") else { return };
    let cat = catalog();
    assert_eq!(edit(&w, &[], &cat).unwrap(), w);
    // те же значения и то же имя — тоже без изменений
    let cs = chests(&w, &cat);
    let (c, it) = find(&cs, |i| i.level.is_some());
    let same = [
        WorldEdit::Count { chest: c.at, prefab: c.prefab, slot: it.slot, item: it.id, count: it.count },
        WorldEdit::Level { chest: c.at, prefab: c.prefab, slot: it.slot, item: it.id, level: it.level.unwrap() },
        WorldEdit::Rename { name: "SR".into() },
    ];
    assert_eq!(edit(&w, &same, &cat).unwrap(), w);
}

#[test]
fn count_level_and_name_edits_reparse() {
    let Some(w) = world("world0.ksd") else { return };
    let cat = catalog();
    let cs = chests(&w, &cat);
    let (c1, stack) = find(&cs, |i| i.count > 1 && cat.max_stack(i.id).is_some_and(|m| m > 1 && u32::from(i.count) <= m));
    let new_count = if stack.count > 1 { stack.count - 1 } else { 2 };
    let (c2, lv) = find(&cs, |i| i.level.is_some() && cat.level_range(i.id).is_some());
    let (lo, hi) = cat.level_range(lv.id).unwrap();
    let new_level = if lv.level.unwrap() < hi { lv.level.unwrap() + 1 } else { lo };
    let edits = [
        WorldEdit::Count { chest: c1.at, prefab: c1.prefab, slot: stack.slot, item: stack.id, count: new_count },
        WorldEdit::Level { chest: c2.at, prefab: c2.prefab, slot: lv.slot, item: lv.id, level: new_level },
        WorldEdit::Rename { name: "Мир-тест".into() },
    ];
    let out = edit(&w, &edits, &cat).unwrap();
    assert_ne!(out, w);
    // файл разбирается целиком, блоки те же
    let (a, b) = (parse(&w).unwrap(), parse(&out).unwrap());
    assert_eq!(a.blocks.len(), b.blocks.len());
    for (x, y) in a.blocks.iter().zip(&b.blocks) {
        assert_eq!(x.name, y.name);
        if x.name != "entity_chunk00" && x.name != "world_metadata" {
            assert_eq!(x.raw, y.raw, "блок {} не должен меняться", x.name);
        }
    }
    let v = world_view(&out, &cat, &DefaultCodec::default()).unwrap();
    assert_eq!(v.name.as_deref(), Some("Мир-тест"));
    let after = v.chests;
    assert_eq!(after.len(), cs.len());
    let got = |c: &Chest, slot: u8| after.iter().find(|x| x.at == c.at).unwrap().items.iter().find(|i| i.slot == slot).unwrap().clone();
    assert_eq!(got(&c1, stack.slot).count, new_count);
    assert_eq!(got(&c2, lv.slot).level, Some(new_level));
    // всё остальное в сундуках — как было
    let changed: usize = cs
        .iter()
        .zip(&after)
        .flat_map(|(x, y)| x.items.iter().zip(&y.items))
        .filter(|(i, j)| i != j)
        .count();
    assert_eq!(changed, 2);
    // правка обратно возвращает исходные байты блоков
    let back = [
        WorldEdit::Count { chest: c1.at, prefab: c1.prefab, slot: stack.slot, item: stack.id, count: stack.count },
        WorldEdit::Level { chest: c2.at, prefab: c2.prefab, slot: lv.slot, item: lv.id, level: lv.level.unwrap() },
        WorldEdit::Rename { name: "SR".into() },
    ];
    let restored = edit(&out, &back, &cat).unwrap();
    let r = parse(&restored).unwrap();
    for (x, y) in a.blocks.iter().zip(&r.blocks) {
        assert_eq!(x.raw, y.raw, "блок {} после возврата", x.name);
    }
}

#[test]
fn bad_edits_are_refused() {
    let Some(w) = world("world0.ksd") else { return };
    let cat = catalog();
    let cs = chests(&w, &cat);
    let (c, stack) = find(&cs, |i| i.count > 1 && cat.max_stack(i.id).is_some_and(|m| m > 1));
    let max = cat.max_stack(stack.id).unwrap();
    let count = |chest: usize, prefab: u32, slot: u8, item: u32, count: u16| WorldEdit::Count { chest, prefab, slot, item, count };
    let refused = |e: WorldEdit| assert!(edit(&w, &[e.clone()], &cat).is_err(), "должно быть отказано: {e:?}");
    if max < u32::from(u16::MAX) {
        refused(count(c.at, c.prefab, stack.slot, stack.id, (max + 1) as u16));
    }
    refused(count(c.at, c.prefab, stack.slot, stack.id, 0));
    refused(count(c.at, c.prefab, stack.slot, stack.id ^ 1, 2));
    refused(count(c.at, c.prefab ^ 1, stack.slot, stack.id, 2));
    refused(count(c.at + 1, c.prefab, stack.slot, stack.id, 2));
    refused(count(c.at, c.prefab, 200, stack.id, 2));
    let (c2, plain) = find(&cs, |i| i.level.is_none());
    refused(WorldEdit::Level { chest: c2.at, prefab: c2.prefab, slot: plain.slot, item: plain.id, level: 5 });
    let (c3, lv) = find(&cs, |i| i.level.is_some() && cat.level_range(i.id).is_some());
    let hi = cat.level_range(lv.id).unwrap().1.max(lv.level.unwrap());
    if hi < u8::MAX {
        refused(WorldEdit::Level { chest: c3.at, prefab: c3.prefab, slot: lv.slot, item: lv.id, level: hi + 1 });
    }
    refused(WorldEdit::Level { chest: c3.at, prefab: c3.prefab, slot: lv.slot, item: lv.id, level: 0 });
    refused(WorldEdit::Rename { name: "x".repeat(NAME_MAX_BYTES + 1) });
    refused(WorldEdit::Rename { name: String::new() });
    refused(WorldEdit::Rename { name: " SR".into() });
    refused(WorldEdit::Rename { name: "a\nb".into() });
    // одно поле дважды
    let twice = [count(c.at, c.prefab, stack.slot, stack.id, 2), count(c.at, c.prefab, stack.slot, stack.id, 3)];
    assert!(edit(&w, &twice, &cat).is_err());
    // с отказом в одной правке не применяется ни одна
    let mixed = [WorldEdit::Rename { name: "OK".into() }, count(c.at, c.prefab, stack.slot, stack.id, 0)];
    assert!(edit(&w, &mixed, &cat).is_err());
}

#[test]
fn write_bytes_through_io() {
    let Some(w) = world("world0.ksd") else { return };
    let cat = catalog();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("world0.ksd");
    let root = dir.path().join("backups");
    fs::write(&path, &w).unwrap();
    let sha = io::sha256_hex(&w);

    // без правок: файл не тронут, бэкапа нет
    let codec = DefaultCodec::default();
    let done = io::write_bytes(&path, &sha, |b| apply_edits(b, &[], &cat, &codec).map_err(|e| e.to_string()), &root, "2026-12-02_10-00-00").unwrap();
    assert!(done.backup.is_empty());
    assert_eq!(fs::read(&path).unwrap(), w);

    // правка: бэкап равен исходнику, на диске — новый файл, отпечаток и модель от записанного
    let rename = [WorldEdit::Rename { name: "Песочница".into() }];
    let done = io::write_bytes(&path, &sha, |b| apply_edits(b, &rename, &cat, &codec).map_err(|e| e.to_string()), &root, "2026-12-02_10-00-01").unwrap();
    assert!(!done.backup.is_empty());
    assert_eq!(fs::read(&done.backup).unwrap(), w);
    let now = fs::read(&path).unwrap();
    assert_eq!(done.sha256, io::sha256_hex(&now));
    assert_eq!(done.model, parse(&now).unwrap());
    assert_eq!(world_view(&now, &cat, &codec).unwrap().name.as_deref(), Some("Песочница"));

    // старый отпечаток — отказ, файл не меняется
    let err = io::write_bytes(&path, &sha, |b| apply_edits(b, &[WorldEdit::Rename { name: "X".into() }], &cat, &codec).map_err(|e| e.to_string()), &root, "2026-12-02_10-00-02");
    assert!(err.is_err());
    assert_eq!(fs::read(&path).unwrap(), now);
}

/// Мир «442» после улучшения двух сундуков в игре (сборка 27063612, 02.12): улучшение меняет префаб
/// на месте (24 -> 32 -> 40 ячеек), игра увеличивает счётчик изменений перед записью — все 9 сундуков
/// по-прежнему доступны для правки.
#[test]
fn upgraded_chests_442_are_editable() {
    let Some(w) = world("сундуки-улучшения-1202-1821/world0.ksd") else { return };
    let cs = chests(&w, &catalog());
    assert_eq!(cs.len(), 9);
    assert!(cs.iter().all(|c| c.read_only.is_none()), "{:?}", cs.iter().map(|c| &c.read_only).collect::<Vec<_>>());
    let caps: Vec<u16> = cs.iter().map(|c| c.capacity).collect();
    assert_eq!(&caps[..2], &[32, 40]);
}

/// Мир из отчёта об ошибке: сундуки читаются, покрашенные вещи в них — обычные записи.
#[test]
fn issue_world_chests_with_paint() {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../сейвы-копии/чужие/issue1-Proxy1Nick/files/remote/world0.ksd");
    if !p.is_file() {
        eprintln!("пропуск: нет {}", p.display());
        return;
    }
    let w = fs::read(p).unwrap();
    let cat = catalog();
    let v = world_view(&w, &cat, &DefaultCodec::default()).unwrap();
    assert!(v.problem.is_none());
    let items: usize = v.chests.iter().map(|c| c.items.len()).sum();
    let painted = v.chests.iter().flat_map(|c| &c.items).filter(|i| i.item.color.is_some()).count();
    let read_only = v.chests.iter().filter(|c| c.read_only.is_some()).count();
    eprintln!("сундуков {}, записей {items}, покрашенных {painted}, только чтение {read_only}", v.chests.len());
    assert!(v.chests.len() > 0);
    assert_eq!(edit(&w, &[], &cat).unwrap(), w);
}
#[test]
fn flame_level_edit_changes_only_metadata() {
    use ens_save::world::read_flame;
    let Some(w) = world("world0.ksd") else { return };
    let cat = catalog();
    let meta_of = |f: &[u8]| {
        let p = parse(f).unwrap();
        let b = p
            .blocks
            .iter()
            .find(|b| b.name == "world_metadata")
            .unwrap()
            .raw
            .clone();
        b
    };
    let flame_of = |f: &[u8]| {
        let layout = parse(f).unwrap();
        let _ = layout;
        let body = ens_save::world::metadata_body(f, &DefaultCodec::default()).unwrap();
        read_flame(&body).unwrap()
    };
    let old = flame_of(&w);
    let new = if old < 11 { old + 1 } else { 1 };
    let out = edit(&w, &[WorldEdit::FlameLevel { level: new }], &cat).unwrap();
    assert_eq!(flame_of(&out), new);
    assert_ne!(meta_of(&out), meta_of(&w));
    let (a, b) = (parse(&w).unwrap(), parse(&out).unwrap());
    for (x, y) in a.blocks.iter().zip(&b.blocks) {
        if x.name != "world_metadata" && x.name != "miscellaneous" {
            assert_eq!(x.raw, y.raw, "блок {} не должен меняться", x.name);
        }
    }
    let v = world_view(&out, &cat, &DefaultCodec::default()).unwrap();
    assert_eq!(
        v.name,
        world_view(&w, &cat, &DefaultCodec::default()).unwrap().name
    );
    // тот же уровень — файл без изменений; обратно — исходные байты
    assert_eq!(
        edit(&w, &[WorldEdit::FlameLevel { level: old }], &cat).unwrap(),
        w
    );
    assert_eq!(
        meta_of(&edit(&out, &[WorldEdit::FlameLevel { level: old }], &cat).unwrap()),
        meta_of(&w)
    );
    // вместе с новым именем
    let both = edit(
        &w,
        &[
            WorldEdit::FlameLevel { level: new },
            WorldEdit::Rename {
                name: "Мир-тест".into(),
            },
        ],
        &cat,
    )
    .unwrap();
    assert_eq!(flame_of(&both), new);
    assert_eq!(
        world_view(&both, &cat, &DefaultCodec::default())
            .unwrap()
            .name
            .as_deref(),
        Some("Мир-тест")
    );
    // вне 1..=11 и дважды — отказ
    assert!(edit(&w, &[WorldEdit::FlameLevel { level: 0 }], &cat).is_err());
    assert!(edit(&w, &[WorldEdit::FlameLevel { level: 12 }], &cat).is_err());
    assert!(edit(
        &w,
        &[
            WorldEdit::FlameLevel { level: 2 },
            WorldEdit::FlameLevel { level: 3 }
        ],
        &cat
    )
    .is_err());
}
