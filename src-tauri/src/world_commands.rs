// Команды Tauri для сейва мира: сундуки (просмотр, правка на месте и содержимое целиком) и имя мира.
// Разбор и проверки — в `ens_save::world`; запись правок — общая «Сохранить» (`saves::save_write_slot`);
// здесь — справочник предметов и чтение сундуков.
use ens_save::world::{self, Catalog, WorldView};
use ens_save::{io, DefaultCodec};
use serde::Serialize;
use std::path::Path;
use std::sync::OnceLock;


const NOT_WORLD_MSG: &str = "not-world";

/// Справочник предметов для сундуков — из кэша первого запуска: пока он не выбран
/// или не читается, справочник не запоминается (следующий вызов попробует снова), а команда получает ошибку —
/// с пустым справочником правки мира не применяются.
pub(crate) fn catalog() -> Result<&'static Catalog, String> {
    static CAT: OnceLock<Catalog> = OnceLock::new();
    {
        if let Some(c) = CAT.get() {
            return Ok(c);
        }
        let text = crate::game_data::active_data("items.json").ok_or("no-catalog|данные предметов не загружены")?;
        let cat = Catalog::from_items_json(&text).map_err(|e| format!("no-catalog|{e}"))?;
        Ok(CAT.get_or_init(|| cat))
    }
}

/// Файл мира: `world<цифры>.ksd` (бэкапы вида `world0-1.ksd` не подходят).
pub(crate) fn is_world_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_ascii_lowercase)
        .and_then(|n| n.strip_prefix("world")?.strip_suffix(".ksd").map(str::to_string))
        .is_some_and(|d| d.chars().all(|c| c.is_ascii_digit()))
}


#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldOpened {
    /// SHA-256 файла при чтении: с ним идёт запись.
    sha256: String,
    #[serde(flatten)]
    view: WorldView,
}

fn view_of(bytes: &[u8]) -> Result<WorldView, String> {
    world::world_view(bytes, catalog()?, &DefaultCodec::default()).map_err(|e| format!("unreadable|{e}"))
}

/// Ошибка правки мира для интерфейса: код отказа проверки (`chest-changed`, `name-too-long`…) как есть,
/// прочее — `edit-failed` с подробностями для отладки.
/// В подробностях — блок мира, в котором не сошлось (`код|блок entity_chunk00: …`); какой это файл,
/// дописывает запись (`io::about_file`).
pub(crate) fn edit_err(e: ens_save::SaveError) -> String {
    match &e {
        ens_save::SaveError::Block { block, reason } if world::is_code(reason) => match reason.split_once('|') {
            Some((code, rest)) => format!("{code}|блок {block}: {rest}"),
            None => reason.clone(),
        },
        // проверка собранного файла (`world::verify_patched`) — свой код
        ens_save::SaveError::Model(m) if m.starts_with("verify-failed|") => m.clone(),
        _ => format!("edit-failed|{e}"),
    }
}

/// Сундуки и имя мира (только чтение).
#[tauri::command(async)]
pub fn world_chests(path: String) -> Result<WorldOpened, String> {
    let path = Path::new(&path);
    if !is_world_file(path) {
        return Err(NOT_WORLD_MSG.into());
    }
    let bytes = std::fs::read(path).map_err(|e| io::os_err("read-failed", &path.display().to_string(), &e))?;
    Ok(WorldOpened { sha256: io::sha256_hex(&bytes), view: view_of(&bytes)? })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ens_save::world::WorldEdit;

    #[test]
    fn catalog_knows_chests() {
        // В программе справочник — из кэша первого запуска; здесь — из эталона src/data.
        let cat = Catalog::from_items_json(include_str!("../../src/data/items.json")).unwrap();
        assert_eq!(cat.capacity(0x01D6_411A), Some(72), "Prop_Storage_72_T6_Magic");
        assert_eq!(cat.capacity(0x92D9_2D5F), Some(32), "Prop_Storage_32_T2_Box_Magic");
    }

    #[test]
    fn edit_errors_name_the_block() {
        let e = ens_save::SaveError::Block { block: "entity_chunk00".into(), reason: "edit-invalid|сундук @5: ячейка 3: за пределами сундука".into() };
        assert_eq!(edit_err(e), "edit-invalid|блок entity_chunk00: сундук @5: ячейка 3: за пределами сундука");
        let e = ens_save::SaveError::Block { block: "entity_chunk00".into(), reason: "chest-changed".into() };
        assert_eq!(edit_err(e), "chest-changed");
        let e = ens_save::SaveError::Model("verify-failed|блок «world_metadata» читается иначе, чем задано".into());
        assert_eq!(edit_err(e), "verify-failed|блок «world_metadata» читается иначе, чем задано");
        let e = ens_save::SaveError::Block { block: "world_metadata".into(), reason: "имя мира не читается".into() };
        assert_eq!(edit_err(e), "edit-failed|блок world_metadata: имя мира не читается");
    }

    #[test]
    fn only_world_files() {
        assert!(is_world_file(Path::new(r"C:\x\world0.ksd")));
        assert!(is_world_file(Path::new("World12.KSD")));
        assert!(!is_world_file(Path::new("character0.ksd")));
        assert!(!is_world_file(Path::new("world0.ksd.backup-1")));
        assert!(!is_world_file(Path::new("world0-1.ksd")));
        assert!(is_world_file(Path::new("world.ksd")));
    }

    #[test]
    fn edits_follow_the_contract() {
        let e: Vec<WorldEdit> = serde_json::from_str(
            r#"[{"kind":"count","chest":10,"prefab":1,"slot":2,"item":3,"count":4},
                {"kind":"level","chest":10,"prefab":1,"slot":2,"item":3,"level":5},
                {"kind":"chest","chest":10,"prefab":1,"before":[],"after":[{"slot":0,"id":3,"count":1,"level":null,
                  "durability":null,"pair":null,"color":null,"upgrades":null,"gem":null,"rest":""}]},
                {"kind":"rename","name":"SR"}]"#,
        )
        .unwrap();
        assert_eq!(e.len(), 4);
        assert!(serde_json::from_str::<Vec<WorldEdit>>(r#"[{"kind":"count","chest":1}]"#).is_err());
    }
}
