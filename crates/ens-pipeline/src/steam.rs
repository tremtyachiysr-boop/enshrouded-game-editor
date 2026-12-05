//! Сборка игры: buildid Steam из манифеста приложения и внутренняя версия из `.kfc`.
//! Файлы только читаются.

use std::path::{Path, PathBuf};

/// Номер приложения Enshrouded в Steam.
pub const APP_ID: u64 = 1203620;

/// Значение поля `"имя"  "значение"` манифеста `.acf` (формат VDF), первое найденное.
pub fn acf_field(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        // `\t"key"\t\t"value"` -> ["\t", key, "\t\t", value, ""]
        let parts: Vec<&str> = line.split('"').collect();
        if parts.len() >= 5 && parts[1] == key && parts[0].trim().is_empty() && parts[2].trim().is_empty() {
            return Some(parts[3].to_string());
        }
    }
    None
}

/// buildid из текста манифеста.
pub fn parse_buildid(manifest: &str) -> Result<u32, String> {
    let v = acf_field(manifest, "buildid").ok_or("в манифесте нет поля buildid")?;
    v.trim().parse::<u32>().map_err(|_| format!("buildid «{v}» не число"))
}

/// Папка `steamapps` для папки игры `steamapps/common/<игра>`.
pub fn steamapps_dir(game: &Path) -> Option<PathBuf> {
    let game = game.canonicalize().unwrap_or_else(|_| game.to_path_buf());
    let common = game.parent()?;
    if !common.file_name()?.to_string_lossy().eq_ignore_ascii_case("common") {
        return None;
    }
    common.parent().map(Path::to_path_buf)
}

/// buildid Steam по папке игры: `<steamapps>/appmanifest_1203620.acf`; если такого файла нет,
/// ищется манифест, у которого `installdir` равен имени папки игры.
pub fn steam_build(game: &Path) -> Result<u32, String> {
    let apps = steamapps_dir(game).ok_or_else(|| format!("{}: папка игры не лежит в steamapps/common", game.display()))?;
    let direct = apps.join(format!("appmanifest_{APP_ID}.acf"));
    if let Ok(text) = std::fs::read_to_string(&direct) {
        return parse_buildid(&text);
    }
    let canon = game.canonicalize().unwrap_or_else(|_| game.to_path_buf());
    let dir_name = canon.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let entries = std::fs::read_dir(&apps).map_err(|e| format!("{}: {e}", apps.display()))?;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(e.path()) {
            if acf_field(&text, "installdir").is_some_and(|d| d.eq_ignore_ascii_case(&dir_name)) {
                return parse_buildid(&text);
            }
        }
    }
    Err(format!("манифест игры не найден в {}", apps.display()))
}

/// Внутренняя версия игры из индекса `.kfc` (первое поле строки версии).
pub fn internal_build(game: &Path) -> Result<u64, String> {
    let a = ens_kfc::Archive::open(game).map_err(|e| e.to_string())?;
    match a.build().game_build {
        0 => Err(format!("строка версии «{}» не разобралась", a.build().raw)),
        n => Ok(n),
    }
}

/// Строка версии из `.kfc` как есть.
pub fn version_string(game: &Path) -> Result<String, String> {
    let a = ens_kfc::Archive::open(game).map_err(|e| e.to_string())?;
    Ok(a.build().raw.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACF: &str = "\"AppState\"\n{\n\t\"appid\"\t\t\"1203620\"\n\t\"name\"\t\t\"Enshrouded\"\n\t\"installdir\"\t\t\"Enshrouded\"\n\t\"buildid\"\t\t\"27063612\"\n\t\"TargetBuildID\"\t\t\"27063612\"\n\t\"InstalledDepots\"\n\t{\n\t\t\"1203621\"\n\t\t{\n\t\t\t\"manifest\"\t\t\"123\"\n\t\t}\n\t}\n}\n";

    #[test]
    fn reads_buildid_not_target() {
        assert_eq!(parse_buildid(ACF), Ok(27063612));
        assert_eq!(acf_field(ACF, "installdir").as_deref(), Some("Enshrouded"));
        assert_eq!(acf_field(ACF, "nothing"), None);
        let other = ACF.replace("\"buildid\"\t\t\"27063612\"", "\"buildid\"\t\t\"5\"");
        assert_eq!(parse_buildid(&other), Ok(5));
    }

    #[test]
    fn bad_manifest_is_error() {
        assert!(parse_buildid("\"AppState\"\n{\n}\n").is_err());
        assert!(parse_buildid("\t\"buildid\"\t\t\"abc\"\n").is_err());
    }

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ens-pipeline-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn steam_build_from_game_dir() {
        let t = temp_dir("steam");
        let game = t.join("steamapps").join("common").join("Enshrouded");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(t.join("steamapps").join("appmanifest_999.acf"), ACF).unwrap();
        // нет appmanifest_1203620.acf: ищем по installdir
        assert_eq!(steam_build(&game), Ok(27063612));
        std::fs::write(t.join("steamapps").join("appmanifest_1203620.acf"), ACF.replace("\"buildid\"\t\t\"27063612\"", "\"buildid\"\t\t\"27000000\"")).unwrap();
        assert_eq!(steam_build(&game), Ok(27000000));
        assert!(steam_build(&t).is_err());
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    #[ignore = "нужна установленная игра"]
    fn installed_game_build() {
        let g = Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\Enshrouded");
        let s = steam_build(g).unwrap();
        let i = internal_build(g).unwrap();
        eprintln!("steam {s}, internal {i}, {}", version_string(g).unwrap());
        assert!(s > 27000000 && i > 1000000);
    }
}
