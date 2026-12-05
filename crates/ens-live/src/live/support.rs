// Файлы поддержки версии игры (выпуск «1.0»): программа (src-tauri/src/support.rs) проверяет подпись и схему
// (крейт ens-support) и передаёт сюда действующие записи по SHA-256 exe игры. Трейнер берёт из них
// профиль — только после сверки с кодом exe (`adapt::check_against_code`) — и выключатели функций.
// Выключить файл может любую функцию; включить — только своим профилем, прошедшим сверку.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Номер файла (для кэша и показа).
    pub serial: u64,
    /// Профиль трейнера (JSON как `profiles/<сборка>.json`) или None — только выключатели.
    pub profile: Option<String>,
    /// Выключенные функции (id «держать значение»).
    pub off: BTreeSet<String>,
}

static ENTRIES: RwLock<BTreeMap<String, Entry>> = RwLock::new(BTreeMap::new());
/// Растёт при каждой замене записей: кэши трейнера по файлу exe сбрасываются.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Заменить действующие записи (ключ — SHA-256 exe, строчные hex).
pub fn set(entries: BTreeMap<String, Entry>) {
    let entries = entries.into_iter().map(|(k, v)| (k.to_ascii_lowercase(), v)).collect();
    *ENTRIES.write().unwrap_or_else(|p| p.into_inner()) = entries;
    GENERATION.fetch_add(1, Ordering::SeqCst);
}

pub fn generation() -> u64 {
    GENERATION.load(Ordering::SeqCst)
}

/// Выключена ли функция действующим файлом поддержки для этого exe (читается каждый тик трейнера:
/// файл, добавленный при работающей игре, гасит функцию сразу).
pub fn is_off(sha256: &str, id: &str) -> bool {
    ENTRIES.read().unwrap_or_else(|p| p.into_inner()).get(sha256).is_some_and(|e| e.off.contains(id))
}

/// Запись для exe с этим SHA-256.
pub fn get(sha256: &str) -> Option<Entry> {
    ENTRIES.read().unwrap_or_else(|p| p.into_inner()).get(&sha256.to_ascii_lowercase()).cloned()
}
