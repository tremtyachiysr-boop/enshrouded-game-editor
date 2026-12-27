// Команды Tauri: поиск сейвов, открытие, запись модели с бэкапом, откат, открытие папки.
// Формат сейва, проверки записи и бэкапы — в `ens_save::io`; здесь только проверка «игра запущена».
use ens_save::{io, SaveModel};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

use crate::game;

const GAME_RUNNING_MSG: &str = "game-running";

/// Журнал неудачных записей сейва: в окне — понятная фраза, а подробная причина (какой блок, какая
/// проверка) — сюда, в папку данных программы, чтобы по ней можно было найти ошибку.
const ERROR_LOG: &str = "save-errors.log";
/// Больше — журнал начинается заново (старые записи не нужны).
const ERROR_LOG_MAX: u64 = 256 * 1024;

fn logged<T>(what: &str, path: &str, result: Result<T, String>) -> Result<T, String> {
    if let Err(e) = &result {
        if e.split('|').next() != Some(GAME_RUNNING_MSG) {
            if let Some(dir) = dirs::data_local_dir().map(|d| d.join("local.enshrouded.editor")) {
                log_error(&dir.join(ERROR_LOG), &format!("{} {what} {path}: {e}
", io::stamp_now()));
            }
        }
    }
    result
}

pub(crate) fn log_error(file: &Path, line: &str) {
    use std::io::Write;
    if fs::metadata(file).is_ok_and(|m| m.len() > ERROR_LOG_MAX) {
        let _ = fs::remove_file(file);
    }
    if let Some(d) = file.parent() {
        let _ = fs::create_dir_all(d);
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = f.write_all(line.as_bytes());
    }
}

#[derive(Serialize)]
pub struct SaveEntry {
    path: String,
    source: &'static str,
    slot: u32,
    modified: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteResult {
    /// Путь бэкапа; пустая строка — файл не менялся.
    backup: String,
    /// SHA-256 файла после записи.
    sha256: String,
    /// Модель записанного файла: следующая запись идёт от неё.
    model: SaveModel,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairResult {
    backup: String,
    world_backup: String,
    sha256: String,
    world_sha256: String,
    model: SaveModel,
    world_model: SaveModel,
}

fn mtime_ms(p: &Path) -> u64 {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

/// `character<N>.ksd` -> Some(N); `character.ksd` -> Some(0); остальное -> None.
fn slot_of(name: &str) -> Option<u32> {
    let lower = name.to_ascii_lowercase();
    let mid = lower.strip_prefix("character")?.strip_suffix(".ksd")?;
    if mid.is_empty() {
        return Some(0);
    }
    if mid.bytes().all(|b| b.is_ascii_digit()) {
        mid.parse().ok()
    } else {
        None
    }
}

fn scan_dir(dir: &Path, source: &'static str, out: &mut Vec<SaveEntry>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Some(slot) = p.file_name().and_then(|n| n.to_str()).and_then(slot_of) else { continue };
        if !p.is_file() {
            continue;
        }
        out.push(SaveEntry { path: p.to_string_lossy().into_owned(), source, slot, modified: mtime_ms(&p) });
    }
}

#[tauri::command(async)]
pub fn list_saves() -> Vec<SaveEntry> {
    let mut out = Vec::new();
    for root in crate::steam::steam_roots() {
        let Ok(rd) = fs::read_dir(root.join("userdata")) else { continue };
        for u in rd.flatten() {
            scan_dir(&u.path().join("1203620").join("remote"), "steam", &mut out);
        }
    }
    if let Some(home) = dirs::home_dir() {
        let local = home.join("Saved Games").join("keen games").join("Enshrouded").join("default");
        scan_dir(&local, "local", &mut out);
    }
    out.sort_by(|a, b| a.source.cmp(b.source).then(a.slot.cmp(&b.slot)).then(a.path.cmp(&b.path)));
    out
}

/// Номер мира в имени `worldN.ksd` (`world.ksd` — 0); не файл мира — None.
fn world_no(name: &str) -> Option<u32> {
    let d = name.to_ascii_lowercase().strip_prefix("world")?.strip_suffix(".ksd")?.to_string();
    if d.is_empty() {
        return Some(0);
    }
    if !d.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    d.parse().ok()
}

/// Файлы миров в папке сейва персонажа, по номеру. Номер мира в игре не связан с номером персонажа:
/// персонаж 0 может играть в мире 1 (issue #3, 12.12).
pub(crate) fn worlds_beside(character: &Path) -> Vec<String> {
    let Some(dir) = character.parent() else { return Vec::new() };
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<(u32, String)> = rd
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| Some((world_no(e.file_name().to_str()?)?, e.path().to_string_lossy().into_owned())))
        .collect();
    v.sort();
    v.into_iter().map(|x| x.1).collect()
}

/// Папки сейвов игры: Steam (`userdata/*/1203620/remote`) и локальная `Saved Games/.../default`.
fn game_save_dirs() -> Vec<std::path::PathBuf> {
    let mut v = Vec::new();
    for root in crate::steam::steam_roots() {
        let Ok(rd) = fs::read_dir(root.join("userdata")) else { continue };
        for u in rd.flatten() {
            v.push(u.path().join("1203620").join("remote"));
        }
    }
    if let Some(home) = dirs::home_dir() {
        v.push(home.join("Saved Games").join("keen games").join("Enshrouded").join("default"));
    }
    v
}

/// Миры для персонажа: сначала из его папки, затем из других папок сейвов игры. Игра пускает
/// персонажа Steam в локальный мир (проверено пользователем 22.12), поэтому мир не обязан лежать рядом.
pub(crate) fn worlds_for(character: &Path, dirs: &[std::path::PathBuf]) -> Vec<String> {
    let mut out = worlds_beside(character);
    let own = character.parent().map(|d| d.to_string_lossy().to_lowercase());
    for d in dirs {
        if own.as_deref() == Some(d.to_string_lossy().to_lowercase().as_str()) {
            continue;
        }
        for w in worlds_beside(&d.join("character0.ksd")) {
            if !out.iter().any(|o| o.eq_ignore_ascii_case(&w)) {
                out.push(w);
            }
        }
    }
    out
}

#[tauri::command(async)]
pub fn list_worlds(character: String) -> Vec<String> {
    worlds_for(Path::new(&character), &game_save_dirs())
}

/// Открыть сейв: Rust сам читает файл; в интерфейс уходят отпечаток, модель и распакованные
/// тела запрошенных блоков (base64), байты файла — нет.
#[tauri::command(async)]
pub fn save_open(path: String, payloads: Vec<String>, model: bool) -> Result<io::Opened, String> {
    // Пока игра запущена, сейв не открываем (она держит его в работе). Исключение — только чтение
    // отдельных блоков мира без модели (свои алтари на карте в «Онлайн»): файл не меняется, неудачное
    // чтение (игра пишет файл) интерфейс просто пропускает.
    let world_peek = !model && crate::world_commands::is_world_file(Path::new(&path));
    if game::is_running() && !world_peek {
        return Err(GAME_RUNNING_MSG.into());
    }
    io::open(Path::new(&path), &payloads, model)
}

/// Имя и уровень персонажа для списка слотов.
#[tauri::command(async)]
pub fn save_summary(path: String) -> Result<io::Summary, String> {
    if game::is_running() {
        return Err(GAME_RUNNING_MSG.into());
    }
    io::summary(Path::new(&path))
}

/// Проверки по данным игры для записи (краски — из справочника предметов кэша, как у интерфейса).
/// Справочник не загружен — `NO_RULES`: новая краска не пишется, остальное пишется как обычно.
fn game_rules() -> &'static ens_save::rules::Rules {
    crate::world_commands::catalog().map(|c| c.rules()).unwrap_or(&ens_save::rules::NO_RULES)
}

/// Записать модель в открытый файл. Все проверки и сама запись — в `ens_save::io::write_model`.
#[tauri::command(async)]
pub fn save_write(path: String, expect_sha256: String, model: SaveModel, reveal_fog: Option<bool>) -> Result<WriteResult, String> {
    let result = save_write_inner(&path, &expect_sha256, &model, reveal_fog.unwrap_or(false));
    logged("save_write", &path, result)
}

fn save_write_inner(path: &str, expect_sha256: &str, model: &SaveModel, reveal_fog: bool) -> Result<WriteResult, String> {
    game::ensure_closed(false)?;
    let root = io::backup_root()?;
    // «Открыть всю карту» (reveal_fog): туман войны персонажа открывается в той же записи, после бэкапа
    let w = io::ModelWrite { path: Path::new(path), expect_sha: expect_sha256, model, rules: game_rules(), reveal_fog };
    let done = io::write_one(w, &root, &io::stamp_now())?;
    Ok(WriteResult { backup: done.backup, sha256: done.sha256, model: done.model })
}

/// Один файл пары: путь, отпечаток при открытии, модель.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WriteArg {
    path: String,
    expect_sha256: String,
    model: SaveModel,
    /// «Открыть всю карту»: открыть туман войны персонажа целиком в этой записи (только у файла персонажа).
    #[serde(default)]
    reveal_fog: bool,
}

impl WriteArg {
    fn as_write(&self) -> io::ModelWrite<'_> {
        io::ModelWrite { path: Path::new(&self.path), expect_sha: &self.expect_sha256, model: &self.model, rules: game_rules(), reveal_fog: self.reveal_fog }
    }
}

/// Персонаж и мир слота одной записью: оба отпечатка сверяются и обе модели проверяются до
/// записи (`ens_save::io::write_model_pair`); не вышло — ни один файл не меняется.
#[tauri::command(async)]
pub fn save_write_pair(character: WriteArg, world: WriteArg) -> Result<PairResult, String> {
    let result = save_write_pair_inner(&character, &world);
    logged("save_write_pair", &character.path, result)
}

fn save_write_pair_inner(character: &WriteArg, world: &WriteArg) -> Result<PairResult, String> {
    game::ensure_closed(true)?;
    let root = io::backup_root()?;
    let (c, w) = io::write_model_pair(character.as_write(), world.as_write(), &root, &io::stamp_now())?;
    Ok(PairResult {
        backup: c.backup,
        world_backup: w.backup,
        sha256: c.sha256,
        world_sha256: w.sha256,
        model: c.model,
        world_model: w.model,
    })
}

/// Мир слота для общей записи: модель (рецепты мира) и/или правки сундуков и имени мира.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorldWriteArg {
    path: String,
    expect_sha256: String,
    model: Option<SaveModel>,
    edits: Vec<ens_save::world::WorldEdit>,
}

/// Общая кнопка «Сохранить»: персонаж и мир слота (рецепты мира, сундуки, имя мира) одной записью.
/// Мир собирается из модели, затем к ним применяются правки сундуков (те же проверки, что были у
/// отдельной записи мира). Оба файла собираются и проверяются до записи; не вышло — ни один не меняется.
#[tauri::command(async)]
pub fn save_write_slot(character: WriteArg, world: WorldWriteArg) -> Result<PairResult, String> {
    let result = save_write_slot_inner(&character, &world);
    logged("save_write_slot", &character.path, result)
}

fn save_write_slot_inner(character: &WriteArg, world: &WorldWriteArg) -> Result<PairResult, String> {
    use crate::world_commands::{catalog, edit_err, is_world_file};
    if !is_world_file(Path::new(&world.path)) {
        return Err("not-world".into());
    }
    game::ensure_closed(true)?;
    let root = io::backup_root()?;
    let codec = ens_save::DefaultCodec::default();
    let (c, w) = io::write_pair_with(
        character.as_write(),
        Path::new(&world.path),
        &world.expect_sha256,
        |orig| {
            let built = match &world.model {
                Some(m) => io::build_checked_with(orig, m, game_rules())?,
                None => orig.to_vec(),
            };
            let built = if world.edits.is_empty() {
                built
            } else {
                ens_save::world::apply_edits(&built, &world.edits, catalog()?, &codec).map_err(edit_err)?
            };
            // игру могли запустить, пока собирали файлы
            game::ensure_closed(true)?;
            Ok(built)
        },
        &root,
        &io::stamp_now(),
    )?;
    Ok(PairResult {
        backup: c.backup,
        world_backup: w.backup,
        sha256: c.sha256,
        world_sha256: w.sha256,
        model: c.model,
        world_model: w.model,
    })
}

#[tauri::command(async)]
pub fn list_backups(path: String) -> Result<Vec<io::BackupEntry>, String> {
    io::list_backups_in(&io::backup_roots(), Path::new(&path))
}

/// Откат: сначала бэкап текущего файла, потом запись содержимого бэкапа.
/// Принимается только бэкап этого же файла (программы или игры), читаемый как сейв.
#[tauri::command(async)]
pub fn restore_backup(backup: String, target: String) -> Result<(), String> {
    // мир держит и выделенный сервер
    let world = Path::new(&target).file_name().and_then(|n| n.to_str()).is_some_and(|n| n.to_ascii_lowercase().starts_with("world"));
    game::ensure_closed(world)?;
    let root = io::backup_root()?;
    io::restore_backup_in(Path::new(&backup), Path::new(&target), &io::backup_roots(), &root, &io::stamp_now())
}

/// Н4: прерванные парные записи «персонаж + мир» (метка осталась после обрыва между заменами файлов).
#[tauri::command(async)]
pub fn pair_pending() -> Vec<io::PendingPair> {
    io::pending_pairs(&io::backup_roots())
}

/// Н4: вернуть оба файла прерванной пары из бэкапов, сделанных перед той записью (игра закрыта).
#[tauri::command(async)]
pub fn pair_restore(marker: String) -> Result<(), String> {
    game::ensure_closed(true)?;
    let root = io::backup_root()?;
    let result = io::restore_pair(Path::new(&marker), &io::backup_roots(), &root, &io::stamp_now());
    logged("pair_restore", &marker, result)
}

/// Н4: не возвращать — убрать метку, файлы не трогаются.
#[tauri::command(async)]
pub fn pair_dismiss(marker: String) -> Result<(), String> {
    io::dismiss_pair(Path::new(&marker), &io::backup_roots())
}

/// Папки сейвов: Steam (userdata, id игры 1203620, папка remote) и локальные «Saved Games», плюс корень бэкапов программы.
pub(crate) fn save_roots() -> Vec<std::path::PathBuf> {
    let mut v = Vec::new();
    for root in crate::steam::steam_roots() {
        let Ok(rd) = fs::read_dir(root.join("userdata")) else { continue };
        for u in rd.flatten() {
            v.push(u.path().join("1203620").join("remote"));
        }
    }
    if let Some(home) = dirs::home_dir() {
        v.push(home.join("Saved Games").join("keen games").join("Enshrouded").join("default"));
    }
    v.extend(io::backup_roots());
    v
}

/// Можно ли показать путь в проводнике: он лежит внутри папки сейвов/бэкапов (или в папке, где
/// есть файл персонажа — для сейва, открытого вручную). Файл показываем только `.ksd`.
fn folder_allowed(path: &Path, roots: &[std::path::PathBuf]) -> bool {
    // сетевые и устройственные пути не разбираем: canonicalize уже обращается к сети
    if path.to_string_lossy().starts_with("\\\\") || path.to_string_lossy().starts_with("//") {
        return false;
    }
    let Ok(real) = path.canonicalize() else { return false };
    if real.is_file() && !real.extension().is_some_and(|x| x.eq_ignore_ascii_case("ksd")) {
        return false;
    }
    if roots.iter().filter_map(|r| r.canonicalize().ok()).any(|r| real.starts_with(&r)) {
        return true;
    }
    let dir = if real.is_file() { real.parent().map(Path::to_path_buf) } else { Some(real) };
    let Some(dir) = dir else { return false };
    fs::read_dir(dir).is_ok_and(|rd| rd.flatten().any(|e| e.path().is_file() && e.file_name().to_str().is_some_and(|n| slot_of(n).is_some() || n.to_ascii_lowercase().starts_with("world"))))
}

#[tauri::command]
pub fn open_folder(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if !folder_allowed(p, &save_roots()) {
        return Err("folder-not-allowed".into());
    }
    let mut cmd = std::process::Command::new("explorer");
    if p.is_file() {
        cmd.arg(format!("/select,{}", p.display()));
    } else {
        cmd.arg(p);
    }
    // explorer возвращает ненулевой код даже при успехе — смотрим только на запуск
    cmd.spawn().map(|_| ()).map_err(|e| format!("open-failed|{e}"))
}

/// Страница донатов (окно «О программе»). Адрес зашит: страница не может открыть произвольную ссылку.
const DONATE_URL: &str = "https://ko-fi.com/sergeiromanovi4";

#[tauri::command]
pub fn open_donate() -> Result<(), String> {
    // explorer с адресом открывает браузер по умолчанию; код возврата у explorer ненадёжен — смотрим только на запуск
    std::process::Command::new("explorer")
        .arg(DONATE_URL)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("open-failed|{e}"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn worlds_beside_lists_world_files_by_number() {
        let d = std::env::temp_dir().join(format!("ens-worlds-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        for n in ["character0.ksd", "world10.ksd", "world1.ksd", "world1.ksd.backup", "global.ksd"] {
            fs::write(d.join(n), b"x").unwrap();
        }
        let got: Vec<String> = worlds_beside(&d.join("character0.ksd")).iter().map(|p| Path::new(p).file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(got, ["world1.ksd", "world10.ksd"]);
        let _ = fs::remove_dir_all(&d);
    }

    /// Миры из других папок сейвов — после своих, без повторов (персонаж Steam в локальном мире).
    #[test]
    fn worlds_for_adds_other_save_folders() {
        let t = tempfile::tempdir().unwrap();
        let (steam, local) = (t.path().join("remote"), t.path().join("default"));
        for (d, names) in [(&steam, &["character0.ksd", "world0.ksd"][..]), (&local, &["character0.ksd", "world0.ksd", "world1.ksd"][..])] {
            fs::create_dir_all(d).unwrap();
            for n in names {
                fs::write(d.join(n), b"x").unwrap();
            }
        }
        let got = worlds_for(&steam.join("character0.ksd"), &[steam.clone(), local.clone()]);
        let want: Vec<String> = [steam.join("world0.ksd"), local.join("world0.ksd"), local.join("world1.ksd")].iter().map(|p| p.to_string_lossy().into_owned()).collect();
        assert_eq!(got, want);
    }

    use super::*;

    #[test]
    fn error_log_appends_and_restarts_when_big() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("x").join(ERROR_LOG);
        log_error(&f, "a
");
        log_error(&f, "b
");
        assert_eq!(fs::read_to_string(&f).unwrap(), "a
b
");
        fs::write(&f, vec![b'z'; ERROR_LOG_MAX as usize + 1]).unwrap();
        log_error(&f, "c
");
        assert_eq!(fs::read_to_string(&f).unwrap(), "c
");
    }

    #[test]
    fn slot_parsing() {
        assert_eq!(slot_of("character0.ksd"), Some(0));
        assert_eq!(slot_of("character12.ksd"), Some(12));
        assert_eq!(slot_of("character.ksd"), Some(0));
        assert_eq!(slot_of("character0.ksd.tmp"), None);
        assert_eq!(slot_of("characterX.ksd"), None);
        assert_eq!(slot_of("world.ksd"), None);
        assert_eq!((world_no("world0.ksd"), world_no("World12.KSD"), world_no("world.ksd")), (Some(0), Some(12), Some(0)));
        assert_eq!((world_no("world0.ksd.tmp"), world_no("worldX.ksd"), world_no("character0.ksd")), (None, None, None));
    }

    #[test]
    fn open_folder_is_limited_to_save_and_backup_folders() {
        let d = tempfile::tempdir().unwrap();
        let (saves, other, manual) = (d.path().join("saves"), d.path().join("other"), d.path().join("manual"));
        for x in [&saves, &other, &manual] {
            fs::create_dir_all(x.join("sub")).unwrap();
        }
        fs::write(manual.join("character0.ksd"), b"x").unwrap();
        fs::write(saves.join("character0.ksd"), b"x").unwrap();
        fs::write(saves.join("note.txt"), b"x").unwrap();
        let roots = vec![saves.clone()];
        assert!(folder_allowed(&saves, &roots));
        assert!(folder_allowed(&saves.join("sub"), &roots));
        assert!(folder_allowed(&saves.join("character0.ksd"), &roots));
        assert!(!folder_allowed(&saves.join("note.txt"), &roots));
        assert!(folder_allowed(&manual, &roots), "папка с файлом персонажа");
        assert!(!folder_allowed(&other, &roots));
        assert!(!folder_allowed(&saves.join("..").join("other"), &roots));
        assert!(!folder_allowed(&d.path().join("missing"), &roots));
    }

    #[test]
    fn answers_and_arguments_follow_the_contract() {
        let empty = || SaveModel { header: Default::default(), blocks: vec![] };
        let one = WriteResult { backup: "b".into(), sha256: "s".into(), model: empty() };
        assert_eq!(
            serde_json::to_string(&one).unwrap(),
            r#"{"backup":"b","sha256":"s","model":{"header":"","blocks":[]}}"#
        );
        let pair = PairResult {
            backup: "b".into(),
            world_backup: "wb".into(),
            sha256: "s".into(),
            world_sha256: "ws".into(),
            model: empty(),
            world_model: empty(),
        };
        let json = serde_json::to_value(&pair).unwrap();
        let keys: Vec<&str> = json.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["backup", "model", "sha256", "worldBackup", "worldModel", "worldSha256"]);
        let arg: WriteArg = serde_json::from_str(
            r#"{"path":"D:/s/character0.ksd","expectSha256":"ab","model":{"header":"","blocks":[]}}"#,
        )
        .unwrap();
        assert_eq!((arg.path.as_str(), arg.expect_sha256.as_str()), ("D:/s/character0.ksd", "ab"));
        assert!(arg.as_write().model.blocks.is_empty());
        assert!(serde_json::from_str::<WriteArg>(r#"{"path":"p","expectSha256":"ab","bytes":[1]}"#).is_err());
    }
}
