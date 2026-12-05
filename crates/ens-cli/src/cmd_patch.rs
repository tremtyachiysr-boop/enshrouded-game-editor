//! `ens patch <игра>`: новый патч одной командой. План шагов — `ens_pipeline::patch`; здесь он
//! только исполняется: шаг за шагом, с пропуском уже собранного и отчётом `patch-report.md`.
//! Файлы игры только читаются.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

use ens_pipeline::patch::{self, Kind, Layout, Options, Outcome};

#[derive(clap::Args)]
pub struct Args {
    /// Папка игры (где лежат enshrouded.exe и enshrouded.kfc)
    game: PathBuf,
    /// Рабочая папка сборки (по умолчанию — данные-игры/ens-build<N> рядом с editor/)
    #[arg(long)]
    work: Option<PathBuf>,
    /// Папка проекта editor/ (по умолчанию — ищется вверх от текущей папки и от самой ens)
    #[arg(long)]
    editor: Option<PathBuf>,
    /// Прошлая выгрузка для отчёта отличий (по умолчанию — самая новая сборка меньше текущей)
    #[arg(long)]
    prev: Option<PathBuf>,
    /// Без отчёта отличий
    #[arg(long)]
    no_diff: bool,
    /// Пересобрать выгрузку, ассеты и слои карты, даже если они уже есть
    #[arg(long)]
    force: bool,
    /// Не собирать плитки карты (самый долгий шаг)
    #[arg(long)]
    skip_tiles: bool,
    /// Только напечатать план
    #[arg(long)]
    dry_run: bool,
    /// Число потоков для шагов ens
    #[arg(long)]
    threads: Option<usize>,
}

/// Папка `editor/`: в ней есть scripts/build-data.ts и crates/.
fn is_editor(dir: &Path) -> bool {
    dir.join("scripts").join("build-data.ts").is_file() && dir.join("crates").is_dir()
}

fn find_editor(explicit: Option<PathBuf>) -> Result<PathBuf, String> {
    if let Some(dir) = explicit {
        return if is_editor(&dir) { Ok(dir) } else { Err(format!("{} — не папка editor/", dir.display())) };
    }
    let starts = [std::env::current_dir().ok(), std::env::current_exe().ok()];
    for start in starts.into_iter().flatten() {
        for dir in start.ancestors() {
            if is_editor(dir) {
                return Ok(dir.to_path_buf());
            }
            let nested = dir.join("editor");
            if is_editor(&nested) {
                return Ok(nested);
            }
        }
    }
    Err("не нашёл папку editor/ (укажите --editor)".into())
}

fn find_node() -> PathBuf {
    let exe = if cfg!(windows) { "node.exe" } else { "node" };
    std::env::var_os("PATH")
        .and_then(|paths| std::env::split_paths(&paths).map(|p| p.join(exe)).find(|p| p.is_file()))
        .unwrap_or_else(|| PathBuf::from(exe))
}

fn print_step(step: &patch::Step) {
    let args: Vec<String> = step.args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    println!("  [{}] {} — {} {}", step.id, step.title, step.program.display(), args.join(" "));
}

fn run_step(step: &patch::Step) -> Result<(), String> {
    let status = Command::new(&step.program)
        .args(&step.args)
        .envs(step.env.iter().map(|(k, v)| (k, v)))
        .current_dir(&step.cwd)
        .status()
        .map_err(|e| format!("не запустился {}: {e}", step.program.display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("код {}", status.code().map_or("—".into(), |c| c.to_string())))
    }
}

pub fn run(a: Args) -> Result<ExitCode, String> {
    if !a.game.join("enshrouded.kfc").is_file() {
        return Err(format!("{}: нет enshrouded.kfc — это не папка игры", a.game.display()));
    }
    let editor = find_editor(a.editor)?;
    let data_dir = editor.parent().ok_or("у папки editor/ нет родителя")?.join("данные-игры");
    let build = ens_pipeline::steam::steam_build(&a.game).map_err(|e| e.to_string())?;
    let work = a.work.unwrap_or_else(|| data_dir.join(format!("ens-build{build}")));
    let prev_dump = if a.no_diff { None } else { a.prev.or_else(|| patch::find_prev_dump(&data_dir, build)) };
    let prev_loca = prev_dump.as_deref().and_then(patch::find_prev_loca);
    let layout = Layout {
        game: a.game,
        editor,
        work,
        build,
        prev_dump,
        prev_loca,
        ens: std::env::current_exe().map_err(|e| format!("путь к ens: {e}"))?,
        node: find_node(),
    };
    let options = Options { force: a.force, skip_tiles: a.skip_tiles, threads: a.threads };
    let steps = patch::plan(&layout, &options);

    println!("сборка Steam {build}; рабочая папка {}", layout.work.display());
    if a.dry_run {
        for step in &steps {
            print_step(step);
        }
        return Ok(ExitCode::SUCCESS);
    }
    std::fs::create_dir_all(&layout.work).map_err(|e| format!("{}: {e}", layout.work.display()))?;

    let started = Instant::now();
    let mut results = Vec::with_capacity(steps.len());
    let mut failed = false;
    for step in steps {
        let outcome = if failed {
            Outcome::Failed("не запускался: упал предыдущий шаг".into())
        } else if step.kind == Kind::Cached && !options.force && step.output.as_deref().is_some_and(|d| patch::is_done(d, build)) {
            println!("== {} — уже собрано", step.title);
            Outcome::Skipped
        } else {
            println!("== {}", step.title);
            print_step(&step);
            let t = Instant::now();
            match run_step(&step) {
                Ok(()) => {
                    if let (Kind::Cached, Some(dir)) = (step.kind, &step.output) {
                        patch::mark_done(dir, build).map_err(|e| format!("{}: {e}", dir.display()))?;
                    }
                    Outcome::Done(t.elapsed())
                }
                Err(e) => {
                    failed = true;
                    eprintln!("шаг {} не удался: {e}", step.id);
                    Outcome::Failed(e)
                }
            }
        };
        results.push((step, outcome));
    }
    let report = patch::report(&layout, &results);
    let path = layout.work.join("patch-report.md");
    std::fs::write(&path, report).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("{} за {:.0} с; отчёт {}", if failed { "ОШИБКА" } else { "готово" }, started.elapsed().as_secs_f64(), path.display());
    Ok(if failed { ExitCode::from(2) } else { ExitCode::SUCCESS })
}
