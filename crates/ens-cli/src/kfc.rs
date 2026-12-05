//! Команды `ens kfc`: сведения об архиве и список ресурсов.
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Subcommand;
use ens_kfc::Archive;

use crate::kfc_verify;

#[derive(Subcommand)]
pub enum KfcCommand {
    /// Сборка игры, счётчики таблиц, число файлов .dat
    Info {
        /// Папка игры (где лежит enshrouded.kfc)
        game: PathBuf,
    },
    /// Список ресурсов: GUID, хеш типа, часть, размер
    List {
        /// Папка игры
        game: PathBuf,
        /// Только ресурсы с этим хешем типа (hex, например b5ce8765)
        #[arg(long = "type", value_name = "HEX")]
        type_hash: Option<String>,
        /// Вывод в JSON
        #[arg(long)]
        json: bool,
    },
    /// Сверка состава, распаковки и таблиц с эталонной выгрузкой (проверки С1–С6)
    Verify {
        /// Папка игры
        game: PathBuf,
        /// Папка эталонной выгрузки (<тип>/<guid>_<хеш>_<часть>.json)
        #[arg(long)]
        against: PathBuf,
        /// Файл описаний типов reflection_data.json (нужен для С3 и С4)
        #[arg(long)]
        reflection: Option<PathBuf>,
        /// Папка отчёта: сводка.md и расхождения.jsonl
        #[arg(short = 'o', long = "out")]
        out: Option<PathBuf>,
    },
}

pub fn run(command: KfcCommand) -> ExitCode {
    let result = match command {
        KfcCommand::Info { game } => info(&game),
        KfcCommand::List { game, type_hash, json } => list(&game, type_hash.as_deref(), json),
        KfcCommand::Verify { game, against, reflection, out } => {
            kfc_verify::run(&game, &against, reflection.as_deref(), out.as_deref())
        }
    };
    match result {
        Ok(code) => code,
        Err(text) => {
            eprintln!("ошибка: {text}");
            ExitCode::from(1)
        }
    }
}

pub fn open(game: &std::path::Path) -> Result<Archive, String> {
    Archive::open(game).map_err(|e| e.to_string())
}

fn info(game: &std::path::Path) -> Result<ExitCode, String> {
    let a = open(game)?;
    let b = a.build();
    println!("Строка версии:  {}", b.raw);
    println!("Сборка:         {} (ветка {}, время {})", b.game_build, b.branch, b.timestamp);
    println!("Ресурсов:       {}", a.resources().count());
    println!("Типов ресурсов: {}", a.resource_types().len());
    let dat_total: u64 = a.dat_files().iter().map(|d| d.size).sum();
    println!(
        "Содержимое:     {} записей в {} файлах .dat ({} байт)",
        a.contents().count(),
        a.dat_files().len(),
        dat_total
    );
    println!(
        "Чанков:         {} (в .kfc_resources {} байт, распаковано {} байт)",
        a.chunks().len(),
        a.resources_file_size(),
        a.stream_size()
    );
    println!("Сводная запись: {:#018x}", a.summary_id());

    let disk = kfc_verify::files_on_disk(&a);
    println!(
        "Файлы на диске: .kfc_resources — {}; .dat — совпало {} из {}",
        if disk.resources_ok { "размер совпадает" } else { "РАЗМЕР НЕ СОВПАДАЕТ" },
        disk.dats_ok,
        a.dat_files().len()
    );
    for p in &disk.problems {
        println!("  {p}");
    }
    if a.warnings().is_empty() {
        println!("Предупреждений: нет");
    } else {
        println!("Предупреждения:");
        for w in a.warnings() {
            println!("  {w}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn list(game: &std::path::Path, type_hash: Option<&str>, json: bool) -> Result<ExitCode, String> {
    let a = open(game)?;
    let filter = match type_hash {
        Some(t) => Some(
            u32::from_str_radix(t.trim_start_matches("0x"), 16)
                .map_err(|_| format!("хеш типа «{t}» — не шестнадцатеричное число"))?,
        ),
        None => None,
    };
    let mut rows: Vec<_> =
        a.resources().filter(|r| filter.is_none_or(|t| r.key.type_hash == t)).collect();
    rows.sort_by_cached_key(|r| (r.key.type_hash, r.key.guid.to_string(), r.key.part));

    // Закрытый получатель вывода (например, `| head`) — не ошибка.
    match print_list(&rows, json) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => Err(e.to_string()),
        _ => Ok(ExitCode::SUCCESS),
    }
}

fn print_list(rows: &[&ens_kfc::ResourceInfo], json: bool) -> std::io::Result<()> {
    let stdout = std::io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    if json {
        writeln!(out, "[")?;
        for (i, r) in rows.iter().enumerate() {
            let line = serde_json::json!({
                "guid": r.key.guid.to_string(),
                "type": format!("{:08x}", r.key.type_hash),
                "part": r.key.part,
                "offset": r.offset,
                "size": r.size,
            });
            let comma = if i + 1 < rows.len() { "," } else { "" };
            writeln!(out, "  {line}{comma}")?;
        }
        writeln!(out, "]")?;
    } else {
        writeln!(out, "guid	тип	часть	размер")?;
        for r in rows {
            writeln!(out, "{}	{:08x}	{}	{}", r.key.guid, r.key.type_hash, r.key.part, r.size)?;
        }
    }
    out.flush()
}
