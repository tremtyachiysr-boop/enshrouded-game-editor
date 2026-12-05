//! Содержимое файла поддержки: только числа и строки, каждое поле с границами. Лишнее поле — отказ.
//! Никогда нет кода, адресов в интернете, путей к файлам.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Версии схемы, которые знает программа. Новее — «нужна новая версия программы».
pub const SCHEMA: u32 = 1;
pub const MAX_SERIAL: u64 = 1_000_000_000;
pub const MAX_MESSAGE: usize = 300;
pub const MAX_OFF: usize = 32;
pub const MAX_REVOKED: usize = 1000;

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SupportFile {
    pub schema: u32,
    /// Номер файла, только растёт (общий для всех сборок).
    pub serial: u64,
    /// Дата выпуска `ГГГГ-ММ-ДД`.
    pub issued: String,
    pub game: Game,
    pub trainer: Trainer,
    pub save: Save,
    #[serde(default)]
    pub message: Option<Message>,
    /// Номера отозванных файлов.
    #[serde(default)]
    pub revoked: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Game {
    pub steam_build: u64,
    pub internal_build: u64,
    /// SHA-256 `enshrouded.exe` (строчные hex): файл действует только на этом exe.
    pub exe_sha256: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Trainer {
    /// Профиль трейнера (как `crates/ens-live/profiles/<сборка>.json`) или null — только выключатели.
    #[serde(default)]
    pub profile: Option<Value>,
    /// Выключенные функции (id «держать значение»: `teleport`, `stacks`, …).
    #[serde(default)]
    pub off: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Save {
    /// Сейвы редактора проверены в игре на этой версии.
    pub verified: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    #[serde(default)]
    pub ru: String,
    #[serde(default)]
    pub en: String,
}

impl SupportFile {
    /// Разбор и проверка границ.
    pub fn parse(json: &str) -> Result<SupportFile, String> {
        // Сначала версия схемы: у новой схемы могут быть незнакомые поля — сообщение должно быть понятным.
        let v: Value = serde_json::from_str(json).map_err(|e| format!("содержимое повреждено: {e}"))?;
        match v.get("schema").and_then(Value::as_u64) {
            Some(s) if s == SCHEMA as u64 => {}
            Some(s) if s > SCHEMA as u64 => return Err("нужна новая версия программы".into()),
            _ => return Err("неизвестная схема файла".into()),
        }
        let f: SupportFile = serde_json::from_value(v).map_err(|e| format!("содержимое не по схеме: {e}"))?;
        f.check()?;
        Ok(f)
    }

    fn check(&self) -> Result<(), String> {
        if !(1..=MAX_SERIAL).contains(&self.serial) {
            return Err("serial вне границ".into());
        }
        if !is_date(&self.issued) {
            return Err("issued: нужна дата ГГГГ-ММ-ДД".into());
        }
        let g = &self.game;
        if !(1..=10_000_000_000).contains(&g.steam_build) || !(1..=1_000_000_000).contains(&g.internal_build) {
            return Err("game: номер сборки вне границ".into());
        }
        if !is_sha(&g.exe_sha256) {
            return Err("game.exeSha256: нужны 64 строчные hex-цифры".into());
        }
        if self.trainer.off.len() > MAX_OFF || !self.trainer.off.iter().all(|id| is_id(id)) {
            return Err("trainer.off: неверный список".into());
        }
        if let Some(p) = &self.trainer.profile {
            let sha = p.pointer("/build/exeSha256").and_then(Value::as_str).map(str::to_ascii_lowercase);
            if sha.as_deref() != Some(g.exe_sha256.as_str()) {
                return Err("trainer.profile: профиль для другого exe".into());
            }
            let steam = p.pointer("/build/steam").and_then(Value::as_u64);
            if steam != Some(g.steam_build) {
                return Err("trainer.profile: профиль для другой сборки".into());
            }
        }
        if let Some(m) = &self.message {
            for s in [&m.ru, &m.en] {
                if s.chars().count() > MAX_MESSAGE || s.chars().any(|c| c.is_control() && c != '\n') || s.contains("://") {
                    return Err("message: слишком длинное или недопустимые знаки".into());
                }
            }
        }
        if self.revoked.len() > MAX_REVOKED || self.revoked.iter().any(|&r| r == 0 || r >= self.serial) {
            return Err("revoked: можно отозвать только более ранние номера".into());
        }
        Ok(())
    }

    /// Текст сообщения на языке интерфейса (`ru`/`en`), пустой — None.
    pub fn message_for(&self, lang: &str) -> Option<&str> {
        let m = self.message.as_ref()?;
        let s = if lang == "ru" { &m.ru } else { &m.en };
        (!s.is_empty()).then_some(s.as_str())
    }
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
        && (1..=12).contains(&s[5..7].parse::<u32>().unwrap_or(0))
        && (1..=31).contains(&s[8..10].parse::<u32>().unwrap_or(0))
}

pub fn is_sha(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_id(s: &str) -> bool {
    (1..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::tests::sample_json;

    fn with(edit: impl Fn(&mut Value)) -> Result<SupportFile, String> {
        let mut v: Value = serde_json::from_str(&sample_json(5)).unwrap();
        edit(&mut v);
        SupportFile::parse(&v.to_string())
    }

    #[test]
    fn sample_ok() {
        let f = with(|_| {}).unwrap();
        assert_eq!((f.serial, f.game.steam_build, f.save.verified), (5, 27093864, true));
        assert_eq!(f.message_for("ru"), Some("Телепорт выключен"));
    }

    #[test]
    fn unknown_schema_and_extra_field_rejected() {
        assert!(with(|v| v["schema"] = 2.into()).unwrap_err().contains("новая версия программы"));
        assert!(with(|v| v["schema"] = 0.into()).is_err());
        assert!(with(|v| v["url"] = "https://x".into()).unwrap_err().contains("схеме"));
        assert!(with(|v| v["trainer"]["script"] = "x".into()).is_err());
    }

    #[test]
    fn out_of_bounds_rejected() {
        assert!(with(|v| v["serial"] = 0.into()).is_err());
        assert!(with(|v| v["serial"] = (MAX_SERIAL + 1).into()).is_err());
        assert!(with(|v| v["issued"] = "05.12.2026".into()).is_err());
        assert!(with(|v| v["game"]["exeSha256"] = "AB".repeat(32).into()).is_err());
        assert!(with(|v| v["game"]["steamBuild"] = 0.into()).is_err());
        assert!(with(|v| v["trainer"]["off"] = serde_json::json!(["../x"])).is_err());
        assert!(with(|v| v["message"]["ru"] = "я".repeat(MAX_MESSAGE + 1).into()).is_err());
        assert!(with(|v| v["message"]["en"] = "see https://evil".into()).is_err());
        assert!(with(|v| v["revoked"] = serde_json::json!([5])).is_err());
        assert!(with(|v| v["revoked"] = serde_json::json!([1, 4])).is_ok());
        assert!(with(|v| v["serial"] = (-1).into()).is_err());
    }

    #[test]
    fn profile_must_match_game() {
        let sha = "ab".repeat(32);
        assert!(with(|v| v["trainer"]["profile"] = serde_json::json!({"build": {"steam": 27093864, "exeSha256": sha}})).is_ok());
        assert!(with(|v| v["trainer"]["profile"] = serde_json::json!({"build": {"steam": 1, "exeSha256": sha}})).is_err());
        assert!(with(|v| v["trainer"]["profile"] = serde_json::json!({"build": {"steam": 27093864, "exeSha256": "cd".repeat(32)}})).is_err());
    }
}
