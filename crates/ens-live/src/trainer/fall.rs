// «Без урона от падения» — запись данных, не патч кода. Компонент своего игрока `keen::ecs::FallDamage`
// в серверном мире (живая игра 29.11.2026, stage3-report.md): +0x00 u32 — флаг «в воздухе» (0/1),
// +0x04 f32 — высота начала падения (пока в воздухе — наибольшая высота). Игра считает урон по разнице
// «высота начала − высота приземления», поэтому пока флаг = 1, держим +0x04 не выше текущей высоты
// игрока (y из CurrentTransform того же серверного мира) — при приземлении разница ≈ 0.
// Пишутся только 4 байта +0x04 и только вниз (к текущей высоте); флаг и остальное не трогаем.
// Цепочка — как в `hold.rs`: свой игрок заново, правдоподобие, сверка записи сущности до и после.
use super::hold::{MemWrite, Refuse};
use crate::live::ecs::{self, World, KIND_CLIENT};
use crate::live::mem::MemRead;
use crate::live::player::own_server_player;
use crate::live::profile::{EcsLayout, TypeInfo};

/// Высоты, которым верим (мир Enshrouded — сотни и тысячи метров).
pub const MAX_HEIGHT: f32 = 100_000.0;
/// Наибольшая высота падения, которую готовы «обнулить»; больше — сомнение, не пишем.
pub const MAX_DROP: f32 = 5_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FallOutcome {
    /// На земле (флаг 0) — писать нечего.
    Ground,
    /// В воздухе, но высота начала уже не выше текущей.
    Low,
    /// Числа неправдоподобны (телепорт, возрождение, мусор) — не пишем, но функцию не выключаем.
    Skipped,
    /// Опустили высоту начала падения: было `from`, стало `to` (текущая высота).
    Lowered { from: f32, to: f32 },
}

/// Один шаг: пока свой игрок в воздухе, опустить высоту начала падения до текущей высоты.
pub fn fall_once(mem: &dyn MemRead, w: &dyn MemWrite, lay: &EcsLayout, client: u64, worlds: &[World], ty: &TypeInfo) -> Result<FallOutcome, Refuse> {
    fall_step(mem, w, lay, client, worlds, ty, false)
}

/// Приземление после телепорта: высоту начала падения опускаем сразу до земли под игроком (по карте,
/// с запасом 1 м), а не только до текущей высоты. Если игра подвиснет на подгрузке и персонаж пролетит
/// весь путь между двумя тиками, разница «начало − приземление» всё равно ≈ 0. Начало ниже текущей
/// высоты игра допускает сама (видно в живой игре).
pub fn landing_once(mem: &dyn MemRead, w: &dyn MemWrite, lay: &EcsLayout, client: u64, worlds: &[World], ty: &TypeInfo) -> Result<FallOutcome, Refuse> {
    fall_step(mem, w, lay, client, worlds, ty, true)
}

/// Запас под землёй карты при приземлении (точность карты — десятки сантиметров).
pub const LANDING_BELOW_M: f64 = 1.0;
fn fall_step(mem: &dyn MemRead, w: &dyn MemWrite, lay: &EcsLayout, client: u64, worlds: &[World], ty: &TypeInfo, landing: bool) -> Result<FallOutcome, Refuse> {
    if ty.size != 16 {
        return Err(Refuse::BadHeader);
    }
    let mut pick = vec![World { base: client, kind: KIND_CLIENT }];
    pick.extend(worlds.iter().filter(|x| x.kind == ecs::KIND_SERVER && x.base != client));
    let own = own_server_player(mem, lay, &pick).map_err(Refuse::Ecs)?;
    let t = ecs::type_index(mem, lay, own.server_world, ty.hash).map_err(Refuse::Ecs)?;
    let addr = ecs::component_addr(mem, lay, &own.record, t, ty.size).map_err(Refuse::Ecs)?.ok_or(Refuse::NoComponent)?;
    let b = mem.read_vec(addr, 16).map_err(|e| Refuse::Ecs(e.into()))?;
    let flag = u32::from_le_bytes(b[0..4].try_into().unwrap());
    let start = f32::from_le_bytes(b[4..8].try_into().unwrap());
    if flag > 1 {
        return Err(Refuse::BadHeader);
    }
    // На земле +4 не смотрим: там может быть что угодно, а писать всё равно нечего.
    if flag == 0 {
        return Ok(FallOutcome::Ground);
    }
    let y = own.position.y as f32;
    // Куда опускаем: текущая высота; при приземлении — земля под игроком, если она ниже.
    let floor = if landing {
        crate::live::ground::ground_at(own.position.x, own.position.z, 0).map(|g| (g.surface - LANDING_BELOW_M) as f32).filter(|f| f.is_finite() && *f < y)
    } else {
        None
    };
    let to = floor.unwrap_or(y);
    if !start.is_finite() || !y.is_finite() || start.abs() > MAX_HEIGHT || y.abs() > MAX_HEIGHT || start - y > MAX_DROP {
        return Ok(FallOutcome::Skipped);
    }
    if start <= to {
        return Ok(FallOutcome::Low);
    }
    // Компонент не переехал: та же запись сущности по тому же адресу.
    let rec_now = ecs::entity_record_ptr(mem, lay, own.server_world, own.id).map_err(Refuse::Ecs)?;
    if rec_now != own.record_ptr || ecs::read_record(mem, lay, rec_now).map_err(Refuse::Ecs)? != own.record {
        return Err(Refuse::Torn);
    }
    w.write(addr + 4, &to.to_le_bytes()).map_err(Refuse::Write)?;
    let rec_after = ecs::entity_record_ptr(mem, lay, own.server_world, own.id).map_err(Refuse::Ecs)?;
    if rec_after != own.record_ptr || ecs::read_record(mem, lay, rec_after).map_err(Refuse::Ecs)? != own.record {
        return Err(Refuse::MovedDuringWrite);
    }
    Ok(FallOutcome::Lowered { from: start, to })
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

    fn fd(flag: u32, start: f32) -> Vec<u8> {
        let mut b = vec![0u8; 16];
        b[0..4].copy_from_slice(&flag.to_le_bytes());
        b[4..8].copy_from_slice(&start.to_le_bytes());
        b
    }

    /// Хост: свой игрок (id 2) на высоте 50 в обоих мирах, чужой (id 1) — в серверном; FallDamage у обоих.
    fn host(own: Vec<u8>, other: Vec<u8>) -> (Synth, Built, Built) {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
        let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, entities: vec![(1, [10.0, 1.0, 10.0], true), (2, [500.5, 50.0, 500.0], true)], local_player: None });
        s.attach(sv.w, &sv.records[0], "fallDamage", &other);
        s.attach(sv.w, &sv.records[1], "fallDamage", &own);
        (s, c, sv)
    }

    fn read_fd(m: &SnapshotMem, lay: &EcsLayout, sv: &Built, idx: usize) -> (u32, f32) {
        let ty = lay.fall_damage.as_ref().unwrap();
        let t = ecs::type_index(m, lay, sv.w, ty.hash).unwrap();
        let rec = ecs::read_record(m, lay, sv.records[idx].1).unwrap();
        let a = ecs::component_addr(m, lay, &rec, t, 16).unwrap().unwrap();
        let b = m.read_vec(a, 16).unwrap();
        (u32::from_le_bytes(b[0..4].try_into().unwrap()), f32::from_le_bytes(b[4..8].try_into().unwrap()))
    }

    fn run(own: Vec<u8>) -> (Result<FallOutcome, Refuse>, Vec<(u64, Vec<u8>)>, SnapshotMem, EcsLayout, Built) {
        let (s, c, sv) = host(own, fd(1, 900.0));
        let lay = s.lay.clone();
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        let r = fall_once(&s.mem, &w, &lay, c.w, &worlds, lay.fall_damage.as_ref().unwrap());
        let log = w.log.borrow().clone();
        (r, log, mem.into_inner(), lay, sv)
    }

    #[test]
    fn lowers_only_own_fall_start_while_in_air() {
        let (r, log, m, lay, sv) = run(fd(1, 66.0));
        assert_eq!(r, Ok(FallOutcome::Lowered { from: 66.0, to: 50.0 }));
        // Одна запись, 4 байта — только высота начала падения своего игрока; флаг не тронут.
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].1, 50.0f32.to_le_bytes());
        assert_eq!(read_fd(&m, &lay, &sv, 1), (1, 50.0));
        assert_eq!(read_fd(&m, &lay, &sv, 0), (1, 900.0), "чужой игрок не тронут");
    }

    #[test]
    fn nothing_to_write_on_ground_or_below() {
        for (bytes, want) in [
            (fd(0, 66.0), FallOutcome::Ground),
            (fd(0, f32::NAN), FallOutcome::Ground),
            (fd(1, 49.5), FallOutcome::Low),
            (fd(1, 50.0), FallOutcome::Low),
            (fd(1, f32::NAN), FallOutcome::Skipped),
            (fd(1, f32::INFINITY), FallOutcome::Skipped),
            (fd(1, MAX_HEIGHT * 2.0), FallOutcome::Skipped),
            (fd(1, 50.0 + MAX_DROP + 10.0), FallOutcome::Skipped),
        ] {
            let (r, log, ..) = run(bytes);
            assert_eq!(r, Ok(want));
            assert!(log.is_empty(), "{want:?}");
        }
    }

    #[test]
    fn refusals_write_nothing() {
        for (bytes, want) in [(fd(2, 66.0), Refuse::BadHeader), (fd(u32::MAX, 66.0), Refuse::BadHeader)] {
            let (r, log, ..) = run(bytes);
            assert_eq!(r, Err(want));
            assert!(log.is_empty(), "{want:?}");
        }
        // Нет серверного мира (в чужой игре) — отказ.
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
        let lay = s.lay.clone();
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        assert_eq!(fall_once(&s.mem, &w, &lay, c.w, &worlds, lay.fall_damage.as_ref().unwrap()), Err(Refuse::Ecs(EcsError::NoServerWorld)));
        // Нет компонента у своего игрока: снять бит FallDamage в архетипе его записи.
        let (mut s, c, sv) = host(fd(1, 66.0), fd(1, 900.0));
        let arch = s.mem.read_u64(sv.records[1].1 + s.lay.record_layout).unwrap();
        let t = crate::live::synth::T_FALL as u64;
        let word = arch + (t >> 6) * 8;
        let v = s.mem.read_u64(word).unwrap();
        s.mem.put_u64(word, v & !(1 << (t & 63)));
        let worlds = scan_worlds(&s.mem, &s.lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        assert_eq!(fall_once(&s.mem, &w, &s.lay, c.w, &worlds, s.lay.fall_damage.as_ref().unwrap()), Err(Refuse::NoComponent));
        assert!(w.log.borrow().is_empty());
    }
}
