//! ens-live: чтение памяти запущенной игры («Онлайн») и трейнер (запись своих данных).
//!
//! `live` — только чтение; `trainer` — запись (признак `trainer-write`); `steam` — поиск установок Steam.
//! От Tauri не зависит: приложение зовёт библиотеку из тонких команд.

pub mod live;
pub mod steam;
#[cfg(feature = "trainer-write")]
pub mod trainer;
