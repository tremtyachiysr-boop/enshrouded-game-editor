//! Ресурсы из игры (выпуск «1.0»): данные редактора не вшиты в exe —
//! при первом запуске программа считает их из установленной игры (только чтение файлов игры) и хранит
//! в кэше `%LOCALAPPDATA%\local.enshrouded.editor\game-assets\<версия игры>\`.
//!
//! Здесь — то, что не зависит от Tauri: проверка папки игры, манифест кэша, запись кэша без поломки
//! (сначала `tmp-<версия>`, потом переименование), настройки (папка игры, выбранная вручную).
//! Команды и протокол `gamedata` — в `app.rs`.

mod app;
pub use app::*;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Версия нашего извлечения: меняется вместе с логикой сборщиков или составом кэша → кэш пересобирается.
pub const EXTRACTOR: u32 = 6; // 2: + картинки интерфейса, иконки, шрифт Harmonique; 3: + карта, высоты и стопки трейнера; 4: + признак краски брони (paint); 5: + на карте места легендарных и эпических предметов, боссы; 6: + названия на всех 15 языках игры (loca.<код>.json)

/// Самая старая версия извлечения, чей кэш годится как запасной и как источник готовых картинок (`reuse`):
/// у 3 и 4 тот же состав файлов; у 3 нет признака краски (краска просто не предлагается), у 3 и 4 нет новых слоёв карты
/// (в фильтрах карты их просто нет).
pub const EXTRACTOR_COMPATIBLE: u32 = 3;

fn compatible(m: &Manifest) -> bool {
    (EXTRACTOR_COMPATIBLE..=EXTRACTOR).contains(&m.extractor)
}

/// Файлы данных, которые программа считает из игры (имена в `data/`). Остальные данные пока вшиты.
pub const DATA_FILES: &[&str] = &[
    "game-version.json",
    "items.json",
    "item-rules.json",
    "skilltree.json",
    "knowledge.json",
    "skilltree-ui.json",
    "item-skill-bonus.json",
    "stats.json",
    "stats-ui.json",
    "item-info.json",
    "item-families.json",
    "recipes.json",
    "loca.ru.json",
    "loca.en.json",
    "loca.de.json",
    "loca.es.json",
    "loca.fr.json",
    "loca.it.json",
    "loca.pl.json",
    "loca.pt.json",
    "loca.tr.json",
    "loca.uk.json",
    "loca.th.json",
    "loca.ja.json",
    "loca.zh-cn.json",
    "loca.zh-tw.json",
    "loca.ko.json",
    "assets.json",
    "map.json",
    "fast-travel.json",
];

/// Файлы трейнера в кэше: высоты земли (u16 little-endian 1280×1280) и таблица стопок.
pub const TRAINER_GROUND: &str = "trainer/ground.u16";
pub const TRAINER_STACKS: &str = "trainer/stacks.json";

/// Что не так с папкой игры (коды для окна программы, текст — в переводах интерфейса).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Problem {
    /// Нет `enshrouded.exe`.
    NoExe,
    /// Нет `enshrouded.kfc`.
    NoKfc,
    /// В заголовке `.kfc` нет номера версии — устройство файлов другое.
    NoVersion,
}

/// Установленная игра: папка, версия и отпечаток архива (по нему видно, что игра обновилась).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInfo {
    pub dir: String,
    /// «Версия сборки» из заголовка `enshrouded.kfc` (как в главном меню игры).
    pub build: u64,
    /// Номер сборки Steam (`buildid`), 0 — игра не из библиотеки Steam.
    pub steam_build: u64,
    pub kfc_size: u64,
    pub kfc_modified: u64,
}

/// Проверка папки игры: есть `enshrouded.exe` и `enshrouded.kfc`, версия читается из заголовка.
pub fn probe_game(dir: &Path) -> Result<GameInfo, Problem> {
    if !dir.join("enshrouded.exe").is_file() {
        return Err(Problem::NoExe);
    }
    let kfc = dir.join("enshrouded.kfc");
    let meta = std::fs::metadata(&kfc).ok().filter(|m| m.is_file()).ok_or(Problem::NoKfc)?;
    let mut head = vec![0u8; 4096];
    let n = std::fs::File::open(&kfc).and_then(|mut f| std::io::Read::read(&mut f, &mut head)).map_err(|_| Problem::NoKfc)?;
    let build = crate::game::kfc_version(&head[..n]).ok_or(Problem::NoVersion)?;
    let kfc_modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Ok(GameInfo {
        dir: dir.to_string_lossy().into_owned(),
        build,
        steam_build: steam_build_of(dir).unwrap_or(0),
        kfc_size: meta.len(),
        kfc_modified,
    })
}

/// `buildid` из `appmanifest_1203620.acf` библиотеки Steam, в которой лежит папка игры (`steamapps/common/<игра>`).
fn steam_build_of(dir: &Path) -> Option<u64> {
    let steamapps = dir.parent()?.parent()?;
    let text = std::fs::read_to_string(steamapps.join("appmanifest_1203620.acf")).ok()?;
    crate::game::vdf_value(&text, "buildid")?.parse().ok()
}

/// Манифест кэша одной версии игры: пишется последним — его наличие значит «кэш готов».
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub extractor: u32,
    pub game: GameInfo,
    /// Готовые части кэша: `data`, `images`.
    pub stages: BTreeMap<String, bool>,
    /// Картинки и шрифты: путь в кэше → ключ источника (совпал при следующем извлечении — файл копируется).
    #[serde(default)]
    pub images: BTreeMap<String, String>,
    /// Картинки, которые не получились (предметы без иконки — буква-заглушка).
    #[serde(default)]
    pub failed: Vec<String>,
    /// Необязательные части, которые не получились (`map`, `trainer-ground`, `trainer-stacks`, `ui`): первый запуск
    /// прошёл без них. Старые манифесты без поля читаются как «ничего не пропущено».
    #[serde(default)]
    pub skipped: Vec<String>,
}

/// Папка кэша версии игры.
pub fn build_dir(root: &Path, build: u64) -> PathBuf {
    root.join(build.to_string())
}

/// Необязательные части кэша, которые не получились (из манифеста); манифеста нет — пусто.
pub fn skipped_of(dir: &Path) -> Vec<String> {
    read_manifest(dir).map(|m| m.skipped).unwrap_or_default()
}

pub fn read_manifest(dir: &Path) -> Option<Manifest> {
    serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).ok()?).ok()
}

/// Кэш готов для этой игры: та же версия извлечения, тот же архив (размер и время), файлы данных на месте.
pub fn cache_ready(root: &Path, game: &GameInfo) -> bool {
    let dir = build_dir(root, game.build);
    read_manifest(&dir).is_some_and(|m| {
        m.extractor == EXTRACTOR
            && m.game.build == game.build
            && m.game.kfc_size == game.kfc_size
            && m.game.kfc_modified == game.kfc_modified
            && complete(&dir, &m)
    })
}

/// Кэш годится для работы: совместимая версия извлечения и все части на месте (то же считает `latest_cache`).
pub fn cache_usable(dir: &Path) -> bool {
    read_manifest(dir).is_some_and(|m| compatible(&m) && complete(dir, &m))
}

/// Все части кэша на месте: данные, картинки из манифеста.
fn complete(dir: &Path, m: &Manifest) -> bool {
    m.stages.get("data") == Some(&true)
        && m.stages.get("images") == Some(&true)
        && data_files_present(dir)
        && m.images.keys().all(|rel| {
            safe_rel(rel).is_some_and(|r| std::fs::metadata(dir.join(r)).is_ok_and(|f| f.is_file() && f.len() > 0))
        })
}

/// Путь файла в кэше (кроме данных): `items|ui|skills|fonts/<имя>.<webp|otf|ttf>`, `map/<имя>.webp`,
/// `map/icons/<имя>.webp`, `map/tiles/<1|2>/<имя>.webp`, файлы трейнера. Имя — латиница, цифры, `_-.`.
pub fn safe_rel(rel: &str) -> Option<&str> {
    // Имена устройств Windows (CON, NUL, COM1…) — не файлы.
    let device = |name: &str| {
        let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
        matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit())
    };
    let name_ok = |name: &str, exts: &[&str]| {
        !name.is_empty()
            && !device(name)
            && name.len() <= 120
            && !name.starts_with('.')
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
            && exts.iter().any(|e| name.ends_with(e))
    };
    let parts: Vec<&str> = rel.split('/').collect();
    let ok = match parts.as_slice() {
        [d, name] if matches!(*d, "items" | "ui" | "skills" | "fonts") => name_ok(name, &[".webp", ".otf", ".ttf"]),
        ["map", name] | ["map", "icons", name] | ["map", "tiles", "1" | "2", name] => name_ok(name, &[".webp"]),
        _ => rel == TRAINER_GROUND || rel == TRAINER_STACKS,
    };
    ok.then_some(rel)
}

/// Плитки подробной карты: уровень 2 — 5×5, уровень 1 — 10×10 (`map/tiles/<уровень>/<x>_<y>.webp`).
pub fn all_tiles() -> Vec<String> {
    [(2u32, 5u32), (1, 10)]
        .iter()
        .flat_map(|&(lv, n)| (0..n).flat_map(move |r| (0..n).map(move |c| format!("map/tiles/{lv}/{c}_{r}.webp"))))
        .collect()
}

/// Плитки, которых нет в папке кэша (или они пустые).
pub fn missing_tiles(dir: &Path) -> Vec<String> {
    all_tiles().into_iter().filter(|rel| !std::fs::metadata(dir.join(rel)).is_ok_and(|m| m.is_file() && m.len() > 0)).collect()
}

/// Записать плитку в готовый кэш: временный файл, сброс на диск, переименование.
pub fn write_tile(dir: &Path, rel: &str, bytes: &[u8]) -> Result<(), String> {
    let rel = safe_rel(rel).filter(|r| r.starts_with("map/tiles/")).ok_or_else(|| format!("недопустимый путь {rel}"))?;
    let path = dir.join(rel);
    let tmp = path.with_extension("tmp");
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    write_synced(&tmp, bytes).map_err(|e| format!("не удалось записать {rel}: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("не удалось записать {rel}: {e}"))
}

pub(crate) fn data_files_present(dir: &Path) -> bool {
    DATA_FILES.iter().all(|f| std::fs::metadata(dir.join("data").join(f)).is_ok_and(|m| m.is_file() && m.len() > 0))
}

/// Прежний готовый кэш (любой версии игры, совместимой версии извлечения; самый новый) — запасной,
/// если извлечь не удалось.
pub fn latest_cache(root: &Path) -> Option<u64> {
    std::fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| n.parse::<u64>().ok())
        .filter(|&b| cache_usable(&build_dir(root, b)))
        .max()
}

/// Шаг 1 записи: папка `tmp-<версия>` с файлами данных (проверяется полный и точный состав).
pub fn stage(root: &Path, game: &GameInfo, files: &BTreeMap<String, String>) -> Result<PathBuf, String> {
    for name in DATA_FILES {
        if !files.contains_key(*name) {
            return Err(format!("нет файла данных {name}"));
        }
    }
    if let Some(extra) = files.keys().find(|k| !DATA_FILES.contains(&k.as_str())) {
        return Err(format!("лишний файл данных {extra}"));
    }
    let tmp = root.join(format!("tmp-{}", game.build));
    let _ = std::fs::remove_dir_all(&tmp);
    let data = tmp.join("data");
    std::fs::create_dir_all(&data).map_err(|e| format!("не удалось создать {}: {e}", data.display()))?;
    for (name, text) in files {
        write_synced(&data.join(name), text.as_bytes()).map_err(|e| format!("не удалось записать {name}: {e}"))?;
    }
    Ok(tmp)
}

/// Записать картинку или шрифт в подготовленную папку (путь проверяется).
pub fn stage_file(tmp: &Path, rel: &str, bytes: &[u8]) -> Result<(), String> {
    let rel = safe_rel(rel).ok_or_else(|| format!("недопустимый путь {rel}"))?;
    let path = tmp.join(rel);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // На диск сразу (sync): после сбоя питания кэш не должен считаться готовым с пустыми картинками.
    write_synced(&path, bytes).map_err(|e| format!("не удалось записать {rel}: {e}"))
}

/// Картинка с тем же ключом есть в прежнем кэше — копируем её вместо пересчёта.
pub fn reuse(prev: Option<&(PathBuf, Manifest)>, tmp: &Path, rel: &str, key: &str) -> bool {
    let Some((dir, m)) = prev else { return false };
    if m.images.get(rel).map(String::as_str) != Some(key) || safe_rel(rel).is_none() {
        return false;
    }
    let dest = tmp.join(rel);
    if let Some(d) = dest.parent() {
        if std::fs::create_dir_all(d).is_err() {
            return false;
        }
    }
    let Ok(bytes) = std::fs::read(dir.join(rel)) else { return false };
    !bytes.is_empty() && write_synced(&dest, &bytes).is_ok()
}

/// Прежний готовый кэш совместимой версии извлечения (для `reuse`; картинки сверяются по ключам): самый новый.
pub fn previous(root: &Path) -> Option<(PathBuf, Manifest)> {
    let b = latest_cache(root)?;
    let dir = build_dir(root, b);
    let m = read_manifest(&dir)?;
    Some((dir, m))
}

/// Шаг 3: манифест последним, затем переименование; прежние версии кэша удаляются только после успеха.
/// Удаляются лишь наши папки (`<число>`, `tmp-<число>`, `old-<число>`): рядом может лежать шрифт публичной
/// сборки (`fonts/`, `state.json`).
pub fn finish(root: &Path, game: &GameInfo, tmp: &Path, images: BTreeMap<String, String>, failed: Vec<String>, skipped: Vec<String>) -> Result<(), String> {
    let manifest = Manifest {
        extractor: EXTRACTOR,
        game: game.clone(),
        stages: BTreeMap::from([("data".to_string(), true), ("images".to_string(), true)]),
        images,
        failed,
        skipped,
    };
    if !complete(tmp, &manifest) {
        return Err("кэш собран не полностью".into());
    }
    let json = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    write_synced(&tmp.join("manifest.json"), &json).map_err(|e| format!("не удалось записать манифест: {e}"))?;
    let dest = build_dir(root, game.build);
    // Прежний кэш этой версии не стираем заранее: откладываем в сторону и возвращаем, если замена не удалась.
    let old = root.join(format!("old-{}", game.build));
    let _ = std::fs::remove_dir_all(&old);
    let had_old = dest.exists();
    if had_old {
        std::fs::rename(&dest, &old).map_err(|e| format!("не удалось отложить прежний кэш: {e}"))?;
    }
    if let Err(e) = std::fs::rename(tmp, &dest) {
        if had_old {
            let _ = std::fs::rename(&old, &dest);
        }
        return Err(format!("не удалось переименовать кэш: {e}"));
    }
    // Старые версии и брошенные tmp — после успеха.
    if let Ok(rd) = std::fs::read_dir(root) {
        for e in rd.flatten() {
            let Ok(name) = e.file_name().into_string() else { continue };
            let digits = |d: &str| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit());
            let ours = digits(&name)
                || name.strip_prefix("tmp-").is_some_and(digits)
                || name.strip_prefix("old-").is_some_and(digits);
            if ours && name != game.build.to_string() && e.path().is_dir() {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    Ok(())
}

/// Данные без картинок (тесты): `stage` + `finish`.
#[cfg(test)]
pub fn commit(root: &Path, game: &GameInfo, files: &BTreeMap<String, String>) -> Result<(), String> {
    let tmp = stage(root, game, files)?;
    finish(root, game, &tmp, BTreeMap::new(), Vec::new(), Vec::new())
}

/// Запись файла с принудительным сбросом на диск (сбой питания не оставит манифест без данных).
fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// Забыть кэш версии игры (данные не открылись — например, файл повреждён): удаляется манифест,
/// при следующем запуске данные считаются заново.
pub fn forget(root: &Path, build: u64) -> Result<(), String> {
    let m = build_dir(root, build).join("manifest.json");
    match std::fs::remove_file(&m) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// Настройки программы рядом с кэшем: папка игры, выбранная вручную.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_dir: Option<String>,
}

pub fn read_settings(file: &Path) -> Settings {
    std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Настройки пишутся во временный файл рядом и подменяют прежний одной заменой: обрыв посреди
/// записи не оставляет недописанный `settings.json` (его чтение молча дало бы настройки по умолчанию).
pub fn write_settings(file: &Path, s: &Settings) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?;
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    let res = (|| {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, file)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res.map_err(|e| e.to_string())
}

/// Имя файла данных из запроса окна: только из списка.
pub fn data_file_name(name: &str) -> Option<&'static str> {
    DATA_FILES.iter().copied().find(|f| *f == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_game(dir: &Path, version: &str) {
        std::fs::write(dir.join("enshrouded.exe"), b"MZ").unwrap();
        std::fs::write(dir.join("enshrouded.kfc"), format!("KFC4\0:\0\0\0{version}|^/game38/branches/release|2026\0")).unwrap();
    }

    fn all_files() -> BTreeMap<String, String> {
        DATA_FILES.iter().map(|f| (f.to_string(), format!("{{\"f\":\"{f}\"}}"))).collect()
    }

    #[test]
    fn probe_requires_exe_and_kfc() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(probe_game(t.path()), Err(Problem::NoExe));
        std::fs::write(t.path().join("enshrouded.exe"), b"MZ").unwrap();
        assert_eq!(probe_game(t.path()), Err(Problem::NoKfc));
        std::fs::write(t.path().join("enshrouded.kfc"), b"other format").unwrap();
        assert_eq!(probe_game(t.path()), Err(Problem::NoVersion));
        fake_game(t.path(), "1317040");
        let g = probe_game(t.path()).unwrap();
        assert_eq!(g.build, 1317040);
        assert_eq!(g.steam_build, 0);
        assert!(g.kfc_size > 0);
    }

    #[test]
    fn steam_build_from_library_manifest() {
        let t = tempfile::tempdir().unwrap();
        let game = t.path().join("common").join("Enshrouded");
        std::fs::create_dir_all(&game).unwrap();
        fake_game(&game, "1317040");
        std::fs::write(t.path().join("appmanifest_1203620.acf"), "\"AppState\"\n{\n\t\"buildid\"\t\t\"27093864\"\n}").unwrap();
        assert_eq!(probe_game(&game).unwrap().steam_build, 27093864);
    }

    #[test]
    fn commit_then_ready_and_replaces_old_versions() {
        let t = tempfile::tempdir().unwrap();
        let game_dir = t.path().join("game");
        std::fs::create_dir_all(&game_dir).unwrap();
        fake_game(&game_dir, "100");
        let root = t.path().join("cache");
        std::fs::create_dir_all(root.join("fonts")).unwrap(); // шрифт публичной сборки — не трогаем
        std::fs::write(root.join("state.json"), b"{}").unwrap();
        let g1 = probe_game(&game_dir).unwrap();
        assert!(!cache_ready(&root, &g1));
        assert_eq!(latest_cache(&root), None);
        commit(&root, &g1, &all_files()).unwrap();
        assert!(cache_ready(&root, &g1));
        assert_eq!(latest_cache(&root), Some(100));

        // Игра обновилась: прежний кэш не годится, но остаётся запасным до успешного извлечения.
        fake_game(&game_dir, "200");
        let g2 = probe_game(&game_dir).unwrap();
        assert!(!cache_ready(&root, &g2));
        assert_eq!(latest_cache(&root), Some(100));
        std::fs::create_dir_all(root.join("tmp-150")).unwrap();
        commit(&root, &g2, &all_files()).unwrap();
        assert!(cache_ready(&root, &g2));
        assert!(!root.join("100").exists());
        assert!(!root.join("tmp-150").exists());
        assert!(!root.join("tmp-200").exists());
        assert!(root.join("fonts").is_dir() && root.join("state.json").is_file());
        // Повторная запись той же версии: прежний откладывается и убирается после успеха.
        commit(&root, &g2, &all_files()).unwrap();
        assert!(cache_ready(&root, &g2));
        assert!(!root.join("old-200").exists());
        // Забыть кэш: больше не готов и не запасной.
        forget(&root, 200).unwrap();
        assert!(!cache_ready(&root, &g2));
        assert_eq!(latest_cache(&root), None);
        forget(&root, 200).unwrap();
    }

    #[test]
    fn images_reused_by_key_and_missing_image_breaks_ready() {
        let t = tempfile::tempdir().unwrap();
        let game_dir = t.path().join("game");
        std::fs::create_dir_all(&game_dir).unwrap();
        fake_game(&game_dir, "100");
        let root = t.path().join("cache");
        let g1 = probe_game(&game_dir).unwrap();
        let tmp = stage(&root, &g1, &all_files()).unwrap();
        stage_file(&tmp, "items/1.webp", b"one").unwrap();
        assert!(stage_file(&tmp, "../x.webp", b"x").is_err());
        assert!(stage_file(&tmp, "items/../../x.webp", b"x").is_err());
        assert!(stage_file(&tmp, "data/items.json", b"x").is_err());
        // Картинка в манифесте, но файла нет — не завершаем.
        let imgs = BTreeMap::from([("items/1.webp".to_string(), "k1".to_string()), ("ui/a.webp".to_string(), "k2".to_string())]);
        assert!(finish(&root, &g1, &tmp, imgs.clone(), vec![], vec![]).is_err());
        stage_file(&tmp, "ui/a.webp", b"a").unwrap();
        finish(&root, &g1, &tmp, imgs, vec![], vec![]).unwrap();
        assert!(cache_ready(&root, &g1));

        // Новая версия игры: картинка с тем же ключом копируется из прежнего кэша, с другим — нет.
        fake_game(&game_dir, "200");
        let g2 = probe_game(&game_dir).unwrap();
        let prev = previous(&root);
        let tmp2 = stage(&root, &g2, &all_files()).unwrap();
        assert!(reuse(prev.as_ref(), &tmp2, "items/1.webp", "k1"));
        assert!(!reuse(prev.as_ref(), &tmp2, "ui/a.webp", "другой"));
        assert_eq!(std::fs::read(tmp2.join("items/1.webp")).unwrap(), b"one");

        // Удалили картинку из готового кэша — кэш не готов.
        std::fs::remove_file(root.join("100").join("ui").join("a.webp")).unwrap();
        assert!(!cache_ready(&root, &g1));
    }

    #[test]
    fn empty_data_file_is_not_ready() {
        let t = tempfile::tempdir().unwrap();
        fake_game(t.path(), "100");
        let root = t.path().join("cache");
        let g = probe_game(t.path()).unwrap();
        commit(&root, &g, &all_files()).unwrap();
        std::fs::write(root.join("100").join("data").join("stats.json"), b"").unwrap();
        assert!(!cache_ready(&root, &g));
    }

    #[test]
    fn missing_file_or_changed_archive_means_not_ready() {
        let t = tempfile::tempdir().unwrap();
        fake_game(t.path(), "100");
        let root = t.path().join("cache");
        let g = probe_game(t.path()).unwrap();
        commit(&root, &g, &all_files()).unwrap();
        std::fs::remove_file(root.join("100").join("data").join("items.json")).unwrap();
        assert!(!cache_ready(&root, &g));
        assert_eq!(latest_cache(&root), None);
        commit(&root, &g, &all_files()).unwrap();
        let mut changed = g.clone();
        changed.kfc_size += 1;
        assert!(!cache_ready(&root, &changed));
        let mut old = read_manifest(&build_dir(&root, 100)).unwrap();
        old.extractor = EXTRACTOR + 1;
        std::fs::write(build_dir(&root, 100).join("manifest.json"), serde_json::to_vec(&old).unwrap()).unwrap();
        assert!(!cache_ready(&root, &g));
        assert_eq!(latest_cache(&root), None);
        // кэш прежней совместимой версии извлечения: не готов (пересобрать), но годится запасным
        old.extractor = EXTRACTOR_COMPATIBLE;
        std::fs::write(build_dir(&root, 100).join("manifest.json"), serde_json::to_vec(&old).unwrap()).unwrap();
        assert!(!cache_ready(&root, &g));
        assert_eq!(latest_cache(&root), Some(100));
        // `game_data_use` проверяет тем же: прежняя совместимая версия принимается
        assert!(cache_usable(&build_dir(&root, 100)));
        old.extractor = EXTRACTOR_COMPATIBLE - 1;
        std::fs::write(build_dir(&root, 100).join("manifest.json"), serde_json::to_vec(&old).unwrap()).unwrap();
        assert_eq!(latest_cache(&root), None);
        assert!(!cache_usable(&build_dir(&root, 100)));
    }

    #[test]
    fn manifest_skipped_is_optional_and_roundtrips() {
        let t = tempfile::tempdir().unwrap();
        fake_game(t.path(), "100");
        let root = t.path().join("cache");
        let g = probe_game(t.path()).unwrap();
        commit(&root, &g, &all_files()).unwrap();
        let path = build_dir(&root, 100).join("manifest.json");
        let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        // старый манифест: поля нет
        v.as_object_mut().unwrap().remove("skipped");
        std::fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
        let m = read_manifest(&build_dir(&root, 100)).unwrap();
        assert!(m.skipped.is_empty());
        assert!(cache_usable(&build_dir(&root, 100)));
        // кэш без необязательных частей готов и читается обратно
        let mut m2 = m.clone();
        m2.skipped = vec!["map".into(), "trainer-ground".into()];
        std::fs::write(&path, serde_json::to_vec(&m2).unwrap()).unwrap();
        assert_eq!(read_manifest(&build_dir(&root, 100)).unwrap().skipped, m2.skipped);
        // это же отдаёт `game_data_use` окну программы
        assert_eq!(skipped_of(&build_dir(&root, 100)), m2.skipped);
        assert!(skipped_of(&build_dir(&root, 999)).is_empty());
        assert!(cache_ready(&root, &g));
    }

    #[test]
    fn commit_rejects_incomplete_or_unknown_files() {
        let t = tempfile::tempdir().unwrap();
        fake_game(t.path(), "100");
        let g = probe_game(t.path()).unwrap();
        let root = t.path().join("cache");
        let mut files = all_files();
        files.remove("items.json");
        assert!(commit(&root, &g, &files).is_err());
        let mut files = all_files();
        files.insert("../evil.json".into(), "{}".into());
        assert!(commit(&root, &g, &files).is_err());
        assert!(!build_dir(&root, 100).exists());
    }

    #[test]
    fn settings_roundtrip() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("settings.json");
        assert_eq!(read_settings(&f), Settings::default());
        let s = Settings { game_dir: Some("D:\\Games\\Enshrouded".into()) };
        write_settings(&f, &s).unwrap();
        assert_eq!(read_settings(&f), s);
        // Н5: замена через временный файл — повторная запись поверх, временного файла не остаётся
        let s2 = Settings { game_dir: Some("E:\\Игры\\Enshrouded".into()) };
        write_settings(&f, &s2).unwrap();
        assert_eq!(read_settings(&f), s2);
        assert!(!t.path().join("settings.json.tmp").exists());
    }

    #[test]
    fn tiles_listed_and_written() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(all_tiles().len(), 125);
        assert_eq!(missing_tiles(tmp.path()).len(), 125);
        write_tile(tmp.path(), "map/tiles/2/0_0.webp", b"x").unwrap();
        assert_eq!(missing_tiles(tmp.path()).len(), 124);
        assert!(!tmp.path().join("map/tiles/2/0_0.tmp").exists());
        assert!(write_tile(tmp.path(), "map/world.webp", b"x").is_err());
        assert!(write_tile(tmp.path(), "map/tiles/../../x.webp", b"x").is_err());
    }

    #[test]
    fn cache_paths_are_whitelisted() {
        for ok in ["items/1.webp", "ui/a_b.webp", "fonts/H.otf", "map/world.webp", "map/icons/x.webp", "map/tiles/1/3_4.webp", TRAINER_GROUND, TRAINER_STACKS] {
            assert_eq!(safe_rel(ok), Some(ok), "{ok}");
        }
        for bad in ["map/tiles/3/1.webp", "map/x.png", "map/icons/../a.webp", "map/.webp", "trainer/x.json", "data/items.json", "items/a/b.webp", "../a.webp", "map/tiles/1/a/b.webp", "map/icons/CON.webp", "items/nul.webp", "ui/com1.webp"] {
            assert_eq!(safe_rel(bad), None, "{bad}");
        }
    }

    #[test]
    fn data_names_are_whitelisted() {
        assert_eq!(data_file_name("items.json"), Some("items.json"));
        assert_eq!(data_file_name("../items.json"), None);
        assert_eq!(data_file_name("world.json"), None);
    }
}
