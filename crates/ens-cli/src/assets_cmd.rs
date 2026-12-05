//! `ens assets …`: текстуры интерфейса, шрифты и строки из файлов игры. Игра только читается.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use clap::Subcommand;
use ens_assets::image::encode_png_rgba8;
use ens_assets::texture::decode_level_rgba8;
use ens_assets::ui::{FontEntry, UiEntry, UiTarget, UiTexture};
use ens_assets::{font, game, ui};

use crate::{assets_verify, par};

#[derive(Subcommand)]
pub enum AssetsCommand {
    /// Текстуры интерфейса: ui/<имя>.png (уровень 0) и manifest.json, раскладка как у эталона
    Ui {
        /// Папка игры (где лежат enshrouded.exe и enshrouded.kfc)
        game: PathBuf,
        /// Папка результата
        #[arg(short = 'o', long = "out")]
        out: PathBuf,
        /// Число потоков (по умолчанию — по числу ядер, не больше 16)
        #[arg(long)]
        threads: Option<usize>,
    },
    /// Шрифты: fonts/<номер>.<otf|ttf>
    Fonts {
        /// Папка игры
        game: PathBuf,
        /// Папка результата
        #[arg(short = 'o', long = "out")]
        out: PathBuf,
    },
    /// Строки локализации: <Язык>.json для каждого языка игры
    Loca {
        /// Папка игры
        game: PathBuf,
        /// Папка результата
        #[arg(short = 'o', long = "out")]
        out: PathBuf,
        /// Только эти языки (например, En_Us); можно несколько и через запятую
        #[arg(long = "lang", value_name = "ЯЗЫК")]
        lang: Vec<String>,
    },
    /// Сверка с эталоном: текстуры попиксельно, шрифты, строки и манифест байт в байт
    Verify {
        /// Папка игры
        game: PathBuf,
        /// Эталон текстур и шрифтов (ui/, fonts/, manifest.json)
        #[arg(long = "against-assets", value_name = "ПАПКА")]
        against_assets: Option<PathBuf>,
        /// Эталон строк (<Язык>.json)
        #[arg(long = "against-loca", value_name = "ПАПКА")]
        against_loca: Option<PathBuf>,
        /// Папка отчёта: сводка.md и расхождения.txt
        #[arg(short = 'o', long = "out")]
        out: Option<PathBuf>,
        /// Число потоков
        #[arg(long)]
        threads: Option<usize>,
    },
}

pub fn run(command: AssetsCommand) -> Result<ExitCode, String> {
    match command {
        AssetsCommand::Ui { game, out, threads } => export_ui(&game, &out, threads),
        AssetsCommand::Fonts { game, out } => export_fonts(&game, &out),
        AssetsCommand::Loca { game, out, lang } => export_loca(&game, &out, &lang),
        AssetsCommand::Verify { game, against_assets, against_loca, out, threads } => {
            assets_verify::run(assets_verify::Args { game, against_assets, against_loca, out, threads })
        }
    }
}

pub use ens_pipeline::dump::{language_json, open, Game};

/// Текстуры интерфейса в порядке манифеста и их раскладка по файлам.
pub fn ui_plan(g: &Game) -> Result<(Vec<UiTexture>, Vec<UiEntry>), String> {
    let textures = game::ui_textures(&g.archive, &g.reg).map_err(|e| e.to_string())?;
    let plan = ui::plan_ui(&textures).map_err(|e| e.to_string())?;
    Ok((textures, plan))
}

/// Записи шрифтов для манифеста, по порядку массива. Содержимое читается, чтобы узнать
/// расширение; `keep` получает запись и байты каждого файла.
pub fn fonts(g: &Game, mut keep: impl FnMut(&FontEntry, Vec<u8>) -> Result<(), String>) -> Result<Vec<FontEntry>, String> {
    let (descriptor, keys) = game::fonts(&g.archive, &g.reg).map_err(|e| e.to_string())?;
    let mut reader = g.archive.reader();
    let mut out = Vec::with_capacity(keys.len());
    for (index, key) in keys.into_iter().enumerate() {
        let bytes = game::read_content(&mut reader, &key).map_err(|e| format!("шрифт {index}: {e}"))?;
        let ext = font::font_extension(&bytes).map_err(|e| format!("шрифт {index}: {e}"))?;
        let entry = FontEntry {
            bytes: bytes.len() as u64,
            descriptor: descriptor.clone(),
            file: format!("fonts/{index}.{ext}"),
            index: index as u32,
        };
        keep(&entry, bytes)?;
        out.push(entry);
    }
    Ok(out)
}

fn make_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("не удалось создать папку {}: {e}", dir.display()))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|e| format!("не удалось записать {}: {e}", path.display()))
}

fn export_ui(game_dir: &Path, out: &Path, threads: Option<usize>) -> Result<ExitCode, String> {
    let started = Instant::now();
    let g = open(game_dir)?;
    let (textures, plan) = ui_plan(&g)?;
    let font_entries = fonts(&g, |_, _| Ok(()))?;
    make_dir(&out.join("ui"))?;

    let jobs: Vec<(&UiTexture, &str)> = textures
        .iter()
        .zip(&plan)
        .filter_map(|(t, e)| match &e.target {
            UiTarget::File(file) => Some((t, file.as_str())),
            UiTarget::Error(_) => None,
        })
        .collect();
    eprintln!("выгрузка {} текстур в {}…", jobs.len(), out.display());
    let states = par::run_items(
        &g.archive,
        &jobs,
        threads.unwrap_or_else(par::default_threads),
        || (0u64, Vec::<String>::new()),
        |(written, errors), reader, (t, file)| {
            let result: Result<(), String> = (|| {
                let content = game::read_content(reader, &t.desc.content).map_err(|e| e.to_string())?;
                let rgba = decode_level_rgba8(&t.desc, &content, 0).map_err(|e| e.to_string())?;
                let png = encode_png_rgba8(&rgba, t.desc.width, t.desc.height).map_err(|e| e.to_string())?;
                write(&out.join(file), &png)
            })();
            match result {
                Ok(()) => *written += 1,
                Err(e) => errors.push(format!("{file}: {e}")),
            }
        },
    );
    let written: u64 = states.iter().map(|s| s.0).sum();
    let errors: Vec<&String> = states.iter().flat_map(|s| &s.1).collect();
    write(&out.join("manifest.json"), &ui::manifest_json(&font_entries, &plan))?;

    println!(
        "текстур в игре: {}; записано PNG: {written}; без файла: {}; ошибок: {}; manifest.json записан; {:.1} с",
        plan.len(),
        plan.len() - jobs.len(),
        errors.len(),
        started.elapsed().as_secs_f64()
    );
    for e in plan.iter() {
        if let UiTarget::Error(why) = &e.target {
            println!("  без файла: {} ({}, {}×{}): {why}", e.name, e.format, e.width, e.height);
        }
    }
    for e in errors.iter().take(20) {
        eprintln!("  {e}");
    }
    Ok(if errors.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(2) })
}

fn export_fonts(game_dir: &Path, out: &Path) -> Result<ExitCode, String> {
    let started = Instant::now();
    let g = open(game_dir)?;
    make_dir(&out.join("fonts"))?;
    let mut total = 0u64;
    let files = fonts(&g, |entry, bytes| {
        total += bytes.len() as u64;
        let name = font::postscript_name(&bytes).unwrap_or_else(|e| format!("имя не прочитано: {e}"));
        println!("  {}: {} байт, {name}", entry.file, bytes.len());
        write(&out.join(&entry.file), &bytes)
    })?;
    println!("шрифтов: {}; байт: {total}; {:.1} с", files.len(), started.elapsed().as_secs_f64());
    Ok(ExitCode::SUCCESS)
}

fn export_loca(game_dir: &Path, out: &Path, only: &[String]) -> Result<ExitCode, String> {
    let started = Instant::now();
    let g = open(game_dir)?;
    let all = game::languages(&g.archive, &g.reg).map_err(|e| e.to_string())?;
    let wanted: Vec<&str> = only.iter().flat_map(|t| t.split(',')).map(str::trim).filter(|t| !t.is_empty()).collect();
    for w in &wanted {
        if !all.iter().any(|(name, _)| name.eq_ignore_ascii_case(w)) {
            let names: Vec<&str> = all.iter().map(|(n, _)| n.as_str()).collect();
            return Err(format!("языка «{w}» в игре нет; есть: {}", names.join(", ")));
        }
    }
    make_dir(out)?;
    let mut reader = g.archive.reader();
    let mut count = 0;
    for (name, key) in &all {
        if !wanted.is_empty() && !wanted.iter().any(|w| name.eq_ignore_ascii_case(w)) {
            continue;
        }
        let (json, strings) = language_json(&mut reader, name, key)?;
        write(&out.join(format!("{name}.json")), &json)?;
        println!("  {name}.json: строк {strings}, байт {}", json.len());
        count += 1;
    }
    println!("языков: {count} из {}; {:.1} с", all.len(), started.elapsed().as_secs_f64());
    Ok(ExitCode::SUCCESS)
}
