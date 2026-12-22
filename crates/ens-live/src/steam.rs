// Поиск установок Steam: сейвы, манифест игры, бэкап трейнера. Путь из реестра (куда Steam
// записывает себя сам) плюс переменные окружения и привычные папки.
use std::path::{Path, PathBuf};

/// Где может стоять Steam: путь из реестра, переменные `STEAM_PATH`/`STEAM_DIR`, Program Files из
/// окружения, привычные пути на дисках C–G. Только существующие папки, без повторов. `env`
/// внедряется ради тестов.
pub fn steam_roots_with(env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    steam_roots_from(env, &registry_paths())
}

/// Как [`steam_roots_with`], пути из реестра — `registry` (для тестов).
pub fn steam_roots_from(env: &dyn Fn(&str) -> Option<String>, registry: &[String]) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    // Steam пишет путь с прямыми косыми («c:/program files (x86)/steam»)
    for v in registry.iter().filter(|v| !v.is_empty()) {
        roots.push(PathBuf::from(v.replace('/', "\\")));
    }
    for var in ["STEAM_PATH", "STEAM_DIR"] {
        if let Some(v) = env(var).filter(|v| !v.is_empty()) {
            roots.push(PathBuf::from(v));
        }
    }
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(v) = env(var).filter(|v| !v.is_empty()) {
            roots.push(Path::new(&v).join("Steam"));
        }
    }
    roots.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    for d in ['C', 'D', 'E', 'F', 'G'] {
        roots.push(PathBuf::from(format!(r"{d}:\Steam")));
        roots.push(PathBuf::from(format!(r"{d}:\Program Files (x86)\Steam")));
    }
    let mut out: Vec<PathBuf> = Vec::new();
    for r in roots {
        if r.is_dir() && !out.iter().any(|o| o.to_string_lossy().eq_ignore_ascii_case(&r.to_string_lossy())) {
            out.push(r);
        }
    }
    out
}

/// Найденные установки Steam (см. `steam_roots_with`).
#[allow(dead_code)] // в пробе live_probe не нужна
pub fn steam_roots() -> Vec<PathBuf> {
    steam_roots_with(&|k| std::env::var(k).ok())
}

/// Пути установки Steam из реестра: `HKCU\Software\Valve\Steam` «SteamPath», затем
/// `HKLM\SOFTWARE\WOW6432Node\Valve\Steam` и `HKLM\SOFTWARE\Valve\Steam` «InstallPath».
/// Только чтение; нет ключа — пусто.
pub fn registry_paths() -> Vec<String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        [
            (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
            (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
            (HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
        ]
        .into_iter()
        .filter_map(|(root, key, value)| reg_string(root, key, value))
        .collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Строковое значение реестра (REG_SZ или REG_EXPAND_SZ с раскрытием); нет или не строка — `None`.
#[cfg(windows)]
fn reg_string(root: windows_sys::Win32::System::Registry::HKEY, key: &str, value: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (key, value) = (wide(key), wide(value));
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: строки оканчиваются нулём; размер буфера передан в байтах, функция пишет не больше.
    let rc = unsafe {
        RegGetValueW(root, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size)
    };
    if rc != 0 {
        return None;
    }
    let len = (size as usize / 2).min(buf.len());
    let text = String::from_utf16_lossy(&buf[..len]);
    let text = text.trim_end_matches('\0').trim();
    (!text.is_empty()).then(|| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// С9: Steam не по стандартному пути находится по записи в реестре.
    #[test]
    fn registry_path_is_used_and_normalized() {
        let dir = tempfile::tempdir().unwrap();
        let odd = dir.path().join("Игры").join("Steam");
        std::fs::create_dir_all(&odd).unwrap();
        let forward = odd.to_string_lossy().replace('\\', "/");
        let none = |_: &str| None;
        let roots = steam_roots_from(&none, &[forward.clone(), forward]);
        assert_eq!(roots.iter().filter(|r| **r == odd).count(), 1, "{roots:?}");
        assert!(!steam_roots_from(&none, &[]).contains(&odd));
        // несуществующий путь из реестра не берётся
        assert!(!steam_roots_from(&none, &[dir.path().join("нет").to_string_lossy().into_owned()]).iter().any(|r| r.starts_with(dir.path())));
    }

    #[test]
    fn registry_read_does_not_panic() {
        eprintln!("Steam из реестра: {:?}", registry_paths());
    }
}
