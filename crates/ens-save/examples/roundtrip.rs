//! Сверка папки сохранений: `cargo run -p ens-save --example roundtrip -- <папка>`.
//! Файлы только читаются. Код возврата 0 — все файлы совпали байт в байт.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(dir) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("использование: roundtrip <папка с файлами *.ksd>");
        return ExitCode::from(2);
    };
    match ens_save::check::roundtrip_dir(&dir) {
        Ok(report) => {
            print!("{report}");
            if report.all_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(e) => {
            eprintln!("{}: {e}", dir.display());
            ExitCode::from(2)
        }
    }
}
