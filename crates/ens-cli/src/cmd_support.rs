//! `ens support …`: файлы поддержки версии игры.
//! - `keygen` — пара ключей (закрытые — в `%USERPROFILE%\.ens-keys`, не в проекте; открытые печатаются
//!   для `crates/ens-support/keys/support-pub.json`);
//! - `make` — черновик JSON под установленную игру; `sign` — подписать; `verify` — проверить вшитыми ключами.
//! Файлы игры только читаются.
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ens_pipeline::steam;
use ens_support::format::{self, sign};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[derive(clap::Subcommand)]
pub enum SupportCommand {
    /// Создать основной и запасной ключи (не перезаписывает существующие)
    Keygen {
        /// Папка ключей (по умолчанию %USERPROFILE%\.ens-keys)
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Черновик файла поддержки (JSON) для установленной игры
    Make {
        /// Папка игры (enshrouded.exe, enshrouded.kfc)
        game: PathBuf,
        /// Номер файла (только растёт)
        #[arg(long)]
        serial: u64,
        /// Профиль трейнера (crates/ens-live/profiles/<сборка>.json); без него — только выключатели
        #[arg(long)]
        profile: Option<PathBuf>,
        /// Выключенные функции через запятую (teleport,stacks,…)
        #[arg(long, value_delimiter = ',')]
        off: Vec<String>,
        /// Сейвы проверены в игре на этой версии
        #[arg(long)]
        save_verified: bool,
        #[arg(long)]
        message_ru: Option<String>,
        #[arg(long)]
        message_en: Option<String>,
        /// Отозвать прежние номера (через запятую)
        #[arg(long, value_delimiter = ',')]
        revoke: Vec<u64>,
        /// Дата ГГГГ-ММ-ДД
        #[arg(long)]
        issued: String,
        #[arg(short = 'o', long = "out")]
        out: PathBuf,
    },
    /// Подписать черновик: <сборка>.json → <сборка>.ens-support
    Sign {
        draft: PathBuf,
        /// Закрытый ключ (по умолчанию %USERPROFILE%\.ens-keys\support.key)
        #[arg(long)]
        key: Option<PathBuf>,
        #[arg(short = 'o', long = "out")]
        out: PathBuf,
    },
    /// Проверить файл ключами программы (и, если указана игра, привязку к её exe)
    Verify {
        file: PathBuf,
        #[arg(long)]
        game: Option<PathBuf>,
    },
}

fn key_dir(dir: Option<PathBuf>) -> Result<PathBuf, String> {
    match dir {
        Some(d) => Ok(d),
        None => std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".ens-keys")).ok_or("нет USERPROFILE".into()),
    }
}

fn read(p: &Path) -> Result<String, String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

fn exe_bytes(game: &Path) -> Result<Vec<u8>, String> {
    let exe = game.join("enshrouded.exe");
    std::fs::read(&exe).map_err(|e| format!("{}: {e}", exe.display()))
}

fn sha_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// То, что проверит программа у пользователя: выключатели — известные функции трейнера; профиль сходится
/// с кодом exe игры (иначе программа его не применит).
fn check_for_game(f: &ens_support::SupportFile, exe: &[u8]) -> Result<(), String> {
    if let Some(bad) = f.trainer.off.iter().find(|id| !ens_live::trainer::control::ALL_HOLDS.contains(&id.as_str())) {
        return Err(format!("trainer.off: неизвестная функция «{bad}»"));
    }
    let sha = sha_of(exe);
    if sha != f.game.exe_sha256 {
        return Err("файл для другой версии игры (exe не совпадает)".into());
    }
    if let Some(p) = &f.trainer.profile {
        ens_live::live::game_link::support_profile(&p.to_string(), &sha, exe, f.serial)
            .map_err(|e| format!("профиль не сходится с кодом игры: {e}"))?;
    }
    Ok(())
}

pub fn run(c: SupportCommand) -> Result<ExitCode, String> {
    match c {
        SupportCommand::Keygen { dir } => {
            let dir = key_dir(dir)?;
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let mut public = serde_json::Map::new();
            for (name, file) in [("primary", "support.key"), ("backup", "support-backup.key")] {
                let path = dir.join(file);
                let key = if path.exists() {
                    sign::key_from_text(&read(&path)?)?
                } else {
                    let k = sign::new_key()?;
                    std::fs::write(&path, sign::key_to_text(&k)).map_err(|e| e.to_string())?;
                    eprintln!("создан {}", path.display());
                    k
                };
                public.insert(name.into(), Value::String(format::key_to_b64(&key.verifying_key())));
            }
            println!("{}", serde_json::to_string_pretty(&Value::Object(public)).unwrap_or_default());
            eprintln!("Запасной ключ ({}) перенесите на отдельный носитель.", dir.join("support-backup.key").display());
        }
        SupportCommand::Make { game, serial, profile, off, save_verified, message_ru, message_en, revoke, issued, out } => {
            let profile: Value = match &profile {
                Some(p) => serde_json::from_str(&read(p)?).map_err(|e| format!("{}: {e}", p.display()))?,
                None => Value::Null,
            };
            let message = match (&message_ru, &message_en) {
                (None, None) => Value::Null,
                _ => json!({"ru": message_ru.unwrap_or_default(), "en": message_en.unwrap_or_default()}),
            };
            let exe = exe_bytes(&game)?;
            let doc = json!({
                "schema": ens_support::schema::SCHEMA,
                "serial": serial,
                "issued": issued,
                "game": {"steamBuild": steam::steam_build(&game)?, "internalBuild": steam::internal_build(&game)?, "exeSha256": sha_of(&exe)},
                "trainer": {"profile": profile, "off": off},
                "save": {"verified": save_verified},
                "message": message,
                "revoked": revoke,
            });
            let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
            check_for_game(&ens_support::SupportFile::parse(&text)?, &exe)?;
            std::fs::write(&out, text + "\n").map_err(|e| e.to_string())?;
            println!("черновик: {}", out.display());
        }
        SupportCommand::Sign { draft, key, out } => {
            let key_path = match key {
                Some(k) => k,
                None => key_dir(None)?.join("support.key"),
            };
            let key = sign::key_from_text(&read(&key_path)?)?;
            let text = sign::sign(&read(&draft)?, &key)?;
            // Подписанный файл обязан приниматься программой (ключ — один из вшитых).
            ens_support::verify(&text).map_err(|e| format!("подписано, но программа файл не примет: {e}"))?;
            std::fs::write(&out, text).map_err(|e| e.to_string())?;
            println!("подписано: {}", out.display());
        }
        SupportCommand::Verify { file, game } => {
            let f = ens_support::verify(&read(&file)?)?;
            println!("подпись и схема верны: № {}, сборка {}, от {}", f.serial, f.game.steam_build, f.issued);
            if let Some(g) = game {
                check_for_game(&f, &exe_bytes(&g)?)?;
                println!("exe игры совпадает, профиль сходится с кодом игры");
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}
