//! `ens diff <старая выгрузка> <новая выгрузка> -o <папка>`: diff.json и diff.md.
//! Папки только читаются.
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use ens_pipeline::diff;

#[derive(clap::Args)]
pub struct Args {
    /// Старая папка выгрузки (<Тип>/<guid>_<хеш>_<часть>.json)
    pub old: PathBuf,
    /// Новая папка выгрузки
    pub new: PathBuf,
    /// Папка результата: diff.json и diff.md
    #[arg(short = 'o', long = "out")]
    pub out: PathBuf,
    /// Число потоков (по умолчанию — по числу ядер, не больше 16)
    #[arg(long)]
    pub threads: Option<usize>,
    /// Сколько изменённых ресурсов описать в diff.md подробно
    #[arg(long, default_value_t = 300)]
    pub max_resources: usize,
    /// Строки локализации прошлой сборки (папка <Язык>.json) — тогда в diff.md будут добавленные/убранные/изменённые строки
    #[arg(long = "loca-old", requires = "loca_new")]
    pub loca_old: Option<PathBuf>,
    /// Строки локализации новой сборки
    #[arg(long = "loca-new", requires = "loca_old")]
    pub loca_new: Option<PathBuf>,
    /// Сколько строк каждого вида показывать в diff.md
    #[arg(long = "loca-show", default_value_t = 30)]
    pub loca_show: usize,
}

fn strings_diffs(old: &Path, new: &Path, show: usize) -> Result<Vec<diff::StringsDiff>, String> {
    let mut langs: Vec<String> = std::fs::read_dir(new)
        .map_err(|e| format!("{}: {e}", new.display()))?
        .flatten()
        .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".json").map(str::to_string))
        .collect();
    langs.sort();
    let read = |dir: &Path, l: &str| -> Result<serde_json::Value, String> {
        let p = dir.join(format!("{l}.json"));
        let t = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        serde_json::from_str(&t).map_err(|e| format!("{}: {e}", p.display()))
    };
    let mut out = Vec::new();
    for l in langs {
        if !old.join(format!("{l}.json")).exists() {
            continue;
        }
        out.push(diff::compare_strings(&l, &read(old, &l)?, &read(new, &l)?, show)?);
    }
    Ok(out)
}

pub fn run(a: Args) -> Result<ExitCode, String> {
    let started = Instant::now();
    let threads = a.threads.unwrap_or_else(crate::par::default_threads);
    let d = diff::compare_dirs(&a.old, &a.new, threads)?;
    let strs = match (&a.loca_old, &a.loca_new) {
        (Some(o), Some(n)) => Some(strings_diffs(o, n, a.loca_show)?),
        _ => None,
    };
    std::fs::create_dir_all(&a.out).map_err(|e| format!("{}: {e}", a.out.display()))?;
    let write = |name: &str, text: String| {
        let p = a.out.join(name);
        std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))
    };
    write("diff.json", d.to_json())?;
    write("diff.md", d.to_markdown(a.max_resources, strs.as_deref()))?;
    println!(
        "{} → {}: файлов {} и {}; добавлено {}, убрано {}, изменено {}; {:.1} с; записано в {}",
        d.a_name,
        d.b_name,
        d.a_count,
        d.b_count,
        d.added.len(),
        d.removed.len(),
        d.changed.len(),
        started.elapsed().as_secs_f64(),
        a.out.display()
    );
    Ok(ExitCode::SUCCESS)
}
