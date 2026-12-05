// Поиск установок Steam (без реестра): сейвы, манифест игры, бэкап трейнера.
use std::path::{Path, PathBuf};

/// Где может стоять Steam: переменные `STEAM_PATH`/`STEAM_DIR`, Program Files из окружения, привычные
/// пути на дисках C–G. Только существующие папки, без повторов. `env` внедряется ради тестов;
/// реестр не читаем (нет нужной зависимости).
pub fn steam_roots_with(env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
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
