// Часть 2 трейнера: «держать слот» — общий механизм по описанию в профиле (`reflection.slotHolds`).
// Запись данных, не патч кода: 4 байта на слот атрибута СВОЕГО игрока в серверном мире.
// Цепочка — как в `hold.rs`: свой игрок заново на каждом шаге, заголовок (активен, rootId тот же, что
// при включении), правдоподобие всех читаемых и записываемых слотов (`range`), сверка записи сущности
// до и после записи. Слоты с Max/Base/Adder/Multiplier в имени профиль писать не даёт (`profile.rs`).
// Состояние функции (`SlotState`) помнит, что мы записали и что было до нас: значение игры, которое
// отличается от нашего, считается новой базой (навык, снаряжение, перезаход). При выключении — `restore`
// возвращает «как было», если в слоте всё ещё наше значение.
use super::hold::{MemWrite, Refuse};
use crate::live::attrs::{decode_attr_for, AttrRead};
use crate::live::ecs::{self, World, KIND_CLIENT};
use crate::live::mem::MemRead;
use crate::live::player::{own_server_player, OwnServerPlayer};
use crate::live::profile::{EcsLayout, SlotHold, SlotKind, SlotTarget};

/// Память одной функции между тиками (на время подключения к игре).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SlotState {
    /// rootId, закреплённый на первом шаге.
    pub root: Option<u32>,
    /// По слотам `write`: что мы записали последним (сырые 4 байта).
    pub written: Vec<Option<u32>>,
    /// По слотам `write`: значение игры до нашей записи (база для «× k» и для восстановления).
    pub orig: Vec<Option<u32>>,
    /// «Прирост × k»: значение слота на прошлом шаге.
    pub last: Option<f64>,
    /// Функция из тех, что `restore` возвращает (см. там); для остальных возвращать нечего.
    pub restorable: bool,
}

impl SlotState {
    /// Есть что возвращать «как было»: записали значение, отличное от того, что было до нас.
    pub fn pending(&self) -> bool {
        self.restorable && self.written.iter().zip(&self.orig).any(|(w, o)| matches!((w, o), (Some(w), Some(o)) if w != o))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SlotOutcome {
    /// Всё уже как надо — не писали.
    Same { root_id: u32 },
    /// Записали `n` слотов.
    Wrote { root_id: u32, n: usize },
    /// Писать нечего: нет ввода, разовая запись упёрлась в порог, прироста нет.
    Idle { root_id: u32 },
}

impl SlotOutcome {
    pub fn root_id(&self) -> u32 {
        match *self {
            SlotOutcome::Same { root_id } | SlotOutcome::Wrote { root_id, .. } | SlotOutcome::Idle { root_id } => root_id,
        }
    }
}

fn decode(kind: SlotKind, raw: u32) -> f64 {
    match kind {
        SlotKind::I32 => raw as i32 as f64,
        SlotKind::U32 => raw as f64,
        SlotKind::F32 => f32::from_bits(raw) as f64,
    }
}

fn encode(kind: SlotKind, v: f64) -> u32 {
    match kind {
        SlotKind::I32 => v.round() as i32 as u32,
        SlotKind::U32 => v.round().max(0.0) as u32,
        SlotKind::F32 => (v as f32).to_bits(),
    }
}

/// Найденный компонент своего игрока: адрес слотов, сырые значения всех слотов, rootId.
struct Found {
    own: OwnServerPlayer,
    slots_at: u64,
    raw: Vec<u32>,
    root_id: u32,
}

fn find(mem: &dyn MemRead, lay: &EcsLayout, client: u64, worlds: &[World], h: &SlotHold, root: Option<u32>) -> Result<Found, Refuse> {
    let mut pick = vec![World { base: client, kind: KIND_CLIENT }];
    pick.extend(worlds.iter().filter(|x| x.kind == ecs::KIND_SERVER && x.base != client));
    let own = own_server_player(mem, lay, &pick).map_err(Refuse::Ecs)?;
    let t = ecs::type_index(mem, lay, own.server_world, h.ty.hash).map_err(Refuse::Ecs)?;
    let addr = ecs::component_addr(mem, lay, &own.record, t, h.ty.size).map_err(Refuse::Ecs)?.ok_or(Refuse::NoComponent)?;
    let bytes = mem.read_vec(addr, h.ty.size as usize).map_err(|e| Refuse::Ecs(e.into()))?;
    let AttrRead::Ok(v) = decode_attr_for(lay, &bytes, h.slots.len()) else { return Err(Refuse::BadHeader) };
    if !v.active {
        return Err(Refuse::Inactive);
    }
    if root.is_some_and(|r| r != v.root_id) {
        return Err(Refuse::RootChanged);
    }
    let raw: Vec<u32> = v.slots.iter().map(|&x| x as u32).collect();
    // Все слоты, которые читаем или пишем, — правдоподобны.
    let (lo, hi) = h.range;
    for i in h.write.iter().copied().chain(h.target.read_slot()) {
        let x = decode(h.kind, raw[i]);
        if !x.is_finite() || x < lo || x > hi {
            return Err(Refuse::BadRange);
        }
    }
    Ok(Found { own, slots_at: addr + v.storage_offset as u64, raw, root_id: v.root_id })
}

/// Записать (слот, сырое значение) с проверкой «сущность не переехала» до и после.
fn put(mem: &dyn MemRead, w: &dyn MemWrite, lay: &EcsLayout, f: &Found, writes: &[(usize, u32)]) -> Result<(), Refuse> {
    let rec_now = ecs::entity_record_ptr(mem, lay, f.own.server_world, f.own.id).map_err(Refuse::Ecs)?;
    if rec_now != f.own.record_ptr || ecs::read_record(mem, lay, rec_now).map_err(Refuse::Ecs)? != f.own.record {
        return Err(Refuse::Torn);
    }
    for &(slot, raw) in writes {
        w.write(f.slots_at + 4 * slot as u64, &raw.to_le_bytes()).map_err(Refuse::Write)?;
    }
    let rec_after = ecs::entity_record_ptr(mem, lay, f.own.server_world, f.own.id).map_err(Refuse::Ecs)?;
    if rec_after != f.own.record_ptr || ecs::read_record(mem, lay, rec_after).map_err(Refuse::Ecs)? != f.own.record {
        return Err(Refuse::MovedDuringWrite);
    }
    Ok(())
}

/// Один шаг функции `h`. `input` — ввод пользователя (для функций с вводом; нет — шаг пустой).
/// Разовую запись (`Add`) вызывающий делает один раз.
#[allow(clippy::too_many_arguments)]
pub fn slot_once(
    mem: &dyn MemRead,
    w: &dyn MemWrite,
    lay: &EcsLayout,
    client: u64,
    worlds: &[World],
    h: &SlotHold,
    st: &mut SlotState,
    input: Option<f64>,
) -> Result<SlotOutcome, Refuse> {
    // Модификаторы (расход, восстановление, скорость…) игра пересобирает при смене баффов, отдыха,
    // уюта: rootId у того же компонента своего игрока меняется. Это не другой атрибут — компонент
    // найден заново по типу у своего игрока, слоты проверены пределами; начинаем с новой точки
    // отсчёта (ниже: значение игры, отличное от нашего, — новая база).
    let f = match find(mem, lay, client, worlds, h, st.root) {
        Err(Refuse::RootChanged) => find(mem, lay, client, worlds, h, None)?,
        r => r?,
    };
    let root_id = f.root_id;
    st.root = Some(root_id);
    st.restorable = matches!(h.target, SlotTarget::Value(_) | SlotTarget::Input { .. } | SlotTarget::Scale { .. });
    st.written.resize(h.write.len(), None);
    st.orig.resize(h.write.len(), None);
    // Значение игры, отличное от нашего записанного, — новая база (или первое чтение).
    for (k, &slot) in h.write.iter().enumerate() {
        if st.written[k] != Some(f.raw[slot]) {
            st.orig[k] = Some(f.raw[slot]);
            st.written[k] = None;
        }
    }
    let val = |slot: usize| decode(h.kind, f.raw[slot]);
    let input = match (h.target.input_range(), input) {
        (Some((lo, hi)), Some(x)) if x.is_finite() => Some(x.clamp(lo, hi)),
        (Some(_), _) => return Ok(SlotOutcome::Idle { root_id }),
        (None, _) => None,
    };
    let mut want: Vec<(usize, f64)> = Vec::new();
    let mut gain_to = None;
    match h.target {
        SlotTarget::Slot(n) => want.extend(h.write.iter().map(|&s| (s, val(n)))),
        SlotTarget::Value(x) => want.extend(h.write.iter().map(|&s| (s, x))),
        SlotTarget::Input { max_slot, .. } => {
            let x = input.unwrap_or(0.0);
            let x = max_slot.map_or(x, |m| x.min(val(m)));
            want.extend(h.write.iter().map(|&s| (s, x)));
        }
        SlotTarget::Scale { .. } => {
            let k = input.unwrap_or(1.0);
            for (i, &s) in h.write.iter().enumerate() {
                let base = decode(h.kind, st.orig[i].unwrap_or(f.raw[s]));
                want.push((s, base * k));
            }
        }
        SlotTarget::Add { cap_slot, .. } => {
            let cap = val(cap_slot) - 1.0;
            for &s in &h.write {
                let v = val(s);
                if v < cap {
                    want.push((s, (v + input.unwrap_or(0.0).round()).min(cap)));
                }
            }
        }
        SlotTarget::GainScale { cap_slot, .. } => {
            let s = h.write[0];
            let v = val(s);
            let cap = val(cap_slot) - 1.0;
            // Прирост — только рост с прошлого шага (уровень сменился — слот упал: просто новая точка отсчёта).
            // Точка отсчёта сдвигается сразу, кроме случая «пишем»: тогда — после записи (оборвалась —
            // прирост умножится на следующем шаге).
            let x = st.last.filter(|&l| v > l && v < cap).map(|l| (l + (v - l) * input.unwrap_or(1.0)).round().min(cap));
            match x {
                Some(x) if x > v => {
                    want.push((s, x));
                    gain_to = Some(x);
                }
                _ => st.last = Some(v),
            }
        }
    }
    let (lo, hi) = h.range;
    let mut writes = Vec::new();
    for (slot, x) in want {
        if !x.is_finite() || x < lo || x > hi {
            return Err(Refuse::BadRange);
        }
        let raw = encode(h.kind, x);
        if raw != f.raw[slot] {
            writes.push((slot, raw));
        }
    }
    if writes.is_empty() {
        return Ok(if h.target.input_range().is_some() && matches!(h.target, SlotTarget::Add { .. } | SlotTarget::GainScale { .. }) {
            SlotOutcome::Idle { root_id }
        } else {
            SlotOutcome::Same { root_id }
        });
    }
    // «Наше» отмечаем до записи: если запись оборвётся на полпути, часть значений уже в игре —
    // их нельзя принять за новую базу (иначе ×k²); не дошедшие просто не совпадут и станут базой.
    for (slot, raw) in &writes {
        let k = h.write.iter().position(|s| s == slot).unwrap();
        st.written[k] = Some(*raw);
    }
    put(mem, w, lay, &f, &writes)?;
    if let Some(x) = gain_to {
        st.last = Some(x); // прирост учтён, только когда записан
    }
    Ok(SlotOutcome::Wrote { root_id, n: writes.len() })
}

/// Самопроверка раскладки опыта для подстроенного профиля (новая версия игры), только чтение. Компонент
/// своего игрока читается тем же `find`, то есть с точным размером, тремя слотами в заголовке, активным
/// флагом и правдоподобными слотами; сверх этого: порог > 0, опыт < порога, прирост в пределах профиля.
/// Сверки с `NetworkPlayerAttributes` нет: без пробы в игре неизвестно, не отстаёт ли копия и не обрезает
/// ли её `u16` большие значения.
pub fn experience_selfcheck(mem: &dyn MemRead, lay: &EcsLayout, client: u64, worlds: &[World], h: &SlotHold) -> Result<(), Refuse> {
    let (SlotTarget::Add { cap_slot, .. } | SlotTarget::GainScale { cap_slot, .. }) = h.target else { return Err(Refuse::SelfCheck) };
    if h.slots.len() != 3 || h.write.len() != 1 || h.write[0] != 0 || cap_slot != 2 {
        return Err(Refuse::SelfCheck);
    }
    let f = find(mem, lay, client, worlds, h, None)?;
    let (xp, gain, required) = (decode(h.kind, f.raw[0]), decode(h.kind, f.raw[1]), decode(h.kind, f.raw[2]));
    if !(required > 0.0) || !(xp < required) || !(0.0..=h.range.1).contains(&gain) {
        return Err(Refuse::SelfCheck);
    }
    Ok(())
}

/// Вернуть «как было» при выключении: только слоты, где всё ещё наше значение. Разовые записи и
/// «прирост × k» не возвращаются (опыт — заработанный), «равно слоту» — тоже (это просто «полный»).
pub fn restore(mem: &dyn MemRead, w: &dyn MemWrite, lay: &EcsLayout, client: u64, worlds: &[World], h: &SlotHold, st: &SlotState) -> Result<usize, Refuse> {
    if !matches!(h.target, SlotTarget::Value(_) | SlotTarget::Input { .. } | SlotTarget::Scale { .. }) {
        return Ok(0);
    }
    // rootId не сверяем (после паузы он забыт, а модификаторы игра пересобирает с новым rootId):
    // защищает проверка «в слоте всё ещё наше значение» ниже.
    let f = find(mem, lay, client, worlds, h, None)?;
    let writes: Vec<(usize, u32)> = h
        .write
        .iter()
        .enumerate()
        .filter_map(|(k, &slot)| match (st.written.get(k).copied().flatten(), st.orig.get(k).copied().flatten()) {
            (Some(ours), Some(was)) if f.raw[slot] == ours && was != ours => Some((slot, was)),
            _ => None,
        })
        .collect();
    if writes.is_empty() {
        return Ok(0);
    }
    put(mem, w, lay, &f, &writes)?;
    Ok(writes.len())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::live::ecs::tests::layout;
    use crate::live::ecs::{scan_worlds, EcsError, KIND_SERVER};
    use crate::live::mem::SnapshotMem;
    use crate::live::profile::FORBIDDEN_SLOT_PARTS;
    use crate::live::synth::{Synth, WorldSpec};
    use crate::trainer::hold::tests::FakeWriter;
    use std::cell::RefCell;

    pub fn hold(lay: &EcsLayout, id: &str) -> SlotHold {
        lay.slot_holds.iter().find(|h| h.id == id).unwrap_or_else(|| panic!("нет {id}")).clone()
    }

    /// Байты атрибута: заголовок (rootId, смещение 8, активен) и слоты.
    pub fn attr(h: &SlotHold, root: u32, vals: &[f64]) -> Vec<u8> {
        let mut b = vec![0u8; h.ty.size as usize];
        b[0..4].copy_from_slice(&root.to_le_bytes());
        b[4] = 8;
        b[6] = 1;
        b[7] = h.slots.len() as u8;
        for (i, v) in vals.iter().enumerate() {
            b[8 + 4 * i..12 + 4 * i].copy_from_slice(&encode(h.kind, *v).to_le_bytes());
        }
        b
    }

    /// Хост: клиент (свой id 2), сервер (чужой 1 и свой 2) — у обоих компонент функции `id`.
    pub struct Host {
        pub mem: RefCell<SnapshotMem>,
        pub lay: EcsLayout,
        pub client: u64,
        pub worlds: Vec<World>,
        pub h: SlotHold,
        own_at: u64,
        other_at: u64,
    }

    impl Host {
        pub fn new(id: &str, own: &[f64], other: &[f64]) -> Host {
            Host::new_with(id, own, other, false)
        }
        /// `exact` — подстроенный профиль: шаги компонентов равны их размерам, число слотов в заголовке сверяется.
        pub fn new_with(id: &str, own: &[f64], other: &[f64], exact: bool) -> Host {
            // Функции, которых нет в первом профиле (появились позже), берём из последнего.
            let mut lay = layout();
            if !lay.slot_holds.iter().any(|h| h.id == id) {
                lay.slot_holds = crate::live::profile::all().pop().unwrap().ecs.slot_holds;
            }
            let mut s = Synth::new(lay);
            s.exact = exact;
            s.lay.exact_sizes = exact;
            let ws = s.lay.world_size;
            let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
            let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, entities: vec![(1, [10.0, 1.0, 10.0], true), (2, [500.5, 50.0, 500.0], true)], local_player: None });
            let lay = s.lay.clone();
            let h = hold(&lay, id);
            s.attach(sv.w, &sv.records[0], id, &attr(&h, 7, other));
            s.attach(sv.w, &sv.records[1], id, &attr(&h, 7, own));
            let at = |s: &Synth, k: usize| {
                let t = ecs::type_index(&s.mem, &lay, sv.w, h.ty.hash).unwrap();
                let rec = ecs::read_record(&s.mem, &lay, sv.records[k].1).unwrap();
                ecs::component_addr(&s.mem, &lay, &rec, t, h.ty.size).unwrap().unwrap()
            };
            let (own_at, other_at) = (at(&s, 1), at(&s, 0));
            let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
            Host { mem: RefCell::new(s.mem), lay, client: c.w, worlds, h, own_at, other_at }
        }
        /// Число слотов в заголовке компонента своего игрока (игра добавила или убрала слот).
        pub fn poke_slot_count(&self, n: u8) {
            self.mem.borrow_mut().put(self.own_at + 7, &[n]);
        }
        pub fn vals(&self, own: bool) -> Vec<f64> {
            let at = if own { self.own_at } else { self.other_at };
            let m = self.mem.borrow();
            (0..self.h.slots.len()).map(|i| decode(self.h.kind, m.read_u32(at + 8 + 4 * i as u64).unwrap())).collect()
        }
        pub fn set(&self, slot: usize, v: f64) {
            self.mem.borrow_mut().put_u32(self.own_at + 8 + 4 * slot as u64, encode(self.h.kind, v));
        }
        /// Шаг: возвращает исход и число записей.
        pub fn step(&self, st: &mut SlotState, input: Option<f64>) -> (Result<SlotOutcome, Refuse>, usize) {
            let snap = self.mem.borrow().clone();
            let w = FakeWriter { mem: &self.mem, log: RefCell::default() };
            let r = slot_once(&snap, &w, &self.lay, self.client, &self.worlds, &self.h, st, input);
            let n = w.log.borrow().len();
            assert!(w.log.borrow().iter().all(|(_, b)| b.len() == 4), "только по 4 байта");
            (r, n)
        }
        pub fn undo(&self, st: &SlotState) -> Result<usize, Refuse> {
            let snap = self.mem.borrow().clone();
            let w = FakeWriter { mem: &self.mem, log: RefCell::default() };
            restore(&snap, &w, &self.lay, self.client, &self.worlds, &self.h, st)
        }
    }

    fn close(a: &[f64], b: &[f64]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
    }

    /// Таблица на все функции: (id, слоты своего игрока, ввод, ожидаемые слоты после шага).
    #[test]
    fn every_function_writes_only_its_slots_of_own_player() {
        let cases: &[(&str, &[f64], Option<f64>, &[f64])] = &[
            ("focus", &[12.0, 100.0], None, &[100.0, 100.0]),
            ("comfort", &[4.0], Some(30.0), &[30.0]),
            ("comfort", &[4.0], Some(999.0), &[255.0]),
            ("critChance", &[0.12, 0.05, 1.0, 0.07, 0.75, 0.0, 0.0, 0.0, 0.0], Some(0.5), &[0.5, 0.05, 1.0, 0.07, 0.75, 0.0, 0.0, 0.0, 0.0]),
            // Выше Max (слот 4) — не пишем больше Max.
            ("critChance", &[0.12, 0.05, 1.0, 0.07, 0.75, 0.0, 0.0, 0.0, 0.0], Some(1.0), &[0.75, 0.05, 1.0, 0.07, 0.75, 0.0, 0.0, 0.0, 0.0]),
            ("critDamage", &[1.5, 1.5, 1.0, 0.0, 0.0], Some(3.0), &[3.0, 1.5, 1.0, 0.0, 0.0]),
            ("damageMelee", &[1.0; 8], Some(2.0), &[2.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]),
            ("damageRanged", &[1.0; 8], Some(2.5), &[2.5, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]),
            ("damageSpell", &[1.0; 8], Some(0.01), &[0.1, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]),
            ("bowDraw", &[0.0, 1.0, 1.0, 1.0, 1.0], Some(0.5), &[0.0, 1.0, 0.5, 1.0, 1.0]),
            ("glide", &[1.0, 1.0, 0.64, 1.0, 1.0], None, &[1.0, 1.0, 0.0, 1.0, 1.0]),
            // Значения своего игрока из игры 06.12; корень и слоты Base/Adder/Multiplier не пишутся.
            ("noDamage", &[0.0, 1.0, 0.95, 0.95, 0.95, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 0.95, 1.0, 1.0], None,
                &[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0]),
            ("runSpeed", &[0.0, 1.0, 2.0, 2.3, 5.0, 8.0, 2.3, 0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 3.5, 2.0, 3.5, 1.0, 1.0], Some(2.0),
                &[0.0, 1.0, 2.0, 2.3, 10.0, 16.0, 2.3, 0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 3.5, 2.0, 3.5, 1.0, 1.0]),
            ("addXp", &[6283.0, 0.0, 7325.0], Some(500.0), &[6783.0, 0.0, 7325.0]),
            // Не выше «порог − 1»: уровень записью не меняем.
            ("addXp", &[6283.0, 0.0, 7325.0], Some(5000.0), &[7324.0, 0.0, 7325.0]),
        ];
        for &(id, own, input, want) in cases {
            let other: Vec<f64> = own.to_vec();
            let host = Host::new(id, own, &other);
            let mut st = SlotState::default();
            let (r, _) = host.step(&mut st, input);
            assert!(matches!(r, Ok(SlotOutcome::Wrote { root_id: 7, .. })), "{id}: {r:?}");
            assert!(close(&host.vals(true), want), "{id}: {:?} ≠ {want:?}", host.vals(true));
            assert!(close(&host.vals(false), own), "{id}: чужой игрок не тронут");
            // Слоты вне `write` не меняются никогда.
            for (i, (a, b)) in host.vals(true).iter().zip(own).enumerate() {
                if !host.h.write.contains(&i) {
                    assert!((a - b).abs() < 1e-6, "{id}: слот {i} тронут");
                }
            }
        }
    }

    #[test]
    fn experience_selfcheck_on_adapted_profile() {
        let check = |h: &Host| experience_selfcheck(&h.mem.borrow().clone(), &h.lay, h.client, &h.worlds, &h.h);
        for id in ["addXp", "xpMultiplier"] {
            let good = Host::new_with(id, &[6283.0, 0.0, 7325.0], &[1.0, 0.0, 9.0], true);
            assert_eq!(check(&good), Ok(()), "{id}");
            // Опыт не меньше порога, порог 0, прирост вне пределов — раскладка не та.
            for bad in [[7325.0, 0.0, 7325.0], [9000.0, 0.0, 7325.0], [0.0, 0.0, 0.0], [10.0, 200_000_000.0, 7325.0]] {
                let h = Host::new_with(id, &bad, &[1.0, 0.0, 9.0], true);
                assert_eq!(check(&h), Err(Refuse::SelfCheck), "{id} {bad:?}");
            }
            // В заголовке не три слота — слот добавили или убрали.
            for n in [2u8, 4, 0] {
                let h = Host::new_with(id, &[6283.0, 0.0, 7325.0], &[1.0, 0.0, 9.0], true);
                h.poke_slot_count(n);
                assert_eq!(check(&h), Err(Refuse::BadHeader), "{id} слотов {n}");
            }
        }
        // Запись на подстроенном профиле при хорошей раскладке идёт как обычно; при плохой — ничего.
        let h = Host::new_with("addXp", &[6283.0, 0.0, 7325.0], &[1.0, 0.0, 9.0], true);
        let mut st = SlotState::default();
        let (r, n) = h.step(&mut st, Some(500.0));
        assert!(matches!(r, Ok(SlotOutcome::Wrote { .. })) && n == 1, "{r:?}");
        let h = Host::new_with("addXp", &[6283.0, 0.0, 7325.0], &[1.0, 0.0, 9.0], true);
        h.poke_slot_count(4);
        let (r, n) = h.step(&mut SlotState::default(), Some(500.0));
        assert_eq!((r, n), (Err(Refuse::BadHeader), 0));
    }

    /// П. 14 плана 1.5 (22.12): на текущей сборке «Время натяжения лука» тем же числом пишет и подготовку
    /// заклинания (слот 3 `RangedCombat_Spell_ChargeDurationMod`); «как было» возвращает оба. В игре слот 3 не проверен.
    #[test]
    fn bow_draw_also_speeds_spell_charge_on_current_build() {
        let cur = crate::live::profile::all().into_iter().max_by_key(|p| p.steam_build).unwrap();
        let h = hold(&cur.ecs, "bowDraw");
        assert_eq!(h.write, vec![2, 3]);
        assert_eq!((h.slots[2].as_str(), h.slots[3].as_str()), ("RangedCombat_Arrow_ChargeDurationMod", "RangedCombat_Spell_ChargeDurationMod"));
        let own = [0.0, 1.0, 1.0, 0.8, 1.0];
        let mut host = Host::new("bowDraw", &own, &own);
        assert_eq!((host.h.ty.hash, host.h.ty.size), (h.ty.hash, h.ty.size));
        host.h = h;
        let mut st = SlotState::default();
        let (r, n) = host.step(&mut st, Some(0.3));
        assert!(matches!(r, Ok(SlotOutcome::Wrote { n: 2, .. })), "{r:?}");
        assert_eq!(n, 2, "лук и заклинание — по одной записи");
        assert!(close(&host.vals(true), &[0.0, 1.0, 0.3, 0.3, 1.0]), "{:?}", host.vals(true));
        assert!(close(&host.vals(false), &own), "чужой игрок не тронут");
        assert_eq!(host.step(&mut st, Some(0.3)).1, 0, "держим — без лишних записей");
        host.undo(&st).unwrap();
        assert!(close(&host.vals(true), &own), "как было: {:?}", host.vals(true));
    }

    #[test]
    fn profile_never_writes_limit_or_formula_slots() {
        let lay = layout();
        assert_eq!(lay.slot_holds.len(), 12);
        for h in &lay.slot_holds {
            assert_eq!(crate::live::ecs::fnv1a32(h.ty.name.as_bytes()), h.ty.hash, "{}", h.id);
            for &w in &h.write {
                assert!(FORBIDDEN_SLOT_PARTS.iter().all(|p| !h.slots[w].contains(p)), "{}: {}", h.id, h.slots[w]);
            }
        }
        // Профиль с записью в Max — ошибка разбора.
        let text = include_str!("../../profiles/26430625.json").replacen(r#""target": { "slot": 1 }"#, r#""target": { "value": 1 }"#, 1);
        let bad = text.replacen(r#""type": "i32", "write": [0],"#, r#""type": "i32", "write": [1],"#, 1);
        assert!(crate::live::profile::Profile::parse(&text).is_ok());
        let e = crate::live::profile::Profile::parse(&bad).unwrap_err();
        assert!(e.contains("писать нельзя"), "{e}");
    }

    #[test]
    fn steady_state_writes_nothing_and_new_game_value_becomes_base() {
        let run = [0.0, 1.0, 2.0, 2.3, 5.0, 8.0, 2.3, 0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 3.5, 2.0, 3.5, 1.0, 1.0];
        let host = Host::new("runSpeed", &run, &run);
        let mut st = SlotState::default();
        assert_eq!(host.step(&mut st, Some(2.0)).1, 2);
        // Наше значение на месте — база та же, не умножаем повторно.
        assert_eq!(host.step(&mut st, Some(2.0)), (Ok(SlotOutcome::Same { root_id: 7 }), 0));
        assert!(close(&host.vals(true)[4..6], &[10.0, 16.0]));
        // Игра сама поменяла бег (навык): 6.0 — новая база.
        host.set(4, 6.0);
        assert!(host.step(&mut st, Some(2.0)).0.is_ok());
        assert!(close(&host.vals(true)[4..6], &[12.0, 16.0]));
        // Выключили — вернули то, что было у игры.
        assert_eq!(host.undo(&st), Ok(2));
        assert!(close(&host.vals(true)[4..6], &[6.0, 8.0]));
        // Если игра уже переписала наше — не трогаем.
        let host = Host::new("glide", &[1.0, 1.0, 0.64, 1.0, 1.0], &[1.0; 5]);
        let mut st = SlotState::default();
        assert!(host.step(&mut st, None).0.is_ok());
        host.set(2, 0.5);
        assert_eq!(host.undo(&st), Ok(0));
        assert!(close(&host.vals(true), &[1.0, 1.0, 0.5, 1.0, 1.0]));
    }

    #[test]
    fn xp_multiplier_scales_only_gains_below_threshold() {
        let host = Host::new("xpMultiplier", &[1000.0, 0.0, 7325.0], &[0.0, 0.0, 7325.0]);
        let mut st = SlotState::default();
        // Первый шаг — только точка отсчёта.
        assert_eq!(host.step(&mut st, Some(3.0)), (Ok(SlotOutcome::Idle { root_id: 7 }), 0));
        // +100 опыта от игры → +300.
        host.set(0, 1100.0);
        assert_eq!(host.step(&mut st, Some(3.0)).1, 1);
        assert_eq!(host.vals(true)[0], 1300.0);
        // Наше значение на месте — прироста нет.
        assert_eq!(host.step(&mut st, Some(3.0)).1, 0);
        // Большой прирост — не выше «порог − 1».
        host.set(0, 7000.0);
        assert!(host.step(&mut st, Some(3.0)).0.is_ok());
        assert_eq!(host.vals(true)[0], 7324.0);
        // Новый уровень: опыт упал — новая точка отсчёта, не пишем.
        host.set(0, 50.0);
        host.set(2, 8348.0);
        assert_eq!(host.step(&mut st, Some(3.0)).1, 0);
        assert_eq!(host.vals(true)[0], 50.0);
        // Восстановления нет (опыт заработан).
        assert_eq!(host.undo(&st), Ok(0));
    }

    #[test]
    fn refusals_write_nothing() {
        let crit = [0.12, 0.05, 1.0, 0.07, 0.75, 0.0, 0.0, 0.0, 0.0];
        // Неправдоподобные числа: NaN, отрицательные, огромные — в записываемом или читаемом слоте.
        for (slot, v) in [(0, f64::NAN), (0, -1.0), (4, 1e9), (4, f64::INFINITY)] {
            let host = Host::new("critChance", &crit, &crit);
            host.set(slot, v);
            let mut st = SlotState::default();
            assert_eq!(host.step(&mut st, Some(0.5)), (Err(Refuse::BadRange), 0), "слот {slot} = {v}");
        }
        // Без ввода — пусто.
        let host = Host::new("critChance", &crit, &crit);
        let mut st = SlotState::default();
        assert_eq!(host.step(&mut st, None), (Ok(SlotOutcome::Idle { root_id: 7 }), 0));
        // rootId сменился (игра пересобрала модификатор при смене баффа) — не отказ: тот же компонент
        // своего игрока, новая точка отсчёта.
        let mut st = SlotState { root: Some(0x1234), ..Default::default() };
        assert!(host.step(&mut st, Some(0.5)).0.is_ok());
        assert_eq!(st.root, Some(7));
        // Неактивный атрибут, плохой заголовок.
        for (at, byte, want) in [(6u64, 0u8, Refuse::Inactive), (4, 0x40, Refuse::BadHeader)] {
            let host = Host::new("focus", &[12.0, 100.0], &[12.0, 100.0]);
            host.mem.borrow_mut().put_u8(host.own_at + at, byte);
            assert_eq!(host.step(&mut SlotState::default(), None), (Err(want), 0));
        }
        // «База × k» вне range — отказ, а не запись мусора.
        let mut run = [1.0; 18];
        run[4] = 900.0;
        let host = Host::new("runSpeed", &run, &run);
        assert_eq!(host.step(&mut SlotState::default(), Some(3.0)), (Err(Refuse::BadRange), 0));
        // Опыт уже у порога — разовая запись ничего не делает.
        let host = Host::new("addXp", &[7324.0, 0.0, 7325.0], &[0.0, 0.0, 7325.0]);
        assert_eq!(host.step(&mut SlotState::default(), Some(100.0)), (Ok(SlotOutcome::Idle { root_id: 7 }), 0));
        // Нет серверного мира — отказ из цепочки поиска.
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
        let lay = s.lay.clone();
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mem = RefCell::new(s.mem.clone());
        let w = FakeWriter { mem: &mem, log: RefCell::default() };
        let h = hold(&lay, "focus");
        assert_eq!(slot_once(&s.mem, &w, &lay, c.w, &worlds, &h, &mut SlotState::default(), None), Err(Refuse::Ecs(EcsError::NoServerWorld)));
        assert!(w.log.borrow().is_empty());
    }
}
