//! ens: командная строка Enshrouded Game Editor.
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod assets_cmd;
mod assets_verify;
mod cmd_diff;
mod cmd_image;
mod cmd_map;
mod cmd_patch;
mod cmd_profile;
mod cmd_support;
mod kfc;
mod kfc_verify;
use ens_pipeline::par;
mod reflect_cmd;
mod reflect_verify;

#[derive(Parser)]
#[command(name = "ens", version, about = "Enshrouded Game Editor: командная строка")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

/// Команды. Без собственных подкоманд — пока заглушки.
#[derive(Subcommand)]
enum Command {
    /// Архивы игры KFC4: сведения, список ресурсов, сверка с эталоном
    Kfc {
        #[command(subcommand)]
        command: kfc::KfcCommand,
    },
    /// Выгрузка данных рефлексии
    Reflect,
    /// Описания типов игры из enshrouded.exe
    Types {
        #[command(subcommand)]
        command: reflect_cmd::TypesCommand,
    },
    /// Выгрузка ресурсов игры в JSON (та же раскладка папок и имён, что у эталона)
    Dump {
        /// Папка игры (где лежат enshrouded.exe и enshrouded.kfc)
        game: PathBuf,
        /// Папка результата: <Тип>/<guid>_<хеш типа>_<часть>.json
        #[arg(short = 'o', long = "out")]
        out: PathBuf,
        /// Только эти типы: короткое или полное имя либо хеш (8 hex); можно несколько и через запятую
        #[arg(long = "type", value_name = "ТИП")]
        types: Vec<String>,
        /// Число потоков (по умолчанию — по числу ядер, не больше 16)
        #[arg(long)]
        threads: Option<usize>,
        /// Не больше N ресурсов каждого типа (для быстрой пробы)
        #[arg(long)]
        sample: Option<usize>,
    },
    /// Сверка описаний типов и разбора ресурсов с эталоном (по содержимому)
    Verify {
        /// Папка игры
        game: PathBuf,
        /// Папка эталонной выгрузки (<Тип>/<guid>_<хеш>_<часть>.json)
        #[arg(long)]
        against: PathBuf,
        /// Эталонный reflection_data.json для сверки описаний типов
        #[arg(long = "types-against")]
        types_against: Option<PathBuf>,
        /// Папка отчёта: сводка.md и расхождения.jsonl
        #[arg(short = 'o', long = "out")]
        out: Option<PathBuf>,
        /// Только эти типы (как у `ens dump --type`); итог тогда частичный
        #[arg(long = "type", value_name = "ТИП")]
        types: Vec<String>,
        /// Число потоков
        #[arg(long)]
        threads: Option<usize>,
        /// Не больше N ресурсов каждого типа; итог тогда частичный
        #[arg(long)]
        sample: Option<usize>,
    },
    /// Текстуры интерфейса, шрифты и строки из файлов игры; сверка с эталоном
    Assets {
        #[command(subcommand)]
        command: assets_cmd::AssetsCommand,
    },
    /// Операции над сохранениями
    Save {
        #[command(subcommand)]
        command: SaveCommand,
    },
    /// Живое чтение игры
    Live,
    /// Отличия двух выгрузок по содержимому: diff.json и отчёт для людей
    Diff(cmd_diff::Args),
    /// Профиль трейнера автоподстройкой по enshrouded.exe и таблица стопок из выгрузки
    Profile(cmd_profile::Args),
    /// Файлы поддержки версии игры: ключи, черновик, подпись, проверка
    Support {
        #[command(subcommand)]
        command: cmd_support::SupportCommand,
    },
    /// Слои карты из файлов игры (высота, тени, туман, вода, биомы, текстуры земли, значки)
    MapLayers(cmd_map::Args),
    /// Картинки: пакет заданий PNG/сырые пиксели -> WebP (для сборщиков scripts/)
    Image(cmd_image::Args),
    /// Новый патч одной командой: всё, что нужно программе, из папки игры
    Patch(cmd_patch::Args),
}

#[derive(Subcommand)]
enum SaveCommand {
    /// Сверка папки сохранений: каждый *.ksd разбирается и собирается без правок,
    /// результат должен совпасть с исходником байт в байт. Файлы только читаются.
    Roundtrip {
        /// Папка с файлами *.ksd (и их копиями *.ksd.backup-N)
        dir: PathBuf,
    },
}

fn save_roundtrip(dir: &std::path::Path) -> Result<ExitCode, String> {
    let report = ens_save::check::roundtrip_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    print!("{report}");
    Ok(if report.all_ok() { ExitCode::SUCCESS } else { ExitCode::from(2) })
}

/// Печатает ошибку по-русски и превращает результат в код возврата.
fn finish(result: Result<ExitCode, String>) -> ExitCode {
    match result {
        Ok(code) => code,
        Err(text) => {
            eprintln!("ошибка: {text}");
            ExitCode::from(1)
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        None => {
            println!(
                "ens {}: команды kfc, types, dump, verify, assets, save, diff, profile, support, map-layers, image, patch",
                env!("CARGO_PKG_VERSION")
            );
            ExitCode::SUCCESS
        }
        Some(Command::Kfc { command }) => kfc::run(command),
        Some(Command::Types { command }) => finish(match command {
            reflect_cmd::TypesCommand::Extract { game, out } => reflect_cmd::types_extract(&game, &out),
        }),
        Some(Command::Dump { game, out, types, threads, sample }) => {
            finish(reflect_cmd::dump(&game, &out, &types, threads, sample))
        }
        Some(Command::Verify { game, against, types_against, out, types, threads, sample }) => {
            finish(reflect_verify::run(reflect_verify::Args { game, against, types_against, out, types, threads, sample }))
        }
        Some(Command::Assets { command }) => finish(assets_cmd::run(command)),
        Some(Command::Save { command: SaveCommand::Roundtrip { dir } }) => finish(save_roundtrip(&dir)),
        Some(Command::Diff(a)) => finish(cmd_diff::run(a)),
        Some(Command::Profile(a)) => finish(cmd_profile::run(a)),
        Some(Command::Support { command }) => finish(cmd_support::run(command)),
        Some(Command::MapLayers(a)) => finish(cmd_map::run(a)),
        Some(Command::Image(a)) => finish(cmd_image::run(a)),
        Some(Command::Patch(a)) => finish(cmd_patch::run(a)),
        Some(_) => {
            println!("команда ещё не реализована");
            ExitCode::SUCCESS
        }
    }
}
