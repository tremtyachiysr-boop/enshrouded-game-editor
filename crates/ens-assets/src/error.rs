//! Ошибки библиотеки. Тексты — по-русски: их показывает командная строка.

use ens_kfc::KfcError;
use ens_reflect::ReflectError;

#[derive(thiserror::Error, Debug)]
pub enum AssetError {
    #[error("текстура «{name}»: {what}")]
    Texture { name: String, what: String },
    #[error("ресурс устроен не так, как описано: {0}")]
    Shape(String),
    #[error("шрифт: {0}")]
    Font(String),
    #[error("локализация: {0}")]
    Loca(String),
    #[error("картинка: {0}")]
    Image(String),
    #[error("имена файлов: {0}")]
    Names(String),
    #[error("в игре не найдено: {0}")]
    Missing(String),
    #[error(transparent)]
    Kfc(#[from] KfcError),
    #[error(transparent)]
    Reflect(#[from] ReflectError),
}

pub type Result<T> = std::result::Result<T, AssetError>;
