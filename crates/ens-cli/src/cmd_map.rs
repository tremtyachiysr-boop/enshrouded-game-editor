//! `ens map-layers <игра> -o <папка>`: слои карты прямо из файлов игры. Игра только читается.
use std::path::PathBuf;
use std::process::ExitCode;

use ens_pipeline::map_layers;

#[derive(clap::Args)]
pub struct Args {
    /// Папка игры (где лежат enshrouded.exe и enshrouded.kfc)
    pub game: PathBuf,
    /// Папка результата (раскладка как у данные-игры/ассеты-карта)
    #[arg(short = 'o', long = "out")]
    pub out: PathBuf,
    /// Число потоков (по умолчанию — по числу ядер, не больше 16)
    #[arg(long)]
    pub threads: Option<usize>,
}

pub fn run(a: Args) -> Result<ExitCode, String> {
    let g = crate::assets_cmd::open(&a.game)?;
    let threads = a.threads.unwrap_or_else(crate::par::default_threads);
    let r = map_layers::build(&g.archive, &g.reg, &a.out, threads, &|s| eprintln!("  готово: {s}"))?;
    println!(
        "слои карты записаны в {}: файлов {} (значков {}, плиток высот {}, текстур земли {}, чанков воды {}); {:.1} с",
        a.out.display(),
        r.files,
        r.icons,
        r.detail_tiles,
        r.materials,
        r.water_chunks,
        r.seconds
    );
    Ok(ExitCode::SUCCESS)
}
