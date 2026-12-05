//! Таблица максимумов стопок `<N>-stacks.json` из выгрузки (папка `ItemInfo/*.json`).

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

/// itemId.value → maxStackSize, только у предметов с максимумом больше 1.
pub fn collect(dump: &Path) -> Result<BTreeMap<u32, u32>, String> {
    let dir = dump.join("ItemInfo");
    let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    paths.sort();
    let mut out = BTreeMap::new();
    for p in paths {
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        add_item(&mut out, &v).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    if out.is_empty() {
        return Err(format!("в {} нет ни одного предмета со стопкой больше 1", dir.display()));
    }
    Ok(out)
}

/// То же по документам ItemInfo в памяти (JSON, как в выгрузке).
pub fn collect_docs<'a>(docs: impl IntoIterator<Item = &'a [u8]>) -> Result<BTreeMap<u32, u32>, String> {
    let mut out = BTreeMap::new();
    for d in docs {
        let v: Value = serde_json::from_slice(d).map_err(|e| format!("ItemInfo: {e}"))?;
        add_item(&mut out, &v)?;
    }
    if out.is_empty() {
        return Err("нет ни одного предмета со стопкой больше 1".into());
    }
    Ok(out)
}

fn add_item(out: &mut BTreeMap<u32, u32>, v: &Value) -> Result<(), String> {
    let id = v.pointer("/itemId/value").and_then(Value::as_u64).ok_or("нет itemId.value")?;
    let max = v.get("maxStackSize").and_then(Value::as_u64).ok_or("нет maxStackSize")?;
    if max > 1 {
        let id = u32::try_from(id).map_err(|_| "itemId не помещается в u32")?;
        let max = u32::try_from(max).map_err(|_| "maxStackSize не помещается в u32")?;
        if let Some(old) = out.insert(id, max) {
            if old != max {
                return Err(format!("предмет {id}: два разных максимума {old} и {max}"));
            }
        }
    }
    Ok(())
}

/// Текст файла: одна строка JSON без перевода строки в конце, ключи предметов по возрастанию.
pub fn to_json(build: u64, table: &BTreeMap<u32, u32>) -> String {
    let note = format!(
        "Максимум стопки по предметам (ItemInfo.maxStackSize > 1) из выгрузки сборки {build}; ключ — itemId.value (u32, как в ItemStack.id)."
    );
    let mut s = String::with_capacity(table.len() * 16 + 256);
    s.push_str("{\"_note\":");
    s.push_str(&serde_json::to_string(&note).expect("строка"));
    s.push_str(&format!(",\"build\":{build},\"maxStack\":{{"));
    for (i, (k, v)) in table.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!("\"{k}\":{v}"));
    }
    s.push_str("}}");
    s
}

/// Выгрузка → готовый текст `<build>-stacks.json`.
pub fn build_stacks(dump: &Path, build: u64) -> Result<String, String> {
    Ok(to_json(build, &collect(dump)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_only_stacks_over_one() {
        let mut t = BTreeMap::new();
        add_item(&mut t, &json!({"itemId": {"value": 20}, "maxStackSize": 50})).unwrap();
        add_item(&mut t, &json!({"itemId": {"value": 3}, "maxStackSize": 1})).unwrap();
        add_item(&mut t, &json!({"itemId": {"value": 100}, "maxStackSize": 5})).unwrap();
        assert_eq!(
            to_json(7, &t),
            "{\"_note\":\"Максимум стопки по предметам (ItemInfo.maxStackSize > 1) из выгрузки сборки 7; ключ — itemId.value (u32, как в ItemStack.id).\",\"build\":7,\"maxStack\":{\"20\":50,\"100\":5}}"
        );
    }

    #[test]
    fn conflicting_duplicates_are_error() {
        let mut t = BTreeMap::new();
        add_item(&mut t, &json!({"itemId": {"value": 20}, "maxStackSize": 50})).unwrap();
        assert!(add_item(&mut t, &json!({"itemId": {"value": 20}, "maxStackSize": 60})).is_err());
        assert!(add_item(&mut t, &json!({"maxStackSize": 60})).is_err());
    }

    fn check_build(build: u64) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let dump = root.join(format!("данные-игры/выгрузка-полная-build{build}"));
        assert!(dump.join("ItemInfo").is_dir(), "нет выгрузки {}", dump.display());
        let want = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../ens-live/profiles/{build}-stacks.json"))).unwrap();
        assert_eq!(build_stacks(&dump, build).unwrap().as_bytes(), &want[..], "{build}-stacks.json");
    }

    #[test]
    #[ignore = "нужна выгрузка данные-игры/выгрузка-полная-build27054636"]
    fn stacks_27054636_byte_for_byte() {
        check_build(27054636);
    }

    #[test]
    #[ignore = "нужна выгрузка данные-игры/выгрузка-полная-build26430625"]
    fn stacks_26430625_byte_for_byte() {
        check_build(26430625);
    }
}
