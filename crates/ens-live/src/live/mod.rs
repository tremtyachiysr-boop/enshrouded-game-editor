// «Живой» режим: только чтение запущенной игры. Приложение пользуется `service` (поток и состояния)
// и `game_link` (подключение); часть остального нужна только пробе и тестам, отсюда allow(dead_code).
// Записи в память здесь нет (она — в `crate::trainer`, только с признаком `trainer-write`).
#![allow(dead_code)]

pub mod adapt;
pub mod attrs;
pub mod ecs;
#[cfg(windows)]
pub mod game_link;
pub mod ground;
pub mod mem;
pub mod pe;
pub mod player;
pub mod probe;
#[cfg(windows)]
pub mod process;
pub mod profile;
pub mod service;
pub mod session;
pub mod sig;
pub mod support;

#[cfg(test)]
mod exe_tests;
#[cfg(test)]
pub(crate) mod synth;
