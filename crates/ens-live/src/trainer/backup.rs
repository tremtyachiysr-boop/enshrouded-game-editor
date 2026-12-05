// Бэкап сейвов перед первым включением записи за сеанс:
// копия всех папок сейвов (Steam `userdata/*/1203620/remote` и локальная `Saved Games/.../default`)
// в `<корень бэкапов>/trainer/<время>/…`, затем каждая копия сверяется с исходником (размер + SHA-256).
// Исходные папки только читаются. Хранятся последние KEEP бэкапов трейнера.
use std::fs;
use std::path::{Path, PathBuf};

use crate::live::pe::sha256_hex;

pub const KEEP: usize = 10;

/// Где может лежать установка Steam (с `userdata`): переменная `STEAM_PATH`, Program Files из
/// окружения, привычные пути на дисках C–G. Только существующие папки `userdata`, без повторов.
/// `env` внедряется ради тестов; реестр не читаем (нет нужной зависимости).
pub fn steam_userdata_dirs(env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    crate::steam::steam_roots_with(env).into_iter().map(|r| r.join("userdata")).filter(|u| u.is_dir()).collect()
}

/// Папки сейвов: (имя в бэкапе, путь).
pub fn save_dirs() -> Vec<(String, PathBuf)> {
    save_dirs_in(&steam_userdata_dirs(&|k| std::env::var(k).ok()), dirs::home_dir().as_deref())
}

/// То же с внедрёнными папками `userdata` и домашней папкой (для тестов).
pub fn save_dirs_in(userdata: &[PathBuf], home: Option<&Path>) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for ud in userdata {
        let Ok(rd) = fs::read_dir(ud) else { continue };
        for u in rd.flatten() {
            let remote = u.path().join("1203620").join("remote");
            if remote.is_dir() {
                out.push((format!("steam-{}", u.file_name().to_string_lossy()), remote));
            }
        }
    }
    if let Some(home) = home {
        let local = home.join("Saved Games").join("keen games").join("Enshrouded").join("default");
        if local.is_dir() {
            out.push(("local".into(), local));
        }
    }
    out
}

/// Скопировать файл и сверить копию с исходником: размер и SHA-256 (оба читаются заново).
fn copy_verified(from: &Path, to: &Path) -> Result<(), String> {
    let bytes = fs::read(from).map_err(|e| format!("не прочитать {}: {e}", from.display()))?;
    fs::write(to, &bytes).map_err(|e| format!("не записать бэкап: {e}"))?;
    let copy = fs::read(to).map_err(|e| format!("бэкап не читается: {e}"))?;
    let again = fs::read(from).map_err(|e| format!("не перечитать {}: {e}", from.display()))?;
    if copy.len() != again.len() || sha256_hex(&copy) != sha256_hex(&again) {
        return Err(format!("бэкап {} не совпал с оригиналом", to.display()));
    }
    Ok(())
}

/// Скопировать файлы `sources` (только верхний уровень папок) в `root/trainer/<stamp>` и сверить.
/// Возвращает папку бэкапа и число файлов. Ошибка — бэкапа нет, запись не включается.
pub fn backup_saves(root: &Path, stamp: &str, sources: &[(String, PathBuf)]) -> Result<(PathBuf, usize), String> {
    if sources.is_empty() {
        return Err("папки сейвов не найдены (Steam userdata и Saved Games; можно задать STEAM_PATH)".into());
    }
    let base = root.join("trainer");
    let dir = base.join(stamp);
    if dir.exists() {
        return Err("бэкап с этим временем уже есть".into());
    }
    // Пишем в `<stamp>.partial`, готовую папку переименовываем: неполный бэкап не выдаём за целый
    // и не учитываем в ротации; при ошибке он удаляется.
    let partial = base.join(format!("{stamp}.partial"));
    let _ = fs::remove_dir_all(&partial);
    let copy_all = || -> Result<usize, String> {
        let mut count = 0;
        for (name, src) in sources {
            let to = partial.join(name);
            fs::create_dir_all(&to).map_err(|e| format!("не создать папку бэкапа: {e}"))?;
            let rd = fs::read_dir(src).map_err(|e| format!("не прочитать папку сейвов: {e}"))?;
            for e in rd.flatten() {
                let p = e.path();
                if !p.is_file() {
                    continue;
                }
                copy_verified(&p, &to.join(e.file_name()))?;
                count += 1;
            }
        }
        if count == 0 {
            return Err("в папках сейвов нет файлов".into());
        }
        fs::rename(&partial, &dir).map_err(|e| format!("не завершить бэкап: {e}"))?;
        Ok(count)
    };
    let count = copy_all().inspect_err(|_| {
        let _ = fs::remove_dir_all(&partial);
    })?;
    rotate(&base);
    Ok((dir, count))
}

/// Оставить последние KEEP папок (имена — время, сортируются как строки).
fn rotate(base: &Path) {
    let Ok(rd) = fs::read_dir(base) else { return };
    let mut names: Vec<_> = rd
        .flatten()
        .filter(|e| e.path().is_dir() && !e.file_name().to_string_lossy().ends_with(".partial"))
        .map(|e| e.file_name())
        .collect();
    names.sort();
    if names.len() > KEEP {
        for old in &names[..names.len() - KEEP] {
            let _ = fs::remove_dir_all(base.join(old));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("enshrouded-trainer-backup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn copies_and_verifies_all_files() {
        let d = tmp("ok");
        let src = d.join("remote");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("character0.ksd"), b"char").unwrap();
        fs::write(src.join("world0.ksd"), b"world").unwrap();
        fs::write(src.join("sub/skip.txt"), b"x").unwrap();
        let (dir, n) = backup_saves(&d.join("root"), "2026-11-29_18-00-00", &[("steam-1".into(), src.clone())]).unwrap();
        assert_eq!(n, 2);
        assert_eq!(fs::read(dir.join("steam-1/world0.ksd")).unwrap(), b"world");
        assert_eq!(fs::read(src.join("world0.ksd")).unwrap(), b"world", "оригинал не тронут");
        // Тот же момент второй раз — отказ, ничего не перезаписываем.
        assert!(backup_saves(&d.join("root"), "2026-11-29_18-00-00", &[("steam-1".into(), src)]).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn empty_or_missing_is_error_and_rotation_keeps_last() {
        let d = tmp("rot");
        assert!(backup_saves(&d, "s", &[]).is_err());
        let empty = d.join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert!(backup_saves(&d.join("r0"), "s", &[("local".into(), empty.clone())]).is_err());
        assert!(fs::read_dir(d.join("r0/trainer")).unwrap().next().is_none(), "неполный бэкап удалён");
        let src = d.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("a.ksd"), b"a").unwrap();
        let root = d.join("root");
        for i in 0..KEEP + 3 {
            backup_saves(&root, &format!("2026-11-29_18-00-{i:02}"), &[("local".into(), src.clone())]).unwrap();
        }
        let left: Vec<_> = fs::read_dir(root.join("trainer")).unwrap().flatten().collect();
        assert_eq!(left.len(), KEEP);
        assert!(!root.join("trainer/2026-11-29_18-00-00").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn copy_verification_catches_mismatch() {
        let d = tmp("verify");
        fs::write(d.join("a.ksd"), b"data").unwrap();
        copy_verified(&d.join("a.ksd"), &d.join("b.ksd")).unwrap();
        assert_eq!(fs::read(d.join("b.ksd")).unwrap(), b"data");
        // Цель — папка: запись не удаётся — ошибка, а не молчаливый успех.
        fs::create_dir_all(d.join("dir")).unwrap();
        assert!(copy_verified(&d.join("a.ksd"), &d.join("dir")).is_err());
        // Нет исходника — ошибка.
        assert!(copy_verified(&d.join("none"), &d.join("c")).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn steam_dirs_from_env_and_injected_lookup() {
        let d = tmp("steam");
        let ud = d.join("MySteam").join("userdata");
        fs::create_dir_all(ud.join("42").join("1203620").join("remote")).unwrap();
        fs::create_dir_all(ud.join("43")).unwrap(); // без игры — пропускается
        let steam = d.join("MySteam").to_string_lossy().to_string();
        let env = |k: &str| (k == "STEAM_PATH").then(|| steam.clone());
        let found = steam_userdata_dirs(&env);
        assert_eq!(found.iter().filter(|p| **p == ud).count(), 1, "путь из окружения найден один раз");
        let dirs = save_dirs_in(std::slice::from_ref(&ud), None);
        assert_eq!(dirs.len(), 1);
        assert_eq!(dirs[0].0, "steam-42");
        // Ни Steam, ни локальной папки — пусто, и бэкап даёт понятную ошибку.
        assert!(save_dirs_in(&[], None).is_empty());
        let err = backup_saves(&d, "s", &[]).unwrap_err();
        assert!(err.contains("не найдены"));
        let _ = fs::remove_dir_all(&d);
    }
}
