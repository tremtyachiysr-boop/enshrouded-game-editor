//! ens-assets: текстуры, шрифты и строки локализации из файлов игры.
//!
//! Форматы описаны в `форматы/текстуры.md`, `шрифты.md`, `локализация.md`. Крейт только читает:
//! описания берёт из разобранных ресурсов (`ens-reflect`), байты содержимого — из `.dat`
//! (`ens-kfc`). Что из этого нужно программе, решает не он.

mod error;
pub mod font;
pub mod game;
#[cfg(feature = "images")]
pub mod image;
pub mod loca;
pub mod texture;
pub mod ui;
mod value;

pub use error::{AssetError, Result};
pub use value::content_key;
