// Проверка: запущена ли игра. Пока она работает, сейв нельзя ни открывать, ни писать.
// Плюс номер версии установленной игры из заголовка enshrouded.kfc (только чтение) — для сверки актуальности данных редактора.
use std::fs;
use std::path::{Path, PathBuf};

use crate::steam::steam_roots;

const APP_ID: &str = "1203620";

/// Запущен ли процесс с одним из имён: снимок списка процессов (только имена; процессы не открываются).
fn any_running(names: &[&str]) -> bool {
    #[cfg(windows)]
    {
        names.iter().any(|n| ens_live::live::process::find_pids(n).map(|p| !p.is_empty()).unwrap_or(false))
    }
    #[cfg(not(windows))]
    {
        let _ = names;
        false
    }
}

pub fn is_running() -> bool {
    any_running(&["enshrouded.exe"])
}

/// Игра или выделенный сервер (он держит мир и перезапишет его): перед записью файла мира.
pub fn world_busy() -> bool {
    any_running(&["enshrouded.exe", "enshrouded_server.exe"])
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
