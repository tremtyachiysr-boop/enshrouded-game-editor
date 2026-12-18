// «Моментальное производство» и «Моментальный рост» (18.12) — запись данных, не патч кода и не
// настройки мира. Живая проба 18.12 (сборка 27410447, `live_probe factory` / `shiftwrite`):
// - станция производства — компонент `keen::ecs::FactoryStation` (104 байта, серверный мир):
//   +0x00 состояние (4 — работает), +0x50 `recipeStart` — время начала рецепта (i64, нс, часы ECS
//   серверного мира). Время начала сдвинули назад — игра тут же выдала одну готовую вещь и поставила
//   начало следующей = «сейчас»;
// - растение — `keen::ecs::DynamicGrowth` (16 байт): +0x00 `nextLevelTime` — когда следующая стадия
//   (i64, нс). Сдвинули назад — через несколько секунд растение перешло на следующую стадию, игра
//   поставила время новой стадии.
// Пока функция включена, трейнер снова сдвигает время назад на сутки у каждой работающей станции и у
// каждого растения, как только игра поставила новое время: станция работает, пока есть материалы и
// очередь; растение растёт до стадии, на которой игра сама его останавливает. Часы игры, время суток и
// настройки мира не трогаются: пишется только 8 байт времени у станции или растения.
// Обход всех сущностей мира дорогой (~10 мс), поэтому список сущностей обновляется раз в `RESCAN_TICKS`.
use std::collections::{HashMap, HashSet};

use super::hold::{MemWrite, Refuse};
use crate::live::ecs::{self, World, KIND_CLIENT};
use crate::live::mem::MemRead;
use crate::live::player::own_server_player;
use crate::live::profile::{EcsLayout, TypeInfo};

/// На сколько сдвигаем время назад: сутки — дольше любого рецепта и любой стадии роста.
pub const SHIFT_NS: i64 = 86_400_000_000_000;
/// Время, которому верим (нс, ~31 год в обе стороны); дальше — мусор, не пишем.
pub const MAX_NS: i64 = 1_000_000_000_000_000_000;
/// Состояние станции «работает» (`FactoryStationState::Running`).
pub const RUNNING: u8 = 4;
/// Список станций и растений обновляется раз в столько тиков (≈1 с): новые посадки и станции.
pub const RESCAN_TICKS: u32 = 10;
/// Сущностей за один тик не больше стольких (≈10 чтений на каждую): остальные — на следующих тиках.
pub const PER_TICK: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Станции производства (`FactoryStation`).
    Production,
    /// Растения (`DynamicGrowth`).
    Growth,
}

impl Kind {
    /// Размер компонента, который ждём (шаг в архетипе обязан быть не меньше).
    pub fn size(self) -> u64 {
        match self {
            Kind::Production => 104,
            Kind::Growth => 16,
        }
    }
    /// Где лежит время.
    fn field(self) -> usize {
        match self {
            Kind::Production => 0x50,
            Kind::Growth => 0x00,
        }
    }
    /// Растения пересматриваем реже: игра сама проверяет их раз в несколько секунд.
    fn every(self) -> u32 {
        match self {
            Kind::Production => 1,
            Kind::Growth => 5,
        }
    }
}

/// Что записать в компонент `b`: новое время или None (писать нечего или сомнение).
/// `ours` — что мы записали этой сущности в прошлый раз: игра его ещё не заменила — ждём.
pub fn shifted(kind: Kind, b: &[u8], ours: Option<i64>) -> Option<i64> {
    let f = kind.field();
    if (b.len() as u64) < kind.size() {
        return None;
    }
    let v = i64::from_le_bytes(b[f..f + 8].try_into().unwrap());
    if !(-MAX_NS..=MAX_NS).contains(&v) || ours == Some(v) {
        return None;
    }
    if kind == Kind::Production && b[0] != RUNNING {
        return None;
    }
    v.checked_sub(SHIFT_NS).filter(|n| *n >= -MAX_NS)
}

/// Состояние функции на время подключения: найденные сущности и что мы им записали.
#[derive(Debug, Default)]
pub struct InstantState {
    world: u64,
    ids: Vec<u32>,
    rescan: u32,
    tick: u32,
    /// С какой сущности списка начать на следующем тике (обход порциями по `PER_TICK`).
    next: usize,
    ours: HashMap<u32, i64>,
}

/// Один тик функции: сдвинуть время у всех работающих станций (или растений) мира своего игрока.
/// Возвращает, сколько записали. Сущность, которая на миг не читается или переехала до записи,
/// пропускается; переехала сразу после записи — `MovedDuringWrite`.
pub fn instant_once(mem: &dyn MemRead, w: &dyn MemWrite, lay: &EcsLayout, client: u64, worlds: &[World], ty: &TypeInfo, kind: Kind, st: &mut InstantState) -> Result<u32, Refuse> {
    if ty.size != kind.size() {
        return Err(Refuse::BadHeader);
    }
    st.tick = st.tick.wrapping_add(1);
    if st.tick % kind.every() != 0 {
        return Ok(0);
    }
    let mut pick = vec![World { base: client, kind: KIND_CLIENT }];
    pick.extend(worlds.iter().filter(|x| x.kind == ecs::KIND_SERVER && x.base != client));
    let sw = own_server_player(mem, lay, &pick).map_err(Refuse::Ecs)?.server_world;
    let t = ecs::type_index(mem, lay, sw, ty.hash).map_err(Refuse::Ecs)?;
    if st.world != sw || st.rescan == 0 {
        // Таблица сущностей читается кусками, игра в это время может добавить или убрать сущность:
        // несошедшийся обход — пропуск тика, а не отказ функции.
        let found = ecs::entities_with(mem, lay, sw, t).map_err(|_| Refuse::Torn)?;
        if st.world != sw {
            st.ours.clear();
        }
        st.world = sw;
        st.ids = found.into_iter().map(|(id, _)| id).collect();
        let have: HashSet<u32> = st.ids.iter().copied().collect();
        st.ours.retain(|id, _| have.contains(id));
        st.next = 0;
        st.rescan = RESCAN_TICKS.div_ceil(kind.every());
    }
    st.rescan -= 1;
    let mut wrote = 0;
    if st.next >= st.ids.len() {
        st.next = 0;
    }
    let part: Vec<u32> = st.ids.iter().skip(st.next).take(PER_TICK).copied().collect();
    st.next += part.len();
    for id in part {
        // Сущности могло уже не стать (станцию разобрали, урожай собран) — пропуск.
        let Ok(p) = ecs::entity_record_ptr(mem, lay, sw, id) else { continue };
        let Ok(rec) = ecs::read_record(mem, lay, p) else { continue };
        let Ok(Some(addr)) = ecs::component_addr(mem, lay, &rec, t, kind.size()) else { continue };
        let Ok(b) = mem.read_vec(addr, kind.size() as usize) else { continue };
        let Some(new) = shifted(kind, &b, st.ours.get(&id).copied()) else { continue };
        // Компонент не переехал между чтением и записью.
        if ecs::entity_record_ptr(mem, lay, sw, id).ok() != Some(p) || ecs::read_record(mem, lay, p).ok() != Some(rec) {
            continue;
        }
        w.write(addr + kind.field() as u64, &new.to_le_bytes()).map_err(Refuse::Write)?;
        if ecs::entity_record_ptr(mem, lay, sw, id).ok() != Some(p) || ecs::read_record(mem, lay, p).ok() != Some(rec) {
            return Err(Refuse::MovedDuringWrite);
        }
        st.ours.insert(id, new);
        wrote += 1;
    }
    Ok(wrote)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Станция из живой игры 18.12 (сборка 27410447): работает, время начала 691,5 с.
    fn running() -> Vec<u8> {
        let mut b = vec![0u8; 104];
        b[0] = RUNNING;
        b[4..8].copy_from_slice(&0xbcfc_1220u32.to_le_bytes());
        b[0x50..0x58].copy_from_slice(&691_500_013_830i64.to_le_bytes());
        b
    }

    #[test]
    fn running_station_shifted_back_by_a_day() {
        assert_eq!(shifted(Kind::Production, &running(), None), Some(691_500_013_830 - SHIFT_NS));
    }

    #[test]
    fn idle_station_untouched() {
        for state in [0u8, 1, 2, 3, 5] {
            let mut b = running();
            b[0] = state;
            assert_eq!(shifted(Kind::Production, &b, None), None, "состояние {state}");
        }
    }

    #[test]
    fn our_own_value_is_not_shifted_again() {
        let b = running();
        assert_eq!(shifted(Kind::Production, &b, Some(691_500_013_830)), None, "игра ещё не заменила наше время");
        assert!(shifted(Kind::Production, &b, Some(1)).is_some(), "игра поставила новое время — сдвигаем");
    }

    #[test]
    fn growth_time_shifted() {
        // Новый посев из живой игры 18.12: следующая стадия через ~1,5 ч.
        let mut b = vec![0u8; 16];
        b[0..8].copy_from_slice(&6_167_879_671_709i64.to_le_bytes());
        b[8] = 0xff;
        assert_eq!(shifted(Kind::Growth, &b, None), Some(6_167_879_671_709 - SHIFT_NS));
    }

    #[test]
    fn plant_with_growth_limit_shifted_too() {
        // Предел роста, заданный игроком (`customGrowthLimit` +8), игра соблюдает сама: в игре 18.12 дерево
        // с пределом 8 выросло до него и не дальше. Дерево на 3-й стадии без ресурсов — так в игре
        // (растение, которое ещё можно пересадить, ресурсов не даёт).
        for limit in [2u8, 3, 8] {
            let mut b = vec![0u8; 16];
            b[0..8].copy_from_slice(&6_167_879_671_709i64.to_le_bytes());
            b[8] = limit;
            assert_eq!(shifted(Kind::Growth, &b, None), Some(6_167_879_671_709 - SHIFT_NS), "предел {limit}");
        }
    }

    #[test]
    fn implausible_or_short_refused() {
        let mut b = running();
        b[0x50..0x58].copy_from_slice(&i64::MAX.to_le_bytes());
        assert_eq!(shifted(Kind::Production, &b, None), None);
        b[0x50..0x58].copy_from_slice(&(-MAX_NS + 1).to_le_bytes());
        assert_eq!(shifted(Kind::Production, &b, None), None, "ниже предела после сдвига");
        assert_eq!(shifted(Kind::Production, &running()[..80], None), None);
        assert_eq!(shifted(Kind::Growth, &[0u8; 8], None), None);
    }
}
