//! ens-pipeline: конвейер «новый патч». Одна команда `ens patch <игра>` собирает из файлов игры
//! всё, что нужно программе: выгрузку, ассеты, слои карты, данные редактора (TS-сборщики `scripts/`),
//! профиль трейнера, таблицу стопок, рецепт публичной сборки и отчёт отличий от прошлой сборки.
//! `dump` — выгрузка ресурсов игры в JSON (в файлы для `ens dump` и в память для программы).
//! Файлы игры только читаются.

pub mod diff;
pub mod dump;
pub mod game_images;
pub mod images;
pub mod map_layers;
pub mod par;
pub mod patch;
pub mod profile;
pub mod stacks;
pub mod steam;
