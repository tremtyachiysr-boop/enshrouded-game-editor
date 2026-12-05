//! Ошибки библиотеки. Тексты — по-русски: их показывает командная строка.

#[derive(thiserror::Error, Debug)]
pub enum ReflectError {
    #[error("это не exe-файл PE64: {0}")]
    BadPe(String),
    #[error("раскладка описаний типов не та, что описана: {0}")]
    Layout(String),
    #[error("описания типов не согласованы: {0}")]
    Inconsistent(String),
    #[error("тип с хешем {0:08x} неизвестен")]
    UnknownType(u32),
    #[error("ошибка разбора ресурса: {0}")]
    Parse(String),
    #[error("ошибка разбора JSON в позиции {pos}: {what}")]
    Json { pos: usize, what: String },
    #[error("ошибка записи: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, ReflectError>;
