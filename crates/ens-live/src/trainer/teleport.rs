// Телепорт по карте — запись данных, не патч кода и не вызов функций игры. Так переносит игрока сама
// игра (живая игра 02.12.2026, перенос к алтарю): серверная программа teleport кладёт цель в
// CurrentTransform и LastTransform своего игрока, обнуляет скорость и увеличивает TeleportCount; клиент по
// смене счётчика переносит персонажа сразу, без плавного движения. Мы делаем то же в серверном мире:
// - только свой игрок (`own_server_player`: клиентский LocalPlayerData + серверный мир + совпадение позиций);
// - цель — только на суше (слой высот карты), высота = земля по карте под ногами (наибольшая в шаге
//   `FOOT_M` вокруг точки) + `LIFT_M`; либо точная высота `y` (точка приземления быстрого перемещения,
//   её считает интерфейс): тогда без `LIFT_M`, но не ниже земли по карте больше чем на `BELOW_M` и не
//   выше больше чем на `ABOVE_M`;
// - на подстроенном профиле (новая версия игры) перед записью читается LastTransform: позиция рядом с
//   CurrentTransform, скорость конечная и не больше `MAX_SPEED`; не сошлось — не пишем;
// - позиция (три int64) пишется ОДНИМ блоком: тремя записями игра один раз увидела смесь осей
//   (персонаж «в горе», игра сама вернула его к алтарю) — опыт 02.12;
// - запись сущности сверяется до и после.
// Урон от падения на подлёте к земле гасит служба (`fall_once` несколько секунд после переноса).
// Своя встроенная команда игры (AdminTeleport в клиентском вводе) в обычной игре не доходит до сервера —
// проверено 02.12, не используется.
use super::hold::{MemWrite, Refuse};
use crate::live::ecs::{self, World, KIND_CLIENT};
use crate::live::ground;
use crate::live::mem::MemRead;
use crate::live::player::own_server_player;
use crate::live::profile::{EcsLayout, TeleportTypes};

/// Насколько выше земли по карте ставим персонажа (игра при переносе к алтарю ставит на 1,25 м выше).
pub const LIFT_M: f64 = 1.5;
/// Шаг вокруг точки (м), в котором берём наибольшую высоту земли: склон под ногами не должен оказаться
/// выше точки появления. Не клетка карты (8 м): у обрыва это давало появление на десятки метров выше земли.
pub const FOOT_M: f64 = 1.5;

/// Точная цель: насколько ниже земли по карте может быть заданная высота (м).
pub const BELOW_M: f64 = 5.0;
/// Точная цель: насколько выше земли по карте может быть заданная высота (м).
pub const ABOVE_M: f64 = 300.0;
/// Подстроенный профиль: наибольшее расстояние (м) между LastTransform и CurrentTransform.
pub const LAST_NEAR_M: f64 = 10.0;
/// Подстроенный профиль: наибольшая скорость (м/с) в LastTransform.
pub const MAX_SPEED: f64 = 200.0;

/// Земля по карте под ногами: наибольшая в шаге `FOOT_M` вокруг точки. None — точка не на суше.
fn surface(x: f64, z: f64) -> Option<f64> {
    if !ground::on_land(x, z) {
        return None;
    }
    let mut y = ground::ground_at(x, z, 0)?.surface;
    for (dx, dz) in [(-FOOT_M, -FOOT_M), (-FOOT_M, FOOT_M), (FOOT_M, -FOOT_M), (FOOT_M, FOOT_M), (-FOOT_M, 0.0), (FOOT_M, 0.0), (0.0, -FOOT_M), (0.0, FOOT_M)] {
        if let Some(g) = ground::ground_at(x + dx, z + dz, 0) {
            y = y.max(g.surface);
        }
    }
    Some(y)
}

/// Куда ставим: (x, y, z) в метрах. None — точка не на суше (вне карты или за краем острова).
pub fn target(x: f64, z: f64) -> Option<[f64; 3]> {
    Some([x, surface(x, z)? + LIFT_M, z])
}

/// Куда ставим с точной высотой `y` (точка приземления). None — не на суше, высота не число или
/// сильно ниже земли / выше неё по карте.
pub fn target_at(x: f64, y: f64, z: f64) -> Option<[f64; 3]> {
    let g = surface(x, z)?;
    (y.is_finite() && y >= g - BELOW_M && y <= g + ABOVE_M).then_some([x, y, z])
}

/// Цель телепорта: без `y` — по карте высот, с `y` — точная.
pub fn target_for(x: f64, z: f64, y: Option<f64>) -> Option<[f64; 3]> {
    match y {
        None => target(x, z),
        Some(y) => target_at(x, y, z),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TpError {
    /// Точка не на суше.
    OffMap,
    /// Персонаж погиб (ОЗ 0) или жив ли — не понять: перенос сломал бы возрождение.
    Dead,
    Refuse(Refuse),
}

/// Метры → int64 Q32.32, как в WorldTransform.
pub(crate) fn q32(v: f64) -> [u8; 8] {
    ((v * 4294967296.0).round() as i64).to_le_bytes()
}

/// Метры из int64 Q32.32 (8 байт).
fn from_q32(b: &[u8]) -> f64 {
    i64::from_le_bytes(b[..8].try_into().unwrap_or([0; 8])) as f64 / 4294967296.0
}

/// LastTransform правдоподобен рядом с CurrentTransform: позиция (три int64) в пределах `LAST_NEAR_M`,
/// скорость (три float по +0x38) конечная и не больше `MAX_SPEED` м/с.
pub fn last_transform_plausible(last: &[u8], current: &[u8]) -> bool {
    if last.len() != 72 || current.len() < 24 {
        return false;
    }
    let pos = |b: &[u8]| [from_q32(&b[0..8]), from_q32(&b[8..16]), from_q32(&b[16..24])];
    let (a, c) = (pos(last), pos(current));
    let dist = ((a[0] - c[0]).powi(2) + (a[1] - c[1]).powi(2) + (a[2] - c[2]).powi(2)).sqrt();
    let v: Vec<f64> = (0..3).map(|k| f32::from_le_bytes(last[0x38 + 4 * k..0x3c + 4 * k].try_into().unwrap_or([0; 4])) as f64).collect();
    let speed = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    dist.is_finite() && dist <= LAST_NEAR_M && v.iter().all(|x| x.is_finite()) && speed <= MAX_SPEED
}

/// Адреса компонентов телепорта своего игрока: (CurrentTransform, LastTransform, TeleportCount) и сам игрок.
fn own_addrs(mem: &dyn MemRead, lay: &EcsLayout, client: u64, worlds: &[World], ty: &TeleportTypes) -> Result<(crate::live::player::OwnServerPlayer, [u64; 3]), TpError> {
    let r = TpError::Refuse;
    if ty.last_transform.size != 72 || ty.teleport_count.size != 16 || lay.current_transform.size != 56 {
        return Err(r(Refuse::BadHeader));
    }
    let mut pick = vec![World { base: client, kind: KIND_CLIENT }];
    pick.extend(worlds.iter().filter(|x| x.kind == ecs::KIND_SERVER && x.base != client));
    let own = own_server_player(mem, lay, &pick).map_err(|e| r(Refuse::Ecs(e)))?;
    let sw = own.server_world;
    let addr = |t: &crate::live::profile::TypeInfo| -> Result<u64, TpError> {
        let i = ecs::type_index(mem, lay, sw, t.hash).map_err(|e| r(Refuse::Ecs(e)))?;
        ecs::component_addr(mem, lay, &own.record, i, t.size).map_err(|e| r(Refuse::Ecs(e)))?.ok_or(r(Refuse::NoComponent))
    };
    let a = [addr(&lay.current_transform)?, addr(&ty.last_transform)?, addr(&ty.teleport_count)?];
    Ok((own, a))
}

/// Самопроверка телепорта для подстроенного профиля (новая версия игры), только чтение: точные размеры
/// трёх компонентов (их даёт `component_addr` подстроенного профиля) и правдоподобный LastTransform.
pub fn teleport_selfcheck(mem: &dyn MemRead, lay: &EcsLayout, client: u64, worlds: &[World], ty: &TeleportTypes) -> Result<(), TpError> {
    let r = TpError::Refuse;
    let (_, [ct, lt, tc]) = own_addrs(mem, lay, client, worlds, ty)?;
    let rd = |a: u64, n: usize| mem.read_vec(a, n).map_err(|e| r(Refuse::Ecs(e.into())));
    mem.read_vec(tc, 1).map_err(|e| r(Refuse::Ecs(e.into())))?;
    if last_transform_plausible(&rd(lt, 72)?, &rd(ct, 56)?) {
        Ok(())
    } else {
        Err(r(Refuse::SelfCheck))
    }
}

/// Перенести своего игрока в (x, z). Возвращает точку, куда поставили. `y` — точная высота (точка
/// приземления); без неё высота по карте высот + `LIFT_M`.
#[allow(clippy::too_many_arguments)]
pub fn teleport_once(mem: &dyn MemRead, w: &dyn MemWrite, lay: &EcsLayout, client: u64, worlds: &[World], ty: &TeleportTypes, x: f64, z: f64, y: Option<f64>) -> Result<[f64; 3], TpError> {
    let r = TpError::Refuse;
    let [tx, ty_, tz] = target_for(x, z, y).ok_or(TpError::OffMap)?;
    if ty.last_transform.size != 72 || ty.teleport_count.size != 16 || lay.current_transform.size != 56 {
        return Err(r(Refuse::BadHeader));
    }
    let (own, [ct, lt, tc]) = own_addrs(mem, lay, client, worlds, ty)?;
    let sw = own.server_world;
    let addr = |t: &crate::live::profile::TypeInfo| -> Result<u64, TpError> {
        let i = ecs::type_index(mem, lay, sw, t.hash).map_err(|e| r(Refuse::Ecs(e)))?;
        ecs::component_addr(mem, lay, &own.record, i, t.size).map_err(|e| r(Refuse::Ecs(e)))?.ok_or(r(Refuse::NoComponent))
    };
    // Новая версия игры: LastTransform перед записью не вслепую.
    if lay.exact_sizes {
        let rd = |a: u64, n: usize| mem.read_vec(a, n).map_err(|e| r(Refuse::Ecs(e.into())));
        if !last_transform_plausible(&rd(lt, 72)?, &rd(ct, 56)?) {
            return Err(r(Refuse::SelfCheck));
        }
    }
    // Только живого: перенос погибшего ломает возрождение (живая игра 02.12 — «Возродиться» не срабатывает).
    let alive = lay.attributes.iter().find(|a| a.id == "health").and_then(|h| {
        let b = mem.read_vec(addr(&h.ty).ok()?, h.ty.size as usize).ok()?;
        match crate::live::attrs::decode_attr_for(lay, &b, h.slots.len()) {
            crate::live::attrs::AttrRead::Ok(v) => v.slots.get(h.current).map(|hp| *hp > 0),
            _ => None,
        }
    });
    if alive != Some(true) {
        return Err(TpError::Dead);
    }
    let counter = mem.read_vec(tc, 1).map_err(|e| r(Refuse::Ecs(e.into())))?[0];
    // Компоненты не переехали: та же запись сущности по тому же адресу.
    let same = || -> Result<bool, TpError> {
        let p = ecs::entity_record_ptr(mem, lay, sw, own.id).map_err(|e| r(Refuse::Ecs(e)))?;
        Ok(p == own.record_ptr && ecs::read_record(mem, lay, p).map_err(|e| r(Refuse::Ecs(e)))? == own.record)
    };
    if !same()? {
        return Err(r(Refuse::Torn));
    }
    let block = [q32(tx), q32(ty_), q32(tz)].concat();
    w.write_block(lt, &block).map_err(|e| r(Refuse::Write(e)))?;
    w.write_block(lt + 0x38, &[0u8; 12]).map_err(|e| r(Refuse::Write(e)))?;
    w.write_block(ct, &block).map_err(|e| r(Refuse::Write(e)))?;
    w.write(tc, &[counter.wrapping_add(1)]).map_err(|e| r(Refuse::Write(e)))?;
    if !same()? {
        return Err(r(Refuse::MovedDuringWrite));
    }
    Ok([tx, ty_, tz])
}

#[cfg(test)]
pub(crate) mod tests {

    /// Точки приземления шпилей из данных игры (`src/data/fast-travel.json`) проходят проверку высоты:
    /// иначе пункт «Телепортироваться» у такого шпиля молча выключен.
    #[test]
    fn fast_travel_points_pass_height_window() {
        let text = include_str!("../../../../src/data/fast-travel.json");
        let v: serde_json::Value = serde_json::from_str(text).unwrap();
        let pts = v["points"].as_object().unwrap();
        assert!(pts.len() >= 7);
        for (k, p) in pts {
            let (x, y, z) = (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap(), p["z"].as_f64().unwrap());
            assert_eq!(target_at(x, y, z), Some([x, y, z]), "шпиль {k}: ({x}, {y}, {z}), земля {:?}", surface(x, z));
        }
    }

    use super::*;
    use crate::live::ecs::tests::layout;
    use crate::live::ecs::{scan_worlds, EcsError, KIND_SERVER};
    use crate::live::mem::SnapshotMem;
    use crate::live::profile::TypeInfo;
    use crate::live::synth::{Built, Synth, WorldSpec};
    use crate::trainer::hold::tests::FakeWriter;
    use std::cell::RefCell;

    fn types() -> TeleportTypes {
        let t = |n: &str, size| TypeInfo { name: n.into(), hash: ecs::fnv1a32(n.as_bytes()), size };
        TeleportTypes { last_transform: t("keen::ecs::LastTransform", 72), teleport_count: t("keen::ecs::TeleportCount", 16) }
    }

    fn lt(pos: [f64; 3], vel: [f32; 3]) -> Vec<u8> {
        let mut b = vec![0u8; 72];
        for (k, v) in pos.iter().enumerate() {
            b[k * 8..k * 8 + 8].copy_from_slice(&q32(*v));
        }
        for (k, v) in vel.iter().enumerate() {
            b[0x38 + k * 4..0x3c + k * 4].copy_from_slice(&v.to_le_bytes());
        }
        b
    }

    /// Компонент ОЗ (профиль «health»): заголовок + слоты, текущее = `hp`.
    pub(crate) fn health(lay: &EcsLayout, hp: i32) -> Vec<u8> {
        let h = lay.attributes.iter().find(|a| a.id == "health").unwrap();
        let mut b = vec![0u8; h.ty.size as usize];
        b[0..4].copy_from_slice(&1u32.to_le_bytes());
        b[4..6].copy_from_slice(&8u16.to_le_bytes());
        b[6] = 1;
        b[7] = h.slots.len() as u8;
        for k in 0..h.slots.len() {
            let v = if k == h.current { hp } else { 100 };
            b[8 + 4 * k..12 + 4 * k].copy_from_slice(&v.to_le_bytes());
        }
        b
    }

    /// Хост: свой игрок (id 2) у алтаря мира «442» в обоих мирах, чужой (id 1) — в серверном.
    fn host() -> (Synth, Built, Built) {
        host_hp(100)
    }

    fn host_hp(hp: i32) -> (Synth, Built, Built) {
        host_with(hp, false, None)
    }

    /// Подстроенный профиль: точные шаги компонентов; LastTransform своего игрока — `last` (иначе у алтаря).
    fn host_exact(last: [f64; 3], vel: [f32; 3]) -> (Synth, Built, Built) {
        host_with(100, true, Some((last, vel)))
    }

    fn host_with(hp: i32, exact: bool, last: Option<([f64; 3], [f32; 3])>) -> (Synth, Built, Built) {
        let mut s = Synth::new(layout());
        s.exact = exact;
        s.lay.exact_sizes = exact;
        s.lay.teleport = Some(types());
        let ws = s.lay.world_size;
        let own = [3737.7, 843.5, 1428.0];
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, own, true)], local_player: Some(2) });
        let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, entities: vec![(1, [10.0, 1.0, 10.0], true), (2, own, true)], local_player: None });
        for (i, pos) in [(0usize, [10.0, 1.0, 10.0]), (1, own)] {
            let (lp, lv) = match (i, last) {
                (1, Some(l)) => l,
                _ => (pos, [1.0, -2.0, 3.0]),
            };
            s.attach(sv.w, &sv.records[i], "lastTransform", &lt(lp, lv));
            s.attach(sv.w, &sv.records[i], "teleportCount", &[7u8; 16]);
            let hb = health(&s.lay, hp);
            s.attach(sv.w, &sv.records[i], "health", &hb);
        }
        (s, c, sv)
    }

    fn comp(m: &SnapshotMem, lay: &EcsLayout, sv: &Built, idx: usize, t: &TypeInfo) -> Vec<u8> {
        let i = ecs::type_index(m, lay, sv.w, t.hash).unwrap();
        let rec = ecs::read_record(m, lay, sv.records[idx].1).unwrap();
        let a = ecs::component_addr(m, lay, &rec, i, t.size).unwrap().unwrap();
        m.read_vec(a, t.size as usize).unwrap()
    }

    #[test]
    fn moves_only_own_player_like_the_game() {
        let (s, c, sv) = host();
        let lay = s.lay.clone();
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        let got = teleport_once(&s.mem, &w, &lay, c.w, &worlds, &types(), 3770.0, 1430.0, None).unwrap();
        // Земля по карте там ≈ 842.7 (живая игра 02.12: персонаж встал на 842.81).
        assert_eq!((got[0], got[2]), (3770.0, 1430.0));
        assert!((got[1] - (842.75 + LIFT_M)).abs() < 0.3, "{got:?}");
        let sizes: Vec<usize> = w.log.borrow().iter().map(|(_, b)| b.len()).collect();
        drop(w);
        let m = mem.into_inner();
        let ty = types();
        let l = comp(&m, &lay, &sv, 1, &ty.last_transform);
        assert_eq!(l, lt(got, [0.0; 3]), "LastTransform: цель и скорость 0");
        let cur = comp(&m, &lay, &sv, 1, &lay.current_transform);
        assert_eq!(&cur[..24], &l[..24], "CurrentTransform: та же цель");
        assert_eq!(comp(&m, &lay, &sv, 1, &ty.teleport_count)[0], 8, "счётчик + 1");
        // Чужой игрок не тронут.
        assert_eq!(comp(&m, &lay, &sv, 0, &ty.last_transform), lt([10.0, 1.0, 10.0], [1.0, -2.0, 3.0]));
        assert_eq!(comp(&m, &lay, &sv, 0, &ty.teleport_count)[0], 7);
        // Позиция — одним блоком по 24 байта, всего четыре записи.
        assert_eq!(sizes, [24, 12, 24, 1]);
    }

    #[test]
    fn off_land_and_refusals_write_nothing() {
        let (s, c, _) = host();
        let lay = s.lay.clone();
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        // Вне карты и за краем острова (угол карты — «дно»).
        for (x, z) in [(-10.0, 100.0), (100.0, 20000.0), (f64::NAN, 5.0), (20.0, 20.0)] {
            assert_eq!(teleport_once(&s.mem, &w, &lay, c.w, &worlds, &types(), x, z, None), Err(TpError::OffMap), "{x}/{z}");
        }
        // Нет серверного мира (чужая игра) — отказ.
        let only_client: Vec<World> = worlds.iter().copied().filter(|x| x.kind == KIND_CLIENT).collect();
        assert_eq!(teleport_once(&s.mem, &w, &lay, c.w, &only_client, &types(), 3770.0, 1430.0, None), Err(TpError::Refuse(Refuse::Ecs(EcsError::NoServerWorld))));
        // Неправдоподобные размеры типов — отказ.
        let mut bad = types();
        bad.last_transform.size = 64;
        assert_eq!(teleport_once(&s.mem, &w, &lay, c.w, &worlds, &bad, 3770.0, 1430.0, None), Err(TpError::Refuse(Refuse::BadHeader)));
        assert!(w.log.borrow().is_empty());
    }

    #[test]
    fn dead_player_is_not_moved() {
        // Перенос погибшего ломает возрождение — отказ, ничего не пишется.
        let (s, c, _) = host_hp(0);
        let lay = s.lay.clone();
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        assert_eq!(teleport_once(&s.mem, &w, &lay, c.w, &worlds, &types(), 3770.0, 1430.0, None), Err(TpError::Dead));
        assert!(w.log.borrow().is_empty());
    }

    fn own_pos() -> [f64; 3] {
        [3737.7, 843.5, 1428.0]
    }

    #[test]
    fn adapted_profile_checks_last_transform_before_writing() {
        let own = own_pos();
        let near = [own[0] + 2.0, own[1], own[2] - 1.0];
        let far = [own[0] + 100.0, own[1], own[2]];
        // (LastTransform, скорость, ожидается «можно»)
        let cases: [([f64; 3], [f32; 3], bool); 6] = [
            (own, [0.0; 3], true),
            (near, [1.0, -2.0, 3.0], true),
            (far, [0.0; 3], false),
            (near, [f32::NAN, 0.0, 0.0], false),
            (near, [0.0, f32::INFINITY, 0.0], false),
            (near, [150.0, 150.0, 150.0], false),
        ];
        for (last, vel, ok) in cases {
            let (s, c, _) = host_exact(last, vel);
            let lay = s.lay.clone();
            let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
            let mem = RefCell::new(s.mem.clone());
            let w = FakeWriter { mem: &mem, log: RefCell::default() };
            let check = teleport_selfcheck(&s.mem, &lay, c.w, &worlds, &types());
            let go = teleport_once(&s.mem, &w, &lay, c.w, &worlds, &types(), 3770.0, 1430.0, None);
            if ok {
                assert_eq!(check, Ok(()), "{last:?} {vel:?}");
                assert!(go.is_ok(), "{go:?}");
                assert_eq!(w.log.borrow().len(), 4);
            } else {
                assert_eq!(check, Err(TpError::Refuse(Refuse::SelfCheck)), "{last:?} {vel:?}");
                assert_eq!(go, Err(TpError::Refuse(Refuse::SelfCheck)));
                assert!(w.log.borrow().is_empty(), "не прошла самопроверка — ничего не пишем");
            }
        }
    }

    #[test]
    fn adapted_profile_refuses_changed_component_size() {
        // В «новой версии» TeleportCount вырос до 24 байт, а профиль знает 16: шаг не равен размеру.
        let mut s = Synth::new(layout());
        s.exact = true;
        s.lay.exact_sizes = true;
        let mut grown = types();
        grown.teleport_count.size = 24;
        s.lay.teleport = Some(grown);
        let ws = s.lay.world_size;
        let own = own_pos();
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, own, true)], local_player: Some(2) });
        let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, entities: vec![(2, own, true)], local_player: None });
        s.attach(sv.w, &sv.records[0], "lastTransform", &lt(own, [0.0; 3]));
        s.attach(sv.w, &sv.records[0], "teleportCount", &[0u8; 24]);
        let hb = health(&s.lay, 100);
        s.attach(sv.w, &sv.records[0], "health", &hb);
        let mut lay = s.lay.clone();
        lay.teleport = Some(types());
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        let stride = TpError::Refuse(Refuse::Ecs(EcsError::BadStride(24)));
        assert_eq!(teleport_selfcheck(&s.mem, &lay, c.w, &worlds, &types()), Err(stride));
        assert_eq!(teleport_once(&s.mem, &w, &lay, c.w, &worlds, &types(), 3770.0, 1430.0, None), Err(stride));
        assert!(w.log.borrow().is_empty());
        // Тот же мир на обычном профиле: размер не больше шага — как раньше, перенос идёт.
        lay.exact_sizes = false;
        assert!(teleport_once(&s.mem, &w, &lay, c.w, &worlds, &types(), 3770.0, 1430.0, None).is_ok());
    }

    #[test]
    fn exact_height_target_is_used_as_is() {
        let (s, c, sv) = host();
        let lay = s.lay.clone();
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        let g = target(3770.0, 1430.0).unwrap()[1] - LIFT_M;
        // Точка приземления на 12 м над землёй: ставим ровно туда, без подъёма на LIFT_M.
        let y = g + 12.0;
        let got = teleport_once(&s.mem, &w, &lay, c.w, &worlds, &types(), 3770.0, 1430.0, Some(y)).unwrap();
        assert_eq!(got, [3770.0, y, 1430.0]);
        let sizes: Vec<usize> = w.log.borrow().iter().map(|(_, b)| b.len()).collect();
        assert_eq!(sizes, [24, 12, 24, 1]);
        drop(w);
        let m = mem.into_inner();
        let cur = comp(&m, &lay, &sv, 1, &lay.current_transform);
        assert_eq!(&cur[8..16], &q32(y));
        assert_eq!(&comp(&m, &lay, &sv, 1, &types().last_transform)[8..16], &q32(y));
    }

    #[test]
    fn exact_height_limits_and_land_check() {
        let g = target(3770.0, 1430.0).unwrap()[1] - LIFT_M;
        assert!(target_at(3770.0, g + 0.2, 1430.0).is_some());
        assert!(target_at(3770.0, g - 4.9, 1430.0).is_some(), "ниже земли не больше чем на 5 м — можно");
        assert!(target_at(3770.0, g + 299.0, 1430.0).is_some());
        for bad in [g - 5.5, g + 301.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(target_at(3770.0, bad, 1430.0).is_none(), "{bad}");
        }
        // Не на суше — отказ при любой высоте.
        assert!(target_at(-10.0, 100.0, 100.0).is_none());
        assert!(target_at(20.0, 5.0, 20.0).is_none());
        // Без точной высоты — как раньше.
        assert_eq!(target_for(3770.0, 1430.0, None), target(3770.0, 1430.0));
        // Такая высота не пишет ничего.
        let (s, c, _) = host();
        let lay = s.lay.clone();
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        for bad in [g - 50.0, g + 1000.0, f64::NAN] {
            assert_eq!(teleport_once(&s.mem, &w, &lay, c.w, &worlds, &types(), 3770.0, 1430.0, Some(bad)), Err(TpError::OffMap));
        }
        assert!(w.log.borrow().is_empty());
    }

    #[test]
    fn no_component_writes_nothing() {
        let mut s = Synth::new(layout());
        s.lay.teleport = Some(types());
        let ws = s.lay.world_size;
        let own = [3737.7, 843.5, 1428.0];
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, own, true)], local_player: Some(2) });
        let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, entities: vec![(2, own, true)], local_player: None });
        s.attach(sv.w, &sv.records[0], "lastTransform", &lt(own, [0.0; 3]));
        let lay = s.lay.clone();
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        assert!(matches!(teleport_once(&s.mem, &w, &lay, c.w, &worlds, &types(), 3770.0, 1430.0, None), Err(TpError::Refuse(Refuse::Ecs(_) | Refuse::NoComponent))));
        assert!(w.log.borrow().is_empty());
    }

    #[test]
    fn target_lifts_above_highest_ground_nearby() {
        let t = target(3710.3, 4857.7).unwrap();
        // Живая игра 02.12: персонаж встал на 1099.72, карта 1099.7.
        assert!((t[1] - (1099.94 + LIFT_M)).abs() < 0.3, "{t:?}");
        assert!(target(-1.0, -1.0).is_none());
    }
}
