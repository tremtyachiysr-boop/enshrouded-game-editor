//! Ошибки чтения и сборки.

/// Ошибка библиотеки. Текст рассчитан на показ пользователю.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// Файл не является корректным контейнером SV2C.
    #[error("контейнер: {0}")]
    Container(String),
    /// Блок нельзя собрать: нарушено правило формата.
    #[error("блок {block}: {reason}")]
    Block { block: String, reason: String },
    /// Модель не соответствует исходному файлу.
    #[error("модель: {0}")]
    Model(String),
    /// Ошибка сжатия или распаковки.
    #[error("сжатие: {0}")]
    Codec(String),
    /// Ошибка разбора или записи JSON.
    #[error("JSON: {0}")]
    Json(String),
}

pub type Result<T> = std::result::Result<T, SaveError>;

pub(crate) fn container<T>(text: impl Into<String>) -> Result<T> {
    Err(SaveError::Container(text.into()))
}
