//! `ens types extract` и `ens dump`: описания типов из exe и выгрузка ресурсов в JSON.

use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use clap::Subcommand;
use ens_kfc::Archive;
use ens_pipeline::dump;
use ens_reflect::{registry_json, write_json, ResourceParser};

use crate::par;

#[derive(Subcommand)]
pub enum TypesCommand {
    /// Извлечь описания типов из enshrouded.exe (только чтение) в types.json
    Extract {
        /// Папка игры (с enshrouded.exe) или путь к самому exe
        game: PathBuf,
        /// Файл результата
        #[arg(short = 'o', long = "out")]
        out: PathBuf,
    },
}

pub use ens_pipeline::dump::{exe_path, folder_name, load_registry, select, type_filter};

pub fn types_extract(game: &Path, out: &Path) -> Result<ExitCode, String> {
    let started = Instant::now();
    let reg = load_registry(game)?;
    // Строку версии берём из индекса архива, если он рядом.
    let version = if game.is_dir() { Archive::open(game).ok().map(|a| a.build().raw.clone()) } else { None };
    let doc = registry_json(&reg, version.as_deref());
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("не удалось создать папку {}: {e}", dir.display()))?;
    }
    let mut f = File::create(out).map_err(|e| format!("не удалось создать {}: {e}", out.display()))?;
    write_json(&mut f, &doc).map_err(|e| format!("не удалось записать {}: {e}", out.display()))?;
    println!(
        "типов: {}; самопроверка пройдена; записано в {} за {:.1} с",
        reg.len(),
        out.display(),
        started.elapsed().as_secs_f64()
    );
    Ok(ExitCode::SUCCESS)
}

#[derive(Default)]
struct DumpState {
    written: u64,
    bytes_json: u64,
    errors: Vec<String>,
    incomplete: Vec<String>,
}

pub fn dump(
    game: &Path,
    out: &Path,
    types: &[String],
    threads: Option<usize>,
    sample: Option<usize>,
) -> Result<ExitCode, String> {
    let started = Instant::now();
    let reg = load_registry(game)?;
    let archive = Archive::open(game).map_err(|e| e.to_string())?;
    let filter = type_filter(&reg, &archive, types)?;
    let items = select(&archive, &filter, sample);

    // Папки заранее: по одной на тип.
    let mut folders: BTreeMap<u32, String> = BTreeMap::new();
    for r in &items {
        if folders.contains_key(&r.key.type_hash) {
            continue;
        }
        let id = reg.by_hash(r.key.type_hash).ok_or_else(|| format!("тип {:08x} не найден в описаниях", r.key.type_hash))?;
        let dir = folder_name(&reg.get(id).qualified_name).to_string();
        std::fs::create_dir_all(out.join(&dir)).map_err(|e| format!("не удалось создать папку {}: {e}", out.join(&dir).display()))?;
        folders.insert(r.key.type_hash, dir);
    }
    eprintln!("выгрузка {} ресурсов в {}…", items.len(), out.display());
    let reg_ref = &reg;
    let folders_ref = &folders;
    let states = par::run(
        &archive,
        &items,
        threads.unwrap_or_else(par::default_threads),
        || (DumpState::default(), ResourceParser::new(reg_ref)),
        |(st, parser), reader, info| {
            let name = info.key.to_string();
            let result: Result<(), String> = (|| {
                let doc = dump::resource_json(reg_ref, parser, reader, info)?;
                if let Some(why) = doc.incomplete {
                    st.incomplete.push(format!("{name}: {why}"));
                }
                let path = out.join(&folders_ref[&info.key.type_hash]).join(format!("{name}.json"));
                std::fs::write(&path, &doc.json).map_err(|e| format!("{}: {e}", path.display()))?;
                st.bytes_json += doc.json.len() as u64;
                st.written += 1;
                Ok(())
            })();
            if let Err(e) = result {
                st.errors.push(format!("{name}: {e}"));
            }
        },
        |n| eprintln!("  обработано {n}"),
    );
    let mut total = DumpState::default();
    for (s, _) in states {
        total.written += s.written;
        total.bytes_json += s.bytes_json;
        total.errors.extend(s.errors);
        total.incomplete.extend(s.incomplete);
    }
    println!(
        "записано файлов: {} ({:.2} ГиБ) за {:.1} с; ошибок: {}; ресурсов с непрочитанными ненулевыми байтами: {}",
        total.written,
        total.bytes_json as f64 / (1u64 << 30) as f64,
        started.elapsed().as_secs_f64(),
        total.errors.len(),
        total.incomplete.len()
    );
    for e in total.errors.iter().chain(&total.incomplete).take(20) {
        eprintln!("  {e}");
    }
    Ok(if total.errors.is_empty() && total.incomplete.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(2) })
}
