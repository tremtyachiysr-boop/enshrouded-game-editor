// «Моментальный улов» (23.12) — запись данных, не патч кода. Компонент своего игрока
// `keen::ecs::ServerFishing` (248 байт, серверный мир; в рефлексии `server_only`, `do_not_save` — в сейв
// не попадает). Живая проба 23.12 (сборка 27410447, `live_probe fishwrite`, персонаж пользователя):
// +0x00 байт состояния (0x1d — борьба с рыбой), +0x50 раундов всего, +0x51 раундов пройдено,
// +0x5c макс. выносливость рыбы (f32), +0x60 выносливость рыбы (f32).
// Поведение — как в пробе, проверенной в игре (решение пользователя 23.12, менять нельзя):
// - пишем только в борьбе (состояние 0x1d), когда числа правдоподобны (макс. выносливость 1…10000,
//   раундов 1…32) и выносливость рыбы уже меньше максимума (первый рывок был);
// - одна запись на рыбу: снова взводимся, когда рыба = максимум (или ловли нет — числа не те);
// - сначала +0x51 = раундов всего − 1 (если пройдено меньше), потом +0x60 = 0,5: последний шаг делает
//   игра. Без записи раундов игра проходит оставшиеся по одному в секунду (опыт 23.12).
// Вне борьбы ничего не пишем; при выключении возвращать нечего.
// Цепочка — как в `fall.rs`: свой игрок заново, сверка записи сущности до и после.
use super::hold::{MemWrite, Refuse};
use crate::live::ecs::{self, World, KIND_CLIENT};
use crate::live::mem::MemRead;
use crate::live::player::own_server_player;
use crate::live::profile::{EcsLayout, TypeInfo};

/// Размер компонента `ServerFishing`.
pub const SIZE: u64 = 248;
/// Состояние «борьба с рыбой».
pub const FIGHT: u8 = 0x1d;
/// Макс. выносливость рыбы, которой верим.
pub const MAX_ENDURANCE: f32 = 10_000.0;
/// Раундов всего, которым верим.
pub const MAX_ROUNDS: u8 = 32;
/// Сколько выносливости оставляем рыбе: последний шаг делает игра.
pub const LEFT: f32 = 0.5;

const STATE: usize = 0x00;
const ROUNDS: usize = 0x50;
const PLAYED: usize = 0x51;
const MAX_FISH: usize = 0x5c;
const FISH: usize = 0x60;

/// Что помним между тиками: записали ли уже этой рыбе.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FishState {
    /// Запись этой рыбе сделана; снова можно, когда рыба = максимум или ловли нет.
    pub spent: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FishOutcome {
    /// У своего игрока нет компонента рыбалки (в рефлексии он «динамический»: может появляться только
    /// на время ловли) — писать нечего, функцию не выключаем. Как в пробе: состояние не меняем.
    NoFishing,
    /// Ловли нет или рыба с полной выносливостью (числа не те или рыба = макс.) — писать нечего.
    Idle,
    /// Ловля идёт, но писать не время: не борьба, или этой рыбе уже записали.
    Waiting,
    /// Записали: выносливость рыбы `from` → `LEFT`; `rounds` — раунд пройдено (было → стало), если меняли.
    Caught { from: f32, rounds: Option<(u8, u8)> },
}

fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// Один шаг «моментального улова» для своего игрока.
pub fn fish_once(mem: &dyn MemRead, w: &dyn MemWrite, lay: &EcsLayout, client: u64, worlds: &[World], ty: &TypeInfo, st: &mut FishState) -> Result<FishOutcome, Refuse> {
    if ty.size != SIZE {
        return Err(Refuse::BadHeader);
    }
    let mut pick = vec![World { base: client, kind: KIND_CLIENT }];
    pick.extend(worlds.iter().filter(|x| x.kind == ecs::KIND_SERVER && x.base != client));
    let own = own_server_player(mem, lay, &pick).map_err(Refuse::Ecs)?;
    let t = ecs::type_index(mem, lay, own.server_world, ty.hash).map_err(Refuse::Ecs)?;
    let Some(addr) = ecs::component_addr(mem, lay, &own.record, t, ty.size).map_err(Refuse::Ecs)? else {
        return Ok(FishOutcome::NoFishing);
    };
    let b = mem.read_vec(addr, SIZE as usize).map_err(|e| Refuse::Ecs(e.into()))?;
    let (state, rounds, played) = (b[STATE], b[ROUNDS], b[PLAYED]);
    let (max_fish, fish) = (f32_at(&b, MAX_FISH), f32_at(&b, FISH));
    let sane = max_fish.is_finite() && fish.is_finite() && (1.0..=MAX_ENDURANCE).contains(&max_fish) && rounds > 0 && rounds <= MAX_ROUNDS;
    if !sane || fish >= max_fish {
        // Новая рыба (снова полная выносливость) или ловли нет.
        st.spent = false;
        return Ok(FishOutcome::Idle);
    }
    if st.spent || state != FIGHT || fish <= LEFT + 0.5 {
        return Ok(FishOutcome::Waiting);
    }
    // Компонент не переехал: та же запись сущности по тому же адресу.
    let rec_now = ecs::entity_record_ptr(mem, lay, own.server_world, own.id).map_err(Refuse::Ecs)?;
    if rec_now != own.record_ptr || ecs::read_record(mem, lay, rec_now).map_err(Refuse::Ecs)? != own.record {
        return Err(Refuse::Torn);
    }
    // Сначала счётчик раундов на последний, потом выносливость рыбы.
    let mut changed = None;
    if played.saturating_add(1) < rounds {
        w.write(addr + PLAYED as u64, &[rounds - 1]).map_err(Refuse::Write)?;
        changed = Some((played, rounds - 1));
    }
    w.write(addr + FISH as u64, &LEFT.to_le_bytes()).map_err(Refuse::Write)?;
    st.spent = true;
    let rec_after = ecs::entity_record_ptr(mem, lay, own.server_world, own.id).map_err(Refuse::Ecs)?;
    if rec_after != own.record_ptr || ecs::read_record(mem, lay, rec_after).map_err(Refuse::Ecs)? != own.record {
        return Err(Refuse::MovedDuringWrite);
    }
    Ok(FishOutcome::Caught { from: fish, rounds: changed })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::ecs::tests::layout;
    use crate::live::ecs::{scan_worlds, EcsError, KIND_SERVER};
    use crate::live::mem::SnapshotMem;
    use crate::live::synth::{Built, Synth, WorldSpec};
    use crate::trainer::hold::tests::FakeWriter;
    use std::cell::RefCell;

    /// Байты `ServerFishing`: состояние, раундов всего / пройдено, макс. и текущая выносливость рыбы.
    /// Остальное заполнено 0xAB, чтобы было видно, что не тронуто.
    fn sf(state: u8, rounds: u8, played: u8, max_fish: f32, fish: f32) -> Vec<u8> {
        let mut b = vec![0xABu8; SIZE as usize];
        b[STATE] = state;
        b[ROUNDS] = rounds;
        b[PLAYED] = played;
        b[MAX_FISH..MAX_FISH + 4].copy_from_slice(&max_fish.to_le_bytes());
        b[FISH..FISH + 4].copy_from_slice(&fish.to_le_bytes());
        b
    }

    /// Хост: свой игрок (id 2) и чужой (id 1) в серверном мире, у обоих ServerFishing.
    /// Тестовая раскладка (профиль 26430625) + тип рыбалки из профиля 27410447.
    fn lay_fish() -> EcsLayout {
        let mut lay = layout();
        lay.server_fishing = Some(TypeInfo { name: "keen::ecs::ServerFishing".into(), hash: 0xA09A_ADB2, size: SIZE });
        lay
    }

    fn host(own: &[u8], other: &[u8]) -> (Synth, Built, Built) {
        let mut s = Synth::new(lay_fish());
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
        let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, entities: vec![(1, [10.0, 1.0, 10.0], true), (2, [500.5, 50.0, 500.0], true)], local_player: None });
        s.attach(sv.w, &sv.records[0], "serverFishing", other);
        s.attach(sv.w, &sv.records[1], "serverFishing", own);
        (s, c, sv)
    }

    fn comp(m: &SnapshotMem, lay: &EcsLayout, sv: &Built, idx: usize) -> (u64, Vec<u8>) {
        let ty = lay.server_fishing.as_ref().unwrap();
        let t = ecs::type_index(m, lay, sv.w, ty.hash).unwrap();
        let rec = ecs::read_record(m, lay, sv.records[idx].1).unwrap();
        let a = ecs::component_addr(m, lay, &rec, t, SIZE).unwrap().unwrap();
        (a, m.read_vec(a, SIZE as usize).unwrap())
    }

    /// Один тик над своими байтами `own` (чужой игрок в борьбе) с состоянием `st`.
    fn tick(own: &[u8], st: &mut FishState) -> (Result<FishOutcome, Refuse>, Vec<(u64, Vec<u8>)>, SnapshotMem, EcsLayout, Built) {
        let (s, c, sv) = host(own, &sf(FIGHT, 8, 2, 65.0, 40.0));
        let lay = s.lay.clone();
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        let r = fish_once(&s.mem, &w, &lay, c.w, &worlds, lay.server_fishing.as_ref().unwrap(), st);
        let log = w.log.borrow().clone();
        (r, log, mem.into_inner(), lay, sv)
    }

    #[test]
    fn writes_only_two_fields_of_own_player_in_fight() {
        let own = sf(FIGHT, 8, 2, 65.0, 60.0);
        let mut st = FishState::default();
        let (r, log, m, lay, sv) = tick(&own, &mut st);
        assert_eq!(r, Ok(FishOutcome::Caught { from: 60.0, rounds: Some((2, 7)) }));
        assert!(st.spent);
        let (a, after) = comp(&m, &lay, &sv, 1);
        // Две записи по порядку: раунд (1 байт +0x51), потом выносливость рыбы (4 байта +0x60).
        assert_eq!(log, vec![(a + 0x51, vec![7]), (a + 0x60, LEFT.to_le_bytes().to_vec())]);
        let mut want = own.clone();
        want[PLAYED] = 7;
        want[FISH..FISH + 4].copy_from_slice(&LEFT.to_le_bytes());
        assert_eq!(after, want, "кроме двух полей ничего не тронуто");
        assert_eq!(comp(&m, &lay, &sv, 0).1, sf(FIGHT, 8, 2, 65.0, 40.0), "чужой игрок не тронут");
    }

    #[test]
    fn last_round_writes_only_endurance() {
        for played in [7u8, 8] {
            let mut st = FishState::default();
            let (r, log, ..) = tick(&sf(FIGHT, 8, played, 65.0, 30.0), &mut st);
            assert_eq!(r, Ok(FishOutcome::Caught { from: 30.0, rounds: None }));
            assert_eq!(log.len(), 1);
            assert_eq!(log[0].1, LEFT.to_le_bytes());
        }
    }

    #[test]
    fn nothing_outside_fight() {
        for state in [0u8, 1, 0x1c, 0x1e, 0xff] {
            let mut st = FishState::default();
            let (r, log, ..) = tick(&sf(state, 8, 2, 65.0, 60.0), &mut st);
            assert_eq!(r, Ok(FishOutcome::Waiting), "{state:#x}");
            assert!(log.is_empty());
            assert!(!st.spent);
        }
    }

    #[test]
    fn nothing_on_implausible_numbers() {
        for b in [
            sf(FIGHT, 8, 2, 0.0, -1.0),
            sf(FIGHT, 8, 2, 0.5, 0.2),
            sf(FIGHT, 8, 2, 10_001.0, 60.0),
            sf(FIGHT, 8, 2, f32::NAN, 60.0),
            sf(FIGHT, 8, 2, 65.0, f32::NAN),
            sf(FIGHT, 8, 2, f32::INFINITY, 60.0),
            sf(FIGHT, 0, 0, 65.0, 60.0),
            sf(FIGHT, 33, 2, 65.0, 60.0),
            sf(FIGHT, 255, 2, 65.0, 60.0),
        ] {
            let mut st = FishState::default();
            let (r, log, ..) = tick(&b, &mut st);
            assert_eq!(r, Ok(FishOutcome::Idle));
            assert!(log.is_empty());
        }
    }

    #[test]
    fn waits_for_first_pull_and_leftover() {
        // Рыба с полной выносливостью — первого рывка ещё не было.
        for fish in [65.0f32, 70.0] {
            let mut st = FishState::default();
            let (r, log, ..) = tick(&sf(FIGHT, 8, 0, 65.0, fish), &mut st);
            assert_eq!(r, Ok(FishOutcome::Idle));
            assert!(log.is_empty());
        }
        // Почти пойманная рыба: писать нечего, игра доделает сама.
        let mut st = FishState::default();
        let (r, log, ..) = tick(&sf(FIGHT, 8, 2, 65.0, 0.9), &mut st);
        assert_eq!(r, Ok(FishOutcome::Waiting));
        assert!(log.is_empty());
    }

    #[test]
    fn once_per_fish_and_rearms_on_full() {
        let mut st = FishState::default();
        let (r, ..) = tick(&sf(FIGHT, 8, 2, 65.0, 60.0), &mut st);
        assert!(matches!(r, Ok(FishOutcome::Caught { .. })));
        // Та же рыба (игра подняла выносливость обратно) — второй записи нет.
        let (r, log, ..) = tick(&sf(FIGHT, 8, 3, 65.0, 50.0), &mut st);
        assert_eq!(r, Ok(FishOutcome::Waiting));
        assert!(log.is_empty());
        assert!(st.spent);
        // Новая рыба: выносливость снова = максимум — взвелись.
        let (r, log, ..) = tick(&sf(FIGHT, 6, 0, 40.0, 40.0), &mut st);
        assert_eq!(r, Ok(FishOutcome::Idle));
        assert!(log.is_empty());
        assert!(!st.spent);
        let (r, ..) = tick(&sf(FIGHT, 6, 1, 40.0, 30.0), &mut st);
        assert_eq!(r, Ok(FishOutcome::Caught { from: 30.0, rounds: Some((1, 5)) }));
        // Ловли нет (числа сброшены) — тоже взвод.
        let (r, ..) = tick(&sf(0, 0, 0, 0.0, 0.0), &mut st);
        assert_eq!(r, Ok(FishOutcome::Idle));
        assert!(!st.spent);
    }

    #[test]
    fn refusals_write_nothing() {
        // Нет серверного мира (в чужой игре) — отказ.
        let mut s = Synth::new(lay_fish());
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
        let lay = s.lay.clone();
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        let mut st = FishState::default();
        assert_eq!(fish_once(&s.mem, &w, &lay, c.w, &worlds, lay.server_fishing.as_ref().unwrap(), &mut st), Err(Refuse::Ecs(EcsError::NoServerWorld)));
        // Размер типа не тот — отказ.
        let mut bad = lay.server_fishing.clone().unwrap();
        bad.size = 240;
        assert_eq!(fish_once(&s.mem, &w, &lay, c.w, &worlds, &bad, &mut st), Err(Refuse::BadHeader));
        // Нет компонента у своего игрока (не рыбачит): снять бит ServerFishing в архетипе его записи.
        let (mut s, c, sv) = host(&sf(FIGHT, 8, 2, 65.0, 60.0), &sf(FIGHT, 8, 2, 65.0, 60.0));
        let arch = s.mem.read_u64(sv.records[1].1 + s.lay.record_layout).unwrap();
        let t = crate::live::synth::T_FISH as u64;
        let word = arch + (t >> 6) * 8;
        let v = s.mem.read_u64(word).unwrap();
        s.mem.put_u64(word, v & !(1 << (t & 63)));
        let worlds = scan_worlds(&s.mem, &s.lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        assert_eq!(fish_once(&s.mem, &w, &s.lay, c.w, &worlds, s.lay.server_fishing.as_ref().unwrap(), &mut st), Ok(FishOutcome::NoFishing));
        assert!(w.log.borrow().is_empty());
        assert!(!st.spent);
        let mut spent = FishState { spent: true };
        assert_eq!(fish_once(&s.mem, &w, &s.lay, c.w, &worlds, s.lay.server_fishing.as_ref().unwrap(), &mut spent), Ok(FishOutcome::NoFishing));
        assert!(spent.spent, "без компонента состояние не меняется");
    }
}
