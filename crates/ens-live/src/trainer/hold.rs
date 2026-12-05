// Этап 4 трейнера: «держать значение» — запись данных, не патч кода.
// Только при признаке сборки `trainer-write`. Пишется ТОЛЬКО слот «текущее» атрибута СВОЕГО игрока
// в серверном мире и только значением его же максимума: `current = max`, 4 байта.
// Перед каждой записью цепочка проходится заново (свой игрок → запись сущности → компонент),
// заголовок сверяется (rootId тот же, что при включении; атрибут активен; смещение слотов в пределах),
// значения проверяются на правдоподобие, запись сущности перечитывается (компонент не переехал).
// Любое сомнение — не пишем. Слоты max/base/adder не трогаем никогда.
use crate::live::attrs::{decode_attr_for, AttrRead};
use crate::live::ecs::{self, EcsError, World, KIND_CLIENT};
use crate::live::mem::{MemError, MemRead};
use crate::live::player::own_server_player;
use crate::live::profile::{AttrType, EcsLayout};

/// Запись в память процесса. Существует только с признаком `trainer-write`.
pub trait MemWrite {
    /// Записать ровно `bytes.len()` байт; частичная запись — ошибка.
    fn write(&self, addr: u64, bytes: &[u8]) -> Result<(), MemError>;
    /// Блок одним вызовом (телепорт: позиция 24 байта сразу). По умолчанию — не умеет.
    fn write_block(&self, _addr: u64, bytes: &[u8]) -> Result<(), MemError> {
        Err(MemError::TooLarge(bytes.len()))
    }
}

/// Наибольший максимум, которому верим (у игрока тысячи, у тепла 10000).
pub const MAX_PLAUSIBLE: i32 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refuse {
    Ecs(EcsError),
    /// У своего игрока нет такого компонента.
    NoComponent,
    /// Заголовок неправдоподобен.
    BadHeader,
    /// Атрибут помечен неактивным.
    Inactive,
    /// rootId не тот, что при включении: это уже другой атрибут/компонент.
    RootChanged,
    /// Текущее или максимум вне правдоподобных пределов.
    BadRange,
    /// Новая версия игры: самопроверка не сошлась (max ≠ Max_Base + Max_Adder или current > max).
    SelfCheck,
    /// Сущность переехала между чтением и записью.
    Torn,
    /// Сущность переехала сразу после записи — функция выключается.
    MovedDuringWrite,
    Write(MemError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Уже полный — писать нечего.
    Full { root_id: u32, value: i32 },
    /// Дописали: было `from`, стало `to` (= максимум).
    Topped { root_id: u32, from: i32, to: i32 },
    /// Здоровье 0 — игрок погиб: не трогаем (не «оживляем» в обход игры).
    Dead { root_id: u32 },
}

impl Outcome {
    pub fn root_id(&self) -> u32 {
        match *self {
            Outcome::Full { root_id, .. } | Outcome::Topped { root_id, .. } | Outcome::Dead { root_id } => root_id,
        }
    }
}

/// Один шаг «держать current = max» для атрибута `attr` своего игрока.
/// `client` — клиентский мир, где читается позиция; из `worlds` берутся серверные.
/// `expect_root` — rootId, запомненный при первом шаге (None — первый шаг: запомнить).
pub fn hold_once(
    mem: &dyn MemRead,
    w: &dyn MemWrite,
    lay: &EcsLayout,
    client: u64,
    worlds: &[World],
    attr: &AttrType,
    expect_root: Option<u32>,
) -> Result<Outcome, Refuse> {
    let mut pick = vec![World { base: client, kind: KIND_CLIENT }];
    pick.extend(worlds.iter().filter(|x| x.kind == ecs::KIND_SERVER && x.base != client));
    let own = own_server_player(mem, lay, &pick).map_err(Refuse::Ecs)?;
    let t = ecs::type_index(mem, lay, own.server_world, attr.ty.hash).map_err(Refuse::Ecs)?;
    let addr = ecs::component_addr(mem, lay, &own.record, t, attr.ty.size).map_err(Refuse::Ecs)?.ok_or(Refuse::NoComponent)?;
    let bytes = mem.read_vec(addr, attr.ty.size as usize).map_err(|e| Refuse::Ecs(e.into()))?;
    let AttrRead::Ok(v) = decode_attr_for(lay, &bytes, attr.slots.len()) else { return Err(Refuse::BadHeader) };
    if !v.active {
        return Err(Refuse::Inactive);
    }
    if expect_root.is_some_and(|r| r != v.root_id) {
        return Err(Refuse::RootChanged);
    }
    let (cur, max) = (v.slots[attr.current], v.slots[attr.max]);
    if !(1..=MAX_PLAUSIBLE).contains(&max) || !(0..=MAX_PLAUSIBLE).contains(&cur) {
        return Err(Refuse::BadRange);
    }
    // Новая версия игры: раскладка выведена программой — пишем, только пока сходится живая самопроверка.
    if let Some((b, a)) = attr.max_sum {
        if v.slots[b].checked_add(v.slots[a]) != Some(max) || cur > max {
            return Err(Refuse::SelfCheck);
        }
    }
    if cur >= max {
        return Ok(Outcome::Full { root_id: v.root_id, value: cur });
    }
    if attr.id == "health" && cur == 0 {
        return Ok(Outcome::Dead { root_id: v.root_id });
    }
    // Компонент не переехал: та же запись сущности по тому же адресу.
    let rec_now = ecs::entity_record_ptr(mem, lay, own.server_world, own.id).map_err(Refuse::Ecs)?;
    if rec_now != own.record_ptr || ecs::read_record(mem, lay, rec_now).map_err(Refuse::Ecs)? != own.record {
        return Err(Refuse::Torn);
    }
    let slot = addr + v.storage_offset as u64 + 4 * attr.current as u64;
    w.write(slot, &max.to_le_bytes()).map_err(Refuse::Write)?;
    // После записи: сущность всё там же? Нет — значит, она переехала в окне между проверкой и записью,
    // 4 байта могли попасть в старое место: функцию выключаем (вызвавший видит ошибку).
    let rec_after = ecs::entity_record_ptr(mem, lay, own.server_world, own.id).map_err(Refuse::Ecs)?;
    if rec_after != own.record_ptr || ecs::read_record(mem, lay, rec_after).map_err(Refuse::Ecs)? != own.record {
        return Err(Refuse::MovedDuringWrite);
    }
    Ok(Outcome::Topped { root_id: v.root_id, from: cur, to: max })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::live::attrs::decode_attr;
    use crate::live::ecs::tests::layout;
    use crate::live::ecs::{scan_worlds, KIND_SERVER};
    use crate::live::mem::SnapshotMem;
    use crate::live::synth::{Built, Synth, WorldSpec};
    use std::cell::RefCell;

    /// Запись в копию памяти; запоминает, что и куда писали.
    pub struct FakeWriter<'a> {
        pub mem: &'a RefCell<SnapshotMem>,
        pub log: RefCell<Vec<(u64, Vec<u8>)>>,
    }
    impl MemWrite for FakeWriter<'_> {
        fn write(&self, addr: u64, bytes: &[u8]) -> Result<(), MemError> {
            self.log.borrow_mut().push((addr, bytes.to_vec()));
            self.mem.borrow_mut().try_put(addr, bytes).map_err(|_| MemError::Unmapped(addr))
        }
        fn write_block(&self, addr: u64, bytes: &[u8]) -> Result<(), MemError> {
            if !matches!(bytes.len(), 12 | 24) {
                return Err(MemError::TooLarge(bytes.len()));
            }
            self.write(addr, bytes)
        }
    }

    fn stamina(cur: i32, max: i32, root: u32, flags: u8) -> Vec<u8> {
        let mut b = vec![0u8; 40];
        b[0..4].copy_from_slice(&root.to_le_bytes());
        b[4] = 8;
        b[6] = flags;
        b[7] = 8;
        for (i, v) in [cur, 0, max, 0, 0, 0, 150, max - 150].iter().enumerate() {
            b[8 + 4 * i..12 + 4 * i].copy_from_slice(&v.to_le_bytes());
        }
        b
    }

    /// Хост: клиент (свой id 2) и сервер (чужой 1 и свой 2), выносливость у обоих.
    fn host(own: Vec<u8>, other: Vec<u8>) -> (Synth, Built, Built) {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
        let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, entities: vec![(1, [10.0, 1.0, 10.0], true), (2, [500.5, 50.0, 500.0], true)], local_player: None });
        s.attach(sv.w, &sv.records[0], "stamina", &other);
        s.attach(sv.w, &sv.records[1], "stamina", &own);
        (s, c, sv)
    }

    fn st(lay: &EcsLayout) -> AttrType {
        lay.attributes.iter().find(|a| a.id == "stamina").unwrap().clone()
    }

    fn read_slots(m: &SnapshotMem, lay: &EcsLayout, sv: &Built, idx: usize) -> Vec<i32> {
        let a = st(lay);
        let t = ecs::type_index(m, lay, sv.w, a.ty.hash).unwrap();
        let rec = ecs::read_record(m, lay, sv.records[idx].1).unwrap();
        let addr = ecs::component_addr(m, lay, &rec, t, a.ty.size).unwrap().unwrap();
        let AttrRead::Ok(v) = decode_attr(&m.read_vec(addr, 40).unwrap(), 8) else { panic!() };
        v.slots
    }

    #[test]
    fn tops_up_only_own_current_slot() {
        let (s, c, sv) = host(stamina(77, 220, 0x4b6aa8b, 1), stamina(5, 300, 0x4b6aa8b, 1));
        let lay = s.lay.clone();
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        let snap = s.mem.clone();
        let out = hold_once(&snap, &w, &lay, c.w, &worlds, &st(&lay), None).unwrap();
        assert_eq!(out, Outcome::Topped { root_id: 0x4b6aa8b, from: 77, to: 220 });
        // Одна запись, 4 байта, только слот «текущее» своего игрока.
        assert_eq!(w.log.borrow().len(), 1);
        assert_eq!(w.log.borrow()[0].1, 220i32.to_le_bytes());
        let m = mem.borrow();
        assert_eq!(read_slots(&m, &lay, &sv, 1), [220, 0, 220, 0, 0, 0, 150, 70]);
        assert_eq!(read_slots(&m, &lay, &sv, 0)[0], 5, "чужой игрок не тронут");
        drop(m);
        // Уже полный — не пишем.
        let after = mem.borrow().clone();
        let w2 = FakeWriter { mem: &mem, log: RefCell::default() };
        assert_eq!(hold_once(&after, &w2, &lay, c.w, &worlds, &st(&lay), Some(0x4b6aa8b)), Ok(Outcome::Full { root_id: 0x4b6aa8b, value: 220 }));
        assert!(w2.log.borrow().is_empty());
    }

    #[test]
    fn new_game_version_writes_only_while_self_check_holds() {
        // Слоты 6/7 — Max_Base 150 и Max_Adder 70: max 220 сходится, 300 — нет.
        for (max, ok) in [(220, true), (300, false)] {
            let mut own = stamina(77, max, 0x4b6aa8b, 1);
            own[36..40].copy_from_slice(&70i32.to_le_bytes());
            let (s, c, _) = host(own, stamina(5, 300, 0x4b6aa8b, 1));
            let lay = s.lay.clone();
            let attr = AttrType { max_sum: Some((6, 7)), ..st(&lay) };
            let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
            let mem = RefCell::new(s.mem.clone());
            let w = FakeWriter { mem: &mem, log: RefCell::default() };
            let got = hold_once(&s.mem, &w, &lay, c.w, &worlds, &attr, None);
            if ok {
                assert_eq!(got, Ok(Outcome::Topped { root_id: 0x4b6aa8b, from: 77, to: 220 }));
            } else {
                assert_eq!(got, Err(Refuse::SelfCheck));
                assert!(w.log.borrow().is_empty(), "без самопроверки не пишем");
            }
        }
    }

    #[test]
    fn dead_player_is_not_healed() {
        // Здоровье: 0 из 1438 — не пишем; 5 из 1438 — дописываем.
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
        let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: None });
        let health = |cur: i32| {
            let mut b = vec![0u8; 40];
            b[0..4].copy_from_slice(&9u32.to_le_bytes());
            b[4] = 8;
            b[6] = 1;
            b[8..12].copy_from_slice(&cur.to_le_bytes());
            b[36..40].copy_from_slice(&1438i32.to_le_bytes()); // слот 7 — максимум
            b
        };
        let lay = s.lay.clone();
        let hp = lay.attributes.iter().find(|a| a.id == "health").unwrap().clone();
        for (cur, want_writes) in [(0, 0), (5, 1)] {
            s.attach(sv.w, &sv.records[0], "health", &health(cur));
            let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
            let mem = RefCell::new(s.mem.clone());
            let w = FakeWriter { mem: &mem, log: RefCell::default() };
            let out = hold_once(&s.mem, &w, &lay, c.w, &worlds, &hp, None).unwrap();
            assert_eq!(w.log.borrow().len(), want_writes, "ОЗ {cur}: {out:?}");
            if cur == 0 {
                assert_eq!(out, Outcome::Dead { root_id: 9 });
            }
        }
    }

    #[test]
    fn refusals_write_nothing() {
        let cases: Vec<(Vec<u8>, Option<u32>, Refuse)> = vec![
            (stamina(77, 220, 0x4b6aa8b, 0), None, Refuse::Inactive),
            (stamina(77, 220, 0x4b6aa8b, 1), Some(0x1234), Refuse::RootChanged),
            (stamina(77, 0, 0x4b6aa8b, 1), None, Refuse::BadRange),
            (stamina(-5, 220, 0x4b6aa8b, 1), None, Refuse::BadRange),
            (stamina(77, MAX_PLAUSIBLE + 1, 0x4b6aa8b, 1), None, Refuse::BadRange),
            ({ let mut b = stamina(77, 220, 1, 1); b[4] = 0x40; b }, None, Refuse::BadHeader),
        ];
        for (bytes, root, want) in cases {
            let (s, c, _) = host(bytes, stamina(5, 300, 1, 1));
            let lay = s.lay.clone();
            let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
            let mem = RefCell::new(s.mem.clone());
            let w = FakeWriter { mem: &mem, log: RefCell::default() };
            assert_eq!(hold_once(&s.mem, &w, &lay, c.w, &worlds, &st(&lay), root), Err(want));
            assert!(w.log.borrow().is_empty(), "{want:?}: ничего не записано");
        }
        // Нет серверного мира (в чужой игре) и нет компонента.
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
        let lay = s.lay.clone();
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        assert_eq!(hold_once(&s.mem, &w, &lay, c.w, &worlds, &st(&lay), None), Err(Refuse::Ecs(EcsError::NoServerWorld)));
        let (mut s, c, sv) = host(stamina(77, 220, 1, 1), stamina(5, 300, 1, 1));
        let arch = s.mem.read_u64(sv.records[1].1 + s.lay.record_layout).unwrap();
        let t = crate::live::synth::T_ATTR_BASE as u64 + 2; // stamina — третий в профиле
        let word = arch + (t >> 6) * 8;
        let v = s.mem.read_u64(word).unwrap();
        s.mem.put_u64(word, v & !(1 << (t & 63)));
        let worlds = scan_worlds(&s.mem, &s.lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        assert_eq!(hold_once(&s.mem, &w, &s.lay, c.w, &worlds, &st(&s.lay), None), Err(Refuse::NoComponent));
        assert!(w.log.borrow().is_empty());
    }
}
