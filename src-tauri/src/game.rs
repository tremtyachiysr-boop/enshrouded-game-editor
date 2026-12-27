// Проверка: запущена ли игра. Пока она работает, сейв нельзя ни открывать, ни писать.
// Плюс номер версии установленной игры из заголовка enshrouded.kfc (только чтение) — для сверки актуальности данных редактора.
use std::fs;
use std::path::{Path, PathBuf};

use crate::steam::steam_roots;

const APP_ID: &str = "1203620";

/// Запущен ли процесс с одним из имён: снимок списка процессов (только имена; процессы не открываются).
/// Снимок не получен — ошибка (`game-check-failed|…`): записи это не разрешает.
fn running_checked(names: &[&'static str]) -> Result<bool, String> {
    running_which(names).map(|n| n.is_some())
}

/// Какой из процессов `names` запущен (первый по списку); `None` — ни один.
fn running_which(names: &[&'static str]) -> Result<Option<&'static str>, String> {
    #[cfg(windows)]
    {
        for &n in names {
            let pids = ens_live::live::process::find_pids(n).map_err(|e| format!("game-check-failed|{n}: {e:?}"))?;
            if !pids.is_empty() {
                return Ok(Some(n));
            }
        }
        Ok(None)
    }
    #[cfg(not(windows))]
    {
        let _ = names;
        Ok(None)
    }
}

/// Для чтения и подсказок: сбой проверки считается «не запущена» (файл при этом не меняется).
fn any_running(names: &[&'static str]) -> bool {
    running_checked(names).unwrap_or(false)
}

pub fn is_running() -> bool {
    any_running(&GAME)
}

const GAME: [&str; 1] = ["enshrouded.exe"];
const GAME_OR_SERVER: [&str; 2] = ["enshrouded.exe", "enshrouded_server.exe"];

/// Перед записью: игра закрыта (`world` — и выделенный сервер: он держит мир и перезапишет его). Запущена —
/// `game-running|<имя процесса>` (`enshrouded.exe` или `enshrouded_server.exe`); проверить не вышло —
/// `game-check-failed|…`: без проверки сейв не пишется. Ту же проверку до записи даёт команда [`save_check`].
pub fn ensure_closed(world: bool) -> Result<(), String> {
    closed_or_err(running_which(if world { &GAME_OR_SERVER } else { &GAME }))
}

fn closed_or_err(state: Result<Option<&str>, String>) -> Result<(), String> {
    match state? {
        Some(name) => Err(format!("game-running|{name}")),
        None => Ok(()),
    }
}

/// Можно ли сейчас записать сейв: ровно та проверка, что делает сама запись ([`ensure_closed`]).
/// `world` — запись затронет и файл мира (тогда мешает и выделенный сервер). Для кнопки «Сохранить»:
/// `Ok` — можно; ошибка — тот же код, что вернула бы запись.
#[tauri::command(async)]
pub fn save_check(world: bool) -> Result<(), String> {
    ensure_closed(world)
}

#[tauri::command(async)]
pub fn game_running() -> bool {
    is_running()
}

/// Значение ключа `"key"  "value"` из текста VDF/ACF (первое вхождение).
pub(crate) fn vdf_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    text.lines().find_map(|l| {
        let rest = l.trim().strip_prefix(needle.as_str())?;
        let v = rest.trim();
        v.strip_prefix('"')?.strip_suffix('"')
    })
}

/// Папки steamapps: основная и библиотеки из libraryfolders.vdf.
fn steamapps_dirs() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for root in steam_roots() {
        let main = root.join("steamapps");
        if !out.contains(&main) {
            out.push(main.clone());
        }
        let Ok(text) = fs::read_to_string(main.join("libraryfolders.vdf")) else { continue };
        for l in text.lines() {
            let t = l.trim();
            if let Some(rest) = t.strip_prefix("\"path\"") {
                let p = rest.trim().trim_matches('"').replace("\\\\", "\\");
                let dir = Path::new(&p).join("steamapps");
                if !out.contains(&dir) {
                    out.push(dir);
                }
            }
        }
    }
    out
}

/// Папки установленной игры (по appmanifest в библиотеках Steam), где есть `enshrouded.kfc`.
fn game_dirs() -> Vec<PathBuf> {
    steamapps_dirs()
        .into_iter()
        .filter_map(|d| {
            let text = fs::read_to_string(d.join(format!("appmanifest_{APP_ID}.acf"))).ok()?;
            Some(d.join("common").join(vdf_value(&text, "installdir")?))
        })
        .filter(|dir| dir.join("enshrouded.kfc").is_file())
        .collect()
}

/// Первая найденная папка игры (для выгрузки картинок в публичной сборке).
#[allow(dead_code)] // нужна только публичной сборке
pub fn game_dir() -> Option<PathBuf> {
    game_dirs().into_iter().next()
}

/// Номер версии игры, как в главном меню («Версия сборки: 1287369»): число в начале строки
/// `1287369|^/game38/branches/…|дата` в заголовке `enshrouded.kfc` (читаем первые 4 КБ).
/// Папка игры — `installdir` из appmanifest_1203620.acf. None — игра не найдена или формат другой.
#[tauri::command]
pub fn game_build() -> Option<u64> {
    game_dirs().into_iter().find_map(|dir| {
        let mut head = vec![0u8; 4096];
        let n = std::io::Read::read(&mut fs::File::open(dir.join("enshrouded.kfc")).ok()?, &mut head).ok()?;
        kfc_version(&head[..n])
    })
}

/// Число перед `|^/` в заголовке kfc.
pub(crate) fn kfc_version(head: &[u8]) -> Option<u64> {
    let at = head.windows(3).position(|w| w == b"|^/")?;
    let start = head[..at].iter().rposition(|b| !b.is_ascii_digit()).map_or(0, |i| i + 1);
    std::str::from_utf8(&head[start..at]).ok()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::{kfc_version, vdf_value};

    #[test]
    fn reads_kfc_version() {
        let head = b"KFC4\0:\0\0\01287369|^/game38/branches/release_1.0|2026-11-04T11:17:54Z\0";
        assert_eq!(kfc_version(head), Some(1287369));
        assert_eq!(kfc_version(b"no version"), None);
    }

    #[test]
    fn reads_buildid() {
        let acf = "\"AppState\"\n{\n\t\"appid\"\t\t\"1203620\"\n\t\"buildid\"\t\t\"26430625\"\n}";
        assert_eq!(vdf_value(acf, "buildid"), Some("26430625"));
        assert_eq!(vdf_value(acf, "missing"), None);
    }
}

#[cfg(test)]
mod closed_tests {
    use super::*;

    /// С10: сбой проверки «запущена ли игра» запись не разрешает.
    #[test]
    fn failed_check_refuses_write() {
        assert_eq!(closed_or_err(Ok(None)), Ok(()));
        assert_eq!(closed_or_err(Ok(Some("enshrouded.exe"))).unwrap_err(), "game-running|enshrouded.exe");
        // сервер мешает записи мира тем же кодом, в подробностях — его имя
        assert_eq!(closed_or_err(Ok(Some("enshrouded_server.exe"))).unwrap_err(), "game-running|enshrouded_server.exe");
        assert!(closed_or_err(Err("game-check-failed|x".into())).unwrap_err().starts_with("game-check-failed|"));
        // на этой машине снимок процессов получается
        assert!(running_checked(&GAME).is_ok());
        // кнопка и запись проверяют одно и то же
        assert_eq!(save_check(true).is_ok(), ensure_closed(true).is_ok());
        assert_eq!(save_check(false).is_ok(), ensure_closed(false).is_ok());
    }
}
