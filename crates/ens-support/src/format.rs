//! Формат файла:
//! ```text
//! ens-support 1
//! <подпись Ed25519, base64>
//! { …JSON… }
//! ```
//! Подпись покрывает строку `ens-support 1`, перевод строки и JSON. Перед проверкой из JSON убираются `\r`
//! и хвостовые пробелы: git на Windows может поменять концы строк, подпись от этого не ломается.

use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};

use crate::schema::SupportFile;

pub const HEADER: &str = "ens-support 1";
/// Больше — не наш файл (профиль трейнера ~30 КБ).
pub const MAX_SIZE: usize = 512 * 1024;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// Открытые ключи, вшитые в программу: основной и запасной (`keys/support-pub.json`).
pub fn embedded_keys() -> Vec<VerifyingKey> {
    parse_keys(include_str!("../keys/support-pub.json")).expect("keys/support-pub.json: ошибка разбора (ловится тестом)")
}

/// `{"primary":"<base64 32 байта>","backup":"…"}` → ключи (пустые строки пропускаются).
pub fn parse_keys(text: &str) -> Result<Vec<VerifyingKey>, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for name in ["primary", "backup"] {
        let s = v.get(name).and_then(|x| x.as_str()).ok_or(format!("нет ключа {name}"))?;
        if s.is_empty() {
            continue;
        }
        out.push(key_from_b64(s)?);
    }
    Ok(out)
}

pub fn key_from_b64(s: &str) -> Result<VerifyingKey, String> {
    let b = B64.decode(s.trim()).map_err(|e| e.to_string())?;
    let arr: [u8; 32] = b.try_into().map_err(|_| "ключ не 32 байта".to_string())?;
    VerifyingKey::from_bytes(&arr).map_err(|e| e.to_string())
}

pub fn key_to_b64(k: &VerifyingKey) -> String {
    B64.encode(k.to_bytes())
}

/// JSON для подписи: без `\r`, без хвостовых пробелов.
pub fn normalize(json: &str) -> String {
    json.replace('\r', "").trim_end().to_string()
}

fn signed_bytes(json: &str) -> Vec<u8> {
    format!("{HEADER}\n{json}").into_bytes()
}

/// Разбор на (подпись, JSON). Строгий: первая строка — ровно `ens-support 1`.
fn split(text: &str) -> Result<([u8; 64], String), String> {
    if text.len() > MAX_SIZE {
        return Err("файл слишком большой".into());
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut parts = text.splitn(3, '\n');
    let head = parts.next().unwrap_or("").trim_end_matches('\r');
    if head != HEADER {
        return Err("это не файл поддержки или нужна новая версия программы".into());
    }
    let sig = parts.next().ok_or("нет подписи")?.trim_end_matches('\r');
    let json = parts.next().ok_or("нет содержимого")?;
    let sig = B64.decode(sig.trim()).map_err(|_| "подпись повреждена".to_string())?;
    let sig: [u8; 64] = sig.try_into().map_err(|_| "подпись повреждена".to_string())?;
    Ok((sig, normalize(json)))
}

/// Проверить подпись вшитыми ключами и схему. Ошибка — файл не существует для программы.
pub fn verify(text: &str) -> Result<SupportFile, String> {
    verify_with(text, &embedded_keys())
}

/// То же с заданными ключами (тесты, `ens support verify`).
pub fn verify_with(text: &str, keys: &[VerifyingKey]) -> Result<SupportFile, String> {
    let (sig, json) = split(text)?;
    let sig = Signature::from_bytes(&sig);
    let msg = signed_bytes(&json);
    if !keys.iter().any(|k| k.verify_strict(&msg, &sig).is_ok()) {
        return Err("подпись не наша".into());
    }
    SupportFile::parse(&json)
}

#[cfg(feature = "sign")]
pub mod sign {
    //! Ключи и подпись (только `ens support`): закрытый ключ — файл с base64 32 байт, не в проекте.
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    pub fn new_key() -> Result<SigningKey, String> {
        let mut seed = [0u8; 32];
        getrandom::getrandom(&mut seed).map_err(|e| e.to_string())?;
        Ok(SigningKey::from_bytes(&seed))
    }

    pub fn key_to_text(k: &SigningKey) -> String {
        B64.encode(k.to_bytes())
    }

    pub fn key_from_text(s: &str) -> Result<SigningKey, String> {
        let b = B64.decode(s.trim()).map_err(|e| e.to_string())?;
        let arr: [u8; 32] = b.try_into().map_err(|_| "закрытый ключ не 32 байта".to_string())?;
        Ok(SigningKey::from_bytes(&arr))
    }

    /// Готовый файл: JSON проверяется по схеме до подписи.
    pub fn sign(json: &str, key: &SigningKey) -> Result<String, String> {
        let json = normalize(json);
        SupportFile::parse(&json)?;
        let sig = key.sign(&signed_bytes(&json));
        Ok(format!("{HEADER}\n{}\n{json}\n", B64.encode(sig.to_bytes())))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    pub fn key(n: u8) -> SigningKey {
        SigningKey::from_bytes(&[n; 32])
    }

    pub fn sample_json(serial: u64) -> String {
        format!(
            r#"{{"schema":1,"serial":{serial},"issued":"2026-12-05","game":{{"steamBuild":27093864,"internalBuild":1317040,"exeSha256":"{}"}},"trainer":{{"profile":null,"off":["teleport"]}},"save":{{"verified":true}},"message":{{"ru":"Телепорт выключен","en":"Teleport is off"}},"revoked":[]}}"#,
            "ab".repeat(32)
        )
    }

    pub fn signed(json: &str, k: &SigningKey) -> String {
        let json = normalize(json);
        let sig = k.sign(&signed_bytes(&json));
        format!("{HEADER}\n{}\n{json}\n", B64.encode(sig.to_bytes()))
    }

    #[test]
    fn embedded_keys_parse() {
        let _ = embedded_keys();
    }

    #[test]
    fn good_file_accepted_by_primary_and_backup() {
        let json = sample_json(1);
        let keys = [key(1).verifying_key(), key(2).verifying_key()];
        assert_eq!(verify_with(&signed(&json, &key(1)), &keys).unwrap().serial, 1);
        assert_eq!(verify_with(&signed(&json, &key(2)), &keys).unwrap().serial, 1);
    }

    #[test]
    fn foreign_key_rejected() {
        let keys = [key(1).verifying_key()];
        assert!(verify_with(&signed(&sample_json(1), &key(9)), &keys).unwrap_err().contains("не наша"));
    }

    #[test]
    fn one_changed_char_rejected() {
        let keys = [key(1).verifying_key()];
        let text = signed(&sample_json(1), &key(1));
        let bad = text.replace("\"serial\":1", "\"serial\":7");
        assert!(verify_with(&bad, &keys).is_err());
        let bad = text.replace("Телепорт", "Тепепорт");
        assert!(verify_with(&bad, &keys).is_err());
        // Подпись: изменён один знак.
        let mut lines: Vec<String> = text.lines().map(String::from).collect();
        let c = if lines[1].starts_with('A') { "B" } else { "A" };
        lines[1].replace_range(0..1, c);
        assert!(verify_with(&lines.join("\n"), &keys).is_err());
    }

    #[test]
    fn crlf_and_bom_do_not_break_signature() {
        let keys = [key(1).verifying_key()];
        let text = signed(&sample_json(1), &key(1)).replace('\n', "\r\n");
        assert!(verify_with(&format!("\u{feff}{text}"), &keys).is_ok());
    }

    #[test]
    fn wrong_header_or_garbage_rejected() {
        let keys = [key(1).verifying_key()];
        let text = signed(&sample_json(1), &key(1));
        assert!(verify_with(&text.replacen("ens-support 1", "ens-support 2", 1), &keys).is_err());
        assert!(verify_with("", &keys).is_err());
        assert!(verify_with("ens-support 1\n", &keys).is_err());
        assert!(verify_with(&"x".repeat(MAX_SIZE + 1), &keys).is_err());
    }
}
