//! `ens profile <игра> --dump <выгрузка> -o <папка profiles>`: профиль трейнера автоподстройкой
//! по enshrouded.exe и таблица стопок из выгрузки. Файлы игры только читаются.
use std::path::PathBuf;
use std::process::ExitCode;

use ens_pipeline::{profile, stacks, steam};
use serde_json::Value;

#[derive(clap::Args)]
pub struct Args {
    /// Папка игры (где лежат enshrouded.exe и enshrouded.kfc)
    pub game: PathBuf,
    /// Папка выгрузки (ItemInfo/*.json) для таблицы стопок; без неё пишется только профиль
    #[arg(long)]
    pub dump: Option<PathBuf>,
    /// Папка профилей (crates/ens-live/profiles): в неё пишутся <N>.json и <N>-stacks.json;
    /// из неё же берётся прошлый профиль как образец оформления
    #[arg(short = 'o', long = "out")]
    pub out: PathBuf,
}

pub fn run(a: Args) -> Result<ExitCode, String> {
    let steam_build = steam::steam_build(&a.game)?;
    let internal = steam::internal_build(&a.game)?;
    let exe_path = a.game.join("enshrouded.exe");
    let exe = std::fs::read(&exe_path).map_err(|e| format!("{}: {e}", exe_path.display()))?;
    std::fs::create_dir_all(&a.out).map_err(|e| format!("{}: {e}", a.out.display()))?;

    // Образец оформления и сравнение — самый новый прошлый профиль (не новее этой сборки).
    let (prev_build, prev_path) = profile::newest_profile(&a.out, (steam_build as u64).saturating_sub(1))?;
    let prev_text = std::fs::read_to_string(&prev_path).map_err(|e| format!("{}: {e}", prev_path.display()))?;
    let text = profile::build_profile(&exe, steam_build, internal, &prev_text)?;

    let path = a.out.join(format!("{steam_build}.json"));
    std::fs::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("профиль сборки {steam_build} (внутренняя {internal}) записан: {}", path.display());

    let new: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let old: Value = serde_json::from_str(&prev_text).map_err(|e| e.to_string())?;
    let diffs = profile::compare(&old, &new);
    println!("отличия от профиля {prev_build}: {}", diffs.len());
    for (k, was, now) in &diffs {
        println!("  {k}: {was} -> {now}");
    }

    if let Some(dump) = &a.dump {
        let table = stacks::collect(dump)?;
        let sp = a.out.join(format!("{steam_build}-stacks.json"));
        std::fs::write(&sp, stacks::to_json(steam_build as u64, &table)).map_err(|e| format!("{}: {e}", sp.display()))?;
        println!("таблица стопок: {} предметов, {}", table.len(), sp.display());
    }
    Ok(ExitCode::SUCCESS)
}
