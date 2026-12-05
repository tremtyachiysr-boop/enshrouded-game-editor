// Файлы поддержки версии игры (выпуск «1.0», `архитектура-обновления-без-exe.md`): ищем `*.ens-support`
// в папке `support` рядом с exe и в данных программы, проверяем подпись и схему (ens-support), выбираем
// действующий файл для каждого exe игры (отзыв, защита от отката — `support/state.json`) и передаём трейнеру
// (ens-live: профиль — только после сверки с кодом exe; выключатели функций). Окну — состояние для «О программе».
// Нет файлов — всё как раньше.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ens_live::live::{adapt, game_link, pe, profile, support as live_support};
use ens_support::format::MAX_SIZE;
use ens_support::select::{choose, State};
use ens_support::SupportFile;
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

const EXT: &str = "ens-support";

/// Действующие файлы (по SHA-256 exe игры) и отказы (имя файла, причина).
#[derive(Default)]
struct Loaded {
    active: BTreeMap<String, SupportFile>,
    rejected: Vec<(String, String)>,
}

static LOADED: Mutex<Option<Loaded>> = Mutex::new(None);

fn local_support<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    app.path().app_local_data_dir().ok().map(|d| d.join("support"))
}

/// Папки с файлами: рядом с exe программы и в данных программы (куда кладёт кнопка «Добавить»).
fn support_dirs<R: Runtime>(app: &AppHandle<R>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("support"))) {
        out.push(d);
    }
    out.extend(local_support(app));
    out
}

/// Прочитать файл (размер — до чтения): текст.
fn read_text(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > MAX_SIZE as u64 {
        return Err("не файл поддержки".into());
    }
    std::fs::read_to_string(path).map_err(|_| "файл повреждён".to_string())
}

/// Прочитать и проверить один файл.
fn read_one(path: &Path) -> Result<SupportFile, String> {
    ens_support::verify(&read_text(path)?)
}

fn scan(dirs: &[PathBuf]) -> (Vec<SupportFile>, Vec<(String, String)>) {
    let (mut files, mut rejected) = (Vec::new(), Vec::new());
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == EXT)).collect();
        paths.sort();
        for p in paths.into_iter().take(200) {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            match read_one(&p) {
                Ok(f) => files.push(f),
                Err(e) => rejected.push((name, e)),
            }
        }
    }
    (files, rejected)
}

fn state_file<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    local_support(app).map(|d| d.join("state.json"))
}

/// Запись через временный файл и переименование: сбой посреди записи не оставляет пустой файл.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

/// Перечитать файлы поддержки и передать трейнеру. Вызывается при запуске и после «Добавить файл».
pub fn reload<R: Runtime>(app: &AppHandle<R>) {
    let (files, mut rejected) = scan(&support_dirs(app));
    let sf = state_file(app);
    // Состояние защиты от отката: нет файла — пустое; файл есть, но не читается — не принимаем ни одного
    // файла поддержки (иначе испорченное состояние снимало бы защиту).
    let before: Option<State> = match sf.as_ref().map(|f| std::fs::read(f)) {
        None => None,
        Some(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => Some(State::default()),
        Some(Err(_)) => None,
        Some(Ok(b)) => serde_json::from_slice(&b).ok(),
    };
    let Some(before) = before else {
        rejected.push(("state.json".into(), "сведения о принятых файлах повреждены".into()));
        live_support::set(BTreeMap::new());
        *LOADED.lock().unwrap_or_else(|p| p.into_inner()) = Some(Loaded { active: BTreeMap::new(), rejected });
        return;
    };
    let mut state = before.clone();
    let choice = choose(files, &mut state);
    if state != before {
        if let (Some(f), Ok(bytes)) = (&sf, serde_json::to_vec_pretty(&state)) {
            // Защита от отката: не записалось — сработает при следующем запуске (не критично).
            let _ = write_atomic(f, &bytes);
        }
    }
    rejected.extend(choice.rejected.iter().map(|(n, why)| (format!("№ {n}"), why.clone())));
    let entries = choice
        .active
        .iter()
        .map(|(sha, f)| {
            let e = live_support::Entry {
                serial: f.serial,
                profile: f.trainer.profile.as_ref().map(|p| p.to_string()),
                off: f.trainer.off.iter().cloned().collect(),
            };
            (sha.clone(), e)
        })
        .collect();
    live_support::set(entries);
    *LOADED.lock().unwrap_or_else(|p| p.into_inner()) = Some(Loaded { active: choice.active, rejected });
}

/// Поддержка установленной версии игры (для «О программе»).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SupportStatus {
    /// `full` — трейнер проверен (вшитый профиль); `file` — проверен файлом поддержки; `partial` — подстройка
    /// по коду игры, часть функций выключена; `none` — трейнер на этой версии не работает; `no-game` — игра не найдена.
    pub level: &'static str,
    /// Действующий файл поддержки для этой версии игры: номер и дата.
    pub serial: Option<u64>,
    pub issued: Option<String>,
    /// Сейвы редактора проверены в игре на этой версии (из файла поддержки).
    pub save_verified: bool,
    /// Функции, выключенные файлом.
    pub off: Vec<String>,
    pub message_ru: Option<String>,
    pub message_en: Option<String>,
    /// Файлы, которые не приняты (имя или номер, причина простыми словами).
    pub rejected: Vec<(String, String)>,
}

fn status_for(game_dir: Option<PathBuf>) -> SupportStatus {
    let guard = LOADED.lock().unwrap_or_else(|p| p.into_inner());
    let loaded = guard.as_ref();
    let rejected = loaded.map(|l| l.rejected.clone()).unwrap_or_default();
    let mut st = SupportStatus { level: "no-game", serial: None, issued: None, save_verified: false, off: Vec::new(), message_ru: None, message_en: None, rejected };
    let Some(bytes) = game_dir.and_then(|d| std::fs::read(d.join("enshrouded.exe")).ok()) else { return st };
    let sha = pe::sha256_hex(&bytes);
    let file = loaded.and_then(|l| l.active.get(&sha)).cloned();
    drop(guard);
    let mut level = None;
    if let Some(f) = &file {
        st.serial = Some(f.serial);
        st.issued = Some(f.issued.clone());
        st.save_verified = f.save.verified;
        st.off = f.trainer.off.clone();
        st.message_ru = f.message_for("ru").map(String::from);
        st.message_en = f.message_for("en").map(String::from);
        if let Some(p) = &f.trainer.profile {
            if game_link::support_profile(&p.to_string(), &sha, &bytes, f.serial).is_ok() {
                level = Some("file");
            } else {
                st.rejected.push((format!("№ {}", f.serial), "профиль трейнера не сходится с этой версией игры".into()));
            }
        }
    }
    st.level = level.unwrap_or_else(|| {
        if profile::select(&sha).is_some() {
            "full"
        } else if adapt::adapt_exe(&bytes).is_ok() {
            "partial"
        } else {
            "none"
        }
    });
    st
}

/// Папка игры: выбранная в программе или найденная в Steam.
fn game_dir<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    crate::game_data::chosen_game_dir(app)
}

#[tauri::command(async)]
pub fn support_status(app: AppHandle) -> SupportStatus {
    status_for(game_dir(&app))
}

/// SHA-256 exe игры с кэшем по (путь, размер, время): exe 60 МБ не хешируется при каждом запуске окна.
fn exe_sha(dir: &Path) -> Option<String> {
    static CACHE: Mutex<Option<((PathBuf, u64, std::time::SystemTime), String)>> = Mutex::new(None);
    let path = dir.join("enshrouded.exe");
    let meta = std::fs::metadata(&path).ok()?;
    let key = (path.clone(), meta.len(), meta.modified().ok()?);
    let mut c = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((k, sha)) = c.as_ref() {
        if *k == key {
            return Some(sha.clone());
        }
    }
    let sha = pe::sha256_hex(&std::fs::read(&path).ok()?);
    *c = Some((key, sha.clone()));
    Some(sha)
}

/// Сейвы проверены на установленной версии игры (по файлу поддержки): версия игры («версия сборки»)
/// из файла — окно сверяет её с версией своих данных. None — не проверены.
#[tauri::command(async)]
pub fn support_save_verified(app: AppHandle) -> Option<u64> {
    let sha = exe_sha(&game_dir(&app)?)?;
    let guard = LOADED.lock().unwrap_or_else(|p| p.into_inner());
    let f = guard.as_ref()?.active.get(&sha)?;
    f.save.verified.then_some(f.game.internal_build)
}

/// Добавить файл поддержки (кнопка в «О программе»): проверить и скопировать в данные программы.
/// Имя копии — из содержимого (`<сборка Steam>-<номер>.ens-support`), не из пути пользователя.
#[tauri::command(async)]
pub fn support_add(app: AppHandle, path: String) -> Result<SupportStatus, String> {
    // Читаем один раз: сохраняется ровно тот текст, что проверен.
    let text = read_text(Path::new(&path))?;
    let f = ens_support::verify(&text)?;
    let dir = local_support(&app).ok_or("нет папки данных программы")?;
    let dest = dir.join(format!("{}-{}.{EXT}", f.game.steam_build, f.serial));
    write_atomic(&dest, text.as_bytes()).map_err(|e| format!("не удалось сохранить файл: {e}"))?;
    reload(&app);
    // Подпись верна, но файл не действует (отозван, устарел) — не «добавлен»: убираем копию.
    let active = LOADED
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .and_then(|l| l.active.get(&f.game.exe_sha256))
        .is_some_and(|a| a.serial == f.serial);
    if !active {
        let _ = std::fs::remove_file(&dest);
        reload(&app);
        return Err("файл устарел или отозван".into());
    }
    Ok(status_for(game_dir(&app)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_skips_foreign_and_broken_files() {
        let dir = std::env::temp_dir().join(format!("ens-support-scan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.ens-support"), "ens-support 1\nAAAA\n{}").unwrap();
        std::fs::write(dir.join("b.txt"), "x").unwrap();
        std::fs::write(dir.join("c.ens-support"), vec![b'x'; MAX_SIZE + 1]).unwrap();
        let (files, rejected) = scan(&[dir.clone(), dir.join("нет такой")]);
        assert!(files.is_empty());
        assert_eq!(rejected.len(), 2, "{rejected:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn no_game_status_without_files() {
        let st = status_for(None);
        assert_eq!((st.level, st.serial, st.save_verified), ("no-game", None, false));
    }
}
