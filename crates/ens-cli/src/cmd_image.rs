//! `ens image <jobs.json>`: пакет заданий картинок (PNG или сырые пиксели → WebP/PNG, с
//! вписыванием в квадрат). Формат файла заданий — в `ens_pipeline::images`.
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ens_pipeline::images;

#[derive(clap::Args)]
pub struct Args {
    /// Файл заданий (JSON). Относительные пути в заданиях считаются от его папки.
    jobs: PathBuf,
    /// Число потоков (по умолчанию — по числу ядер, не больше 16).
    #[arg(long)]
    threads: Option<usize>,
}

pub fn run(a: Args) -> Result<ExitCode, String> {
    let text = std::fs::read_to_string(&a.jobs).map_err(|e| format!("{}: {e}", a.jobs.display()))?;
    let jobs = images::parse_jobs(text.trim_start_matches('\u{feff}'))?;
    let base = a.jobs.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let threads = a.threads.unwrap_or_else(crate::par::default_threads);
    let sum = images::run_jobs(&jobs, base, threads);
    for (i, e) in &sum.errors {
        eprintln!("задание {i}: {e}");
    }
    println!("картинок {} из {}, {} байт", sum.done, jobs.len(), sum.bytes);
    Ok(if sum.errors.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}
