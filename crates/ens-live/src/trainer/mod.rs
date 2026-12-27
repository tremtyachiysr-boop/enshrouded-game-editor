// Трейнер: ЗАПИСЬ в память игры (этапы 4+). Только с признаком сборки `trainer-write`.
// Чтение — в `crate::live` (там записи нет и быть не должно, это проверяет тест).
// Здесь — только запись данных (`current = max` своему игроку), без патчей кода, внедрения,
// потоков в игре и отладочных прав.
#![allow(dead_code)]

pub mod backup;
pub mod control;
pub mod daytime;
pub mod fall;
pub mod fish;
pub mod hold;
pub mod instant;
pub mod inv;
pub mod slot;
pub mod teleport;
#[cfg(windows)]
pub mod writer;
