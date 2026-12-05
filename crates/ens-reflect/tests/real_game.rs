//! Тесты на настоящей игре и эталонах. Запуск: `cargo test -p ens-reflect -- --ignored`.
//! Пути: `ENS_GAME` (папка игры), `ENS_REFERENCE_DUMP` (эталонная выгрузка),
//! `ENS_REFLECTION_REFERENCE` (reflection_data.json). Файлы только читаются.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ens_kfc::Archive;
use ens_reflect::{
    compare_types, compare_values, load_registry, parse_json, to_json_string, ResourceParser, TypeRegistry,
};

fn game_dir() -> PathBuf {
    std::env::var_os("ENS_GAME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\Enshrouded"))
}

fn project_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn reference_dump() -> PathBuf {
    std::env::var_os("ENS_REFERENCE_DUMP")
        .map(PathBuf::from)
        .unwrap_or_else(|| project_root().join("данные-игры/выгрузка-полная-build27063612"))
}

fn reflection_reference() -> PathBuf {
    std::env::var_os("ENS_REFLECTION_REFERENCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| project_root().join("данные-игры/рефлексия-build27063612/reflection_data.json"))
}

fn registry() -> TypeRegistry {
    let exe = std::fs::read(game_dir().join("enshrouded.exe")).expect("enshrouded.exe");
    load_registry(&exe).expect("типы из exe")
}

#[test]
#[ignore]
fn real_game_12719_types_equal_reference() {
    let reg = registry();
    assert_eq!(reg.len(), 12_719);
    let text = std::fs::read(reflection_reference()).expect("reflection_data.json");
    let reference = parse_json(&text).expect("JSON эталона типов");
    let cmp = compare_types(&reg, &reference, 20).unwrap();
    assert!(cmp.is_equal(), "{:?} {:?}", cmp.mismatch_counts, cmp.mismatches);
    assert_eq!((cmp.matched, cmp.mine, cmp.reference), (12_719, 12_719, 12_719));
    // Числа из описания типов-в-exe.md.
    assert_eq!(cmp.compared["полей"], 39_526);
    assert_eq!(cmp.compared["значений перечислений"], 6_158);
    assert_eq!(cmp.compared["значений по умолчанию"], 1_455);
    assert_eq!(cmp.compared["атрибутов типов"] + cmp.compared["атрибутов полей"], 23_544);
}

#[test]
#[ignore]
fn real_game_registry_lookups() {
    let reg = registry();
    let id = reg.by_qualified_name("keen::ItemInfo").expect("keen::ItemInfo");
    let t = reg.get(id);
    assert_eq!((t.size, t.alignment, t.field_count), (2088, 8, 64));
    assert_eq!(t.qualified_hash, 0xB5CE_8765);
    assert_eq!(t.internal_hash, 0x1AD9_82C9);
    assert_eq!(reg.by_hash(0xB5CE_8765), Some(id));
    assert!(reg.by_short_name("ItemInfo").contains(&id));
    assert_eq!(t.default_value.as_ref().map(Vec::len), Some(0x828));
}

#[test]
#[ignore]
fn real_game_kfc_types_found() {
    let reg = registry();
    let a = Archive::open(&game_dir()).unwrap();
    let mut n = 0;
    for t in a.types() {
        let id = reg.by_hash(t.type_hash).unwrap_or_else(|| panic!("тип {:08x} не найден", t.type_hash));
        assert_eq!(reg.get(id).internal_hash, t.internal_hash, "{}", reg.get(id).qualified_name);
        n += 1;
    }
    assert_eq!(n, 146);
}

/// Один ресурс каждого из 146 типов (первый по смещению) равен эталону, покрытие полное.
#[test]
#[ignore]
fn real_game_one_resource_per_type_equals_reference() {
    let reg = registry();
    let a = Archive::open(&game_dir()).unwrap();
    let mut first: BTreeMap<u32, &ens_kfc::ResourceInfo> = BTreeMap::new();
    for r in a.resources_by_offset() {
        first.entry(r.key.type_hash).or_insert(r);
    }
    assert_eq!(first.len(), 146);
    let mut reader = a.reader();
    let mut parser = ResourceParser::new(&reg);
    for (hash, info) in &first {
        let blob = reader.read_resource_info(info).unwrap();
        let parsed = parser.parse(*hash, &blob).unwrap_or_else(|e| panic!("{}: {e}", info.key));
        assert!(parsed.coverage.is_complete(), "{}: {:?}", info.key, parsed.coverage);
        let qn = reg.get(parsed.root).qualified_name.clone();
        let doc = parsed.into_document(&reg, &info.key.guid.to_string(), info.key.part);
        let folder = qn.rsplit("::").next().unwrap();
        let path = reference_dump().join(folder).join(format!("{}.json", info.key));
        let reference = parse_json(&std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap();
        let cmp = compare_values(&doc, &reference, 5);
        assert!(cmp.is_equal(), "{qn} {}: {:?}", info.key, cmp.diffs);
        assert!(!cmp.key_order_differs, "{qn}: порядок ключей");
    }
}

/// Ресурс больше записанного в таблице размера (44 659 852 байта): разбор и печать равны эталону.
#[test]
#[ignore]
fn real_game_oversized_resource() {
    let reg = registry();
    let a = Archive::open(&game_dir()).unwrap();
    let key = "509feadb-4c60-425f-9c7c-deeefd9b6920_21b2a090_3".parse().unwrap();
    let info = *a.resource(&key).unwrap();
    assert_eq!(info.size, 44_659_852);
    let blob = a.reader().read_resource_info(&info).unwrap();
    let parsed = ResourceParser::new(&reg).parse(key.type_hash, &blob).unwrap();
    // Структура 44 байта + 44 659 808 байт массива; остальное — выравнивание, нули.
    assert_eq!(parsed.coverage.read, 44_659_852);
    assert!(parsed.coverage.is_complete());
    let doc = parsed.into_document(&reg, &key.guid.to_string(), key.part);
    let text = to_json_string(&doc).unwrap();
    let path = reference_dump().join("VoxelTemperatureResource").join(format!("{key}.json"));
    let reference = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.len(), reference.len());
    assert!(text == reference, "текст отличается от эталона");
}
