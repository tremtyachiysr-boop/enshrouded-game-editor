// Позиция и курс своего игрока из клиентского мира: LocalPlayerData → id сущности → карта сущностей →
// запись → архетип → CurrentTransform. Защита от «рваных» чтений (запись сущности перечитывается)
// и фильтр правдоподобия (пределы карты, не (0,0), скачок >150 м — только после подтверждения).
use super::ecs::{self, EcsError, EntityRecord};
use super::mem::MemRead;
use super::profile::EcsLayout;

/// Пределы мира с запасом (карта 0…10240 м).
pub const XZ_MIN: f64 = -200.0;
pub const XZ_MAX: f64 = 10440.0;
pub const Y_MIN: f64 = -500.0;
pub const Y_MAX: f64 = 3000.0;
/// Скачок между соседними принятыми кадрами, после которого нужен второй кадр-подтверждение.
pub const JUMP_M: f64 = 150.0;
/// Насколько второй кадр может отличаться от первого, чтобы подтвердить скачок.
pub const CONFIRM_M: f64 = 30.0;

/// Размер `ecs::CurrentTransform` (WorldTransform: три int64, кватернион, масштаб).
const TRANSFORM_SIZE: usize = 56;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    /// Метры (int64 / 2^32).
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Курс в радианах: atan2 от направления «вперёд = +Z» (уточнить живьём).
    pub yaw: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reject {
    Ecs(EcsError),
    /// Самоссылки мира не сходятся или вид не клиентский: мир пропал. Нужен новый скан.
    WorldLost,
    /// У сущности нет CurrentTransform.
    NoTransform,
    /// Запись сущности изменилась между чтениями — кадр выброшен.
    Torn,
    /// Координаты вне мира, (0,0) или не числа.
    Implausible,
    /// Кватернион не единичный.
    BadRotation,
    /// Скачок больше JUMP_M — ждём подтверждения следующим кадром.
    JumpPending,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Frame {
    Accepted(Position),
    /// LocalPlayerData есть, но id 0 или вне 1…64: игрок ещё не в мире.
    InMenu,
    Rejected(Reject),
}

#[derive(Clone, Copy, Debug)]
struct Cache {
    idx: usize,
    lpd: u64,
    t: u16,
}

/// Читатель позиции для одного клиентского мира. Синглтон и индекс типа кэшируются на жизнь мира.
pub struct PositionReader {
    world: u64,
    cache: Option<Cache>,
    last: Option<Position>,
    pending: Option<Position>,
}

fn dist(a: &Position, b: &Position) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt()
}

/// Курс из кватерниона (x, y, z, w): направление q·(0,0,1) = (2(xz+wy), …, 1−2(x²+y²)).
pub fn yaw_from_quat(q: [f32; 4]) -> f64 {
    let [x, y, z, w] = q.map(|v| v as f64);
    (2.0 * (x * z + w * y)).atan2(1.0 - 2.0 * (x * x + y * y))
}

/// Разбор 56 байт CurrentTransform. None — мусор (не числа, кватернион не единичный).
pub fn decode_transform(b: &[u8]) -> Result<Position, Reject> {
    if b.len() < TRANSFORM_SIZE {
        return Err(Reject::Implausible);
    }
    let i = |o: usize| i64::from_le_bytes(b[o..o + 8].try_into().unwrap_or([0; 8]));
    let f = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap_or([0; 4]));
    let (rx, ry, rz) = (i(0), i(8), i(16));
    let q = [f(24), f(28), f(32), f(36)];
    let norm: f32 = q.iter().map(|v| v * v).sum();
    if !norm.is_finite() || !(0.9..=1.1).contains(&norm) {
        return Err(Reject::BadRotation);
    }
    if rx == 0 && rz == 0 {
        return Err(Reject::Implausible);
    }
    let k = 4294967296.0;
    let p = Position { x: rx as f64 / k, y: ry as f64 / k, z: rz as f64 / k, yaw: yaw_from_quat(q) };
    let ok = (XZ_MIN..=XZ_MAX).contains(&p.x) && (XZ_MIN..=XZ_MAX).contains(&p.z) && (Y_MIN..=Y_MAX).contains(&p.y);
    if ok {
        Ok(p)
    } else {
        Err(Reject::Implausible)
    }
}

impl PositionReader {
    pub fn new(client_world: u64) -> PositionReader {
        PositionReader { world: client_world, cache: None, last: None, pending: None }
    }

    pub fn world(&self) -> u64 {
        self.world
    }

    /// Забыть всё: кэш синглтона и типа, последнюю позицию и ожидание скачка.
    fn reset(&mut self) {
        self.cache = None;
        self.last = None;
        self.pending = None;
    }

    /// Синглтон и индекс типа. Кэш действует, только пока запись массива синглтонов та же
    /// (тот же номер, хеш имени и указатель) — проверяется на каждом тике. Иначе ищем заново,
    /// а если объект сменился — история позиции сбрасывается.
    fn cached(&mut self, mem: &dyn MemRead, lay: &EcsLayout) -> Result<(u64, u16), EcsError> {
        if let Some(c) = self.cache {
            if ecs::singleton_entry_is(mem, lay, self.world, c.idx, &lay.local_player_data, c.lpd)? {
                return Ok((c.lpd, c.t));
            }
            self.reset();
        }
        let (idx, lpd) = ecs::find_singleton_entry(mem, lay, self.world, &lay.local_player_data)?;
        let t = ecs::type_index(mem, lay, self.world, lay.current_transform.hash)?;
        self.cache = Some(Cache { idx, lpd, t });
        Ok((lpd, t))
    }

    fn record(&self, mem: &dyn MemRead, lay: &EcsLayout, id: u32) -> Result<(u64, EntityRecord), EcsError> {
        let p = ecs::entity_record_ptr(mem, lay, self.world, id)?;
        Ok((p, ecs::read_record(mem, lay, p)?))
    }

    /// Один кадр: проверить мир, пройти цепочку, проверить и отфильтровать.
    /// Любой отказ сбрасывает ожидание скачка; потеря мира и меню сбрасывают всё.
    pub fn tick(&mut self, mem: &dyn MemRead, lay: &EcsLayout) -> Frame {
        if ecs::check_world(mem, lay, self.world, ecs::KIND_CLIENT).is_err() {
            self.reset();
            return Frame::Rejected(Reject::WorldLost);
        }
        match self.read_raw(mem, lay) {
            Ok(None) => {
                self.reset();
                Frame::InMenu
            }
            Ok(Some(p)) => self.filter(p),
            Err(r) => {
                self.pending = None;
                if matches!(r, Reject::Ecs(_) | Reject::NoTransform) {
                    self.reset(); // мир мог пересобраться — в следующий раз найти заново
                }
                Frame::Rejected(r)
            }
        }
    }

    fn read_raw(&mut self, mem: &dyn MemRead, lay: &EcsLayout) -> Result<Option<Position>, Reject> {
        let (lpd, t) = self.cached(mem, lay).map_err(Reject::Ecs)?;
        let id = mem.read_u32(lpd + lay.local_player_entity_id).map_err(|e| Reject::Ecs(e.into()))?;
        if id == 0 || id > ecs::max_player_id(lay) {
            return Ok(None);
        }
        let (p1, r1) = self.record(mem, lay, id).map_err(Reject::Ecs)?;
        let bytes = read_transform(mem, lay, &r1, t)?;
        // Перечитать id и запись: изменились — компонент мог переехать, кадр выбрасываем.
        let id2 = mem.read_u32(lpd + lay.local_player_entity_id).map_err(|e| Reject::Ecs(e.into()))?;
        match self.record(mem, lay, id) {
            Ok((p2, r2)) if id2 == id && p2 == p1 && r2 == r1 => {}
            _ => return Err(Reject::Torn),
        }
        decode_transform(&bytes).map(Some)
    }

    fn filter(&mut self, p: Position) -> Frame {
        if let Some(last) = self.last {
            if dist(&p, &last) > JUMP_M {
                let confirmed = self.pending.is_some_and(|q| dist(&p, &q) <= CONFIRM_M);
                if !confirmed {
                    self.pending = Some(p);
                    return Frame::Rejected(Reject::JumpPending);
                }
            }
        }
        self.pending = None;
        self.last = Some(p);
        Frame::Accepted(p)
    }
}

/// 56 байт CurrentTransform сущности (одним чтением).
fn read_transform(mem: &dyn MemRead, lay: &EcsLayout, rec: &EntityRecord, t: u16) -> Result<Vec<u8>, Reject> {
    let addr = ecs::component_addr(mem, lay, rec, t, TRANSFORM_SIZE as u64)
        .map_err(Reject::Ecs)?
        .ok_or(Reject::NoTransform)?;
    mem.read_vec(addr, TRANSFORM_SIZE).map_err(|e| Reject::Ecs(e.into()))
}

/// Насколько позиция своего игрока может различаться в клиентском и серверном мирах
/// (предсказание клиента против сервера у хоста). Больше — это не одна сессия.
pub const SAME_PLAYER_M: f64 = 10.0;

/// Свой игрок в серверном мире (для записи, этап 4+).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OwnServerPlayer {
    pub id: u32,
    pub server_world: u64,
    pub record_ptr: u64,
    pub record: EntityRecord,
    pub position: Position,
}

/// Найти своего игрока в серверном мире. Все переданные миры заново подтверждаются (вид берётся
/// из памяти, а не из скана); нужен ровно один клиентский и ровно один серверный мир.
/// Id берётся из LocalPlayerData клиентского мира; в серверном мире у сущности должен быть PlayerState,
/// а позиция в обоих мирах — совпадать в пределах SAME_PLAYER_M (иначе это не одна сессия:
/// например, устаревший серверный мир после перехода в чужую игру). В конце id, запись и миры
/// перепроверяются. Любое сомнение — ошибка; чужих игроков не берём.
pub fn own_server_player(mem: &dyn MemRead, lay: &EcsLayout, worlds: &[ecs::World]) -> Result<OwnServerPlayer, EcsError> {
    let live: Vec<ecs::World> = worlds.iter().filter_map(|w| ecs::confirm_world(mem, lay, w.base).ok()).collect();
    let pick = |kind: u8, none: EcsError| -> Result<u64, EcsError> {
        let mut it = live.iter().filter(|w| w.kind == kind);
        match (it.next(), it.next()) {
            (Some(w), None) => Ok(w.base),
            (None, _) => Err(none),
            _ => Err(EcsError::Ambiguous),
        }
    };
    let client = pick(ecs::KIND_CLIENT, EcsError::BadWorld)?;
    let server = pick(ecs::KIND_SERVER, EcsError::NoServerWorld)?;

    let (_, lpd) = ecs::find_singleton_entry(mem, lay, client, &lay.local_player_data)?;
    let id = mem.read_u32(lpd + lay.local_player_entity_id)?;
    if id == 0 || id > ecs::max_player_id(lay) {
        return Err(EcsError::NotFound);
    }
    let pos_in = |w: u64| -> Result<(u64, EntityRecord, Position), EcsError> {
        let p = ecs::entity_record_ptr(mem, lay, w, id)?;
        let rec = ecs::read_record(mem, lay, p)?;
        let t = ecs::type_index(mem, lay, w, lay.current_transform.hash)?;
        let b = read_transform(mem, lay, &rec, t).map_err(|_| EcsError::NotFound)?;
        let pos = decode_transform(&b).map_err(|_| EcsError::Mismatch)?;
        Ok((p, rec, pos))
    };
    let (_, _, cpos) = pos_in(client)?;
    let (sp, srec, spos) = pos_in(server)?;
    let ps = ecs::type_index(mem, lay, server, lay.player_state.hash)?;
    if !ecs::has_component(mem, lay, &srec, ps)? {
        return Err(EcsError::NotFound);
    }
    if dist(&cpos, &spos) > SAME_PLAYER_M {
        return Err(EcsError::Mismatch);
    }
    // Перепроверка: миры живы, id и запись не изменились.
    ecs::check_world(mem, lay, client, ecs::KIND_CLIENT)?;
    ecs::check_world(mem, lay, server, ecs::KIND_SERVER)?;
    let id2 = mem.read_u32(lpd + lay.local_player_entity_id)?;
    let sp2 = ecs::entity_record_ptr(mem, lay, server, id)?;
    if id2 != id || sp2 != sp || ecs::read_record(mem, lay, sp2)? != srec {
        return Err(EcsError::Torn);
    }
    Ok(OwnServerPlayer { id, server_world: server, record_ptr: sp, record: srec, position: spos })
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::ecs::tests::layout;
    use crate::live::ecs::{scan_worlds, KIND_CLIENT};
    use crate::live::mem::MemRead;
    use crate::live::synth::{raw_pos, Synth, WorldSpec};

    const WB: u64 = 0x10_0000_0000;

    fn one_player(pos: [f64; 3]) -> (Synth, crate::live::synth::Built) {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let b = s.world(
            WB,
            ws,
            0,
            &WorldSpec { kind: KIND_CLIENT, entities: vec![(7, [1.0, 2.0, 3.0], false), (3, pos, true)], local_player: Some(3) },
        );
        (s, b)
    }

    fn accepted(f: Frame) -> Position {
        match f {
            Frame::Accepted(p) => p,
            other => panic!("ожидался принятый кадр, получено {other:?}"),
        }
    }

    #[test]
    fn full_chain_from_scan_to_position() {
        let (s, b) = one_player([3664.0, 120.5, 3556.25]);
        let worlds = scan_worlds(&s.mem, &s.lay, 1 << 20).unwrap();
        assert_eq!(worlds.len(), 1);
        assert_eq!(worlds[0].base, b.w);
        assert_eq!(worlds[0].kind, KIND_CLIENT);
        let mut r = PositionReader::new(worlds[0].base);
        let p = accepted(r.tick(&s.mem, &s.lay));
        assert!((p.x - 3664.0).abs() < 1e-6 && (p.y - 120.5).abs() < 1e-6 && (p.z - 3556.25).abs() < 1e-6);
        // Поворот на 90° вокруг Y: «вперёд» смотрит на +X, курс = π/2.
        assert!((p.yaw - std::f64::consts::FRAC_PI_2).abs() < 1e-5, "yaw {}", p.yaw);
    }

    #[test]
    fn player_id_zero_or_too_big_is_menu() {
        for id in [0u32, 65, u32::MAX] {
            let (mut s, b) = one_player([100.0, 10.0, 100.0]);
            s.mem.put_u32(b.lpd + s.lay.local_player_entity_id, id);
            let mut r = PositionReader::new(b.w);
            assert_eq!(r.tick(&s.mem, &s.lay), Frame::InMenu, "id {id}");
        }
    }

    #[test]
    fn missing_singleton_or_entity() {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let b = s.world(WB, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(3, [5.0, 5.0, 5.0], true)], local_player: None });
        let mut r = PositionReader::new(b.w);
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::Ecs(EcsError::NotFound)));

        // Игрок указывает на id, которого нет в карте сущностей.
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        s.mem.put_u32(b.lpd + s.lay.local_player_entity_id, 9);
        let mut r = PositionReader::new(b.w);
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::Ecs(EcsError::NotFound)));
    }

    #[test]
    fn empty_entity_map() {
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        s.mem.put_u32(b.entity_map + s.lay.hash_map.count, 0);
        let mut r = PositionReader::new(b.w);
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::Ecs(EcsError::NotFound)));
    }

    #[test]
    fn full_or_garbage_entity_map() {
        // Все ячейки заняты, нужного ключа нет — ограниченное число проб, не зависание.
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        let occ = s.mem.read_u64(b.entity_map + s.lay.hash_map.occupancy).unwrap();
        s.mem.put_u64(occ, u64::MAX);
        s.mem.put_u32(b.lpd + s.lay.local_player_entity_id, 50);
        let mut r = PositionReader::new(b.w);
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::Ecs(EcsError::ProbeLimit)));

        // Мусорная ёмкость.
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        s.mem.put_u64(b.entity_map + s.lay.hash_map.capacity, 0xDEAD_BEEF);
        let mut r = PositionReader::new(b.w);
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::Ecs(EcsError::BadTable)));

        // Мусорный указатель на запись сущности.
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        let vals = s.mem.read_u64(b.entity_map + s.lay.hash_map.values).unwrap();
        for i in 0..64 {
            s.mem.put_u64(vals + i * 8, 0x42);
        }
        let mut r = PositionReader::new(b.w);
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::Ecs(EcsError::BadPointer(0x42))));

        // Указатель правдоподобный, но в никуда.
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        let vals = s.mem.read_u64(b.entity_map + s.lay.hash_map.values).unwrap();
        for i in 0..64 {
            s.mem.put_u64(vals + i * 8, 0x7000_0000_0000);
        }
        let mut r = PositionReader::new(b.w);
        assert!(matches!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::Ecs(EcsError::Mem(_)))));
    }

    #[test]
    fn bad_stride_index_and_type() {
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        let lay = s.lay.clone();
        let rec = b.records[1].1;
        let arch = s.mem.read_u64(rec + lay.record_layout).unwrap();
        // Шаг меньше размера компонента.
        s.mem.put_u16(arch + lay.arch_strides + 2 * crate::live::synth::T_TRANSFORM as u64, 8);
        let mut r = PositionReader::new(b.w);
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::Ecs(EcsError::BadStride(8))));
        // Нулевой шаг.
        s.mem.put_u16(arch + lay.arch_strides + 2 * crate::live::synth::T_TRANSFORM as u64, 0);
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::Ecs(EcsError::BadStride(0))));

        // Огромный индекс в чанке.
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        s.mem.put_u32(b.records[1].1 + lay.record_index, 0xFFFF_FFF0);
        let mut r = PositionReader::new(b.w);
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::Ecs(EcsError::BadChunkIndex(0xFFFF_FFF0))));

        // Индекс указывает на чужие (пустые) байты: нулевой кватернион.
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        s.mem.put_u32(b.records[1].1 + lay.record_index, 40);
        let mut r = PositionReader::new(b.w);
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::BadRotation));

        // Индекс типа в реестре вне раскладки архетипа.
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        let vals = s.mem.read_u64(b.type_map_ct + lay.hash_map.values).unwrap();
        for i in 0..16 {
            s.mem.put_u16(vals + i * 2, 5000);
        }
        let mut r = PositionReader::new(b.w);
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::Ecs(EcsError::BadTypeIndex(5000))));

        // Бит типа в архетипе не стоит — компонента нет.
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        let arch = s.mem.read_u64(b.records[1].1 + lay.record_layout).unwrap();
        s.mem.put_u64(arch, 0);
        let mut r = PositionReader::new(b.w);
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::NoTransform));
    }

    /// Обёртка: как только прочитан компонент по адресу `switch_on`, дальше отдаёт «изменённую» память
    /// (как будто игра пересобрала чанк между чтением компонента и перечитыванием записи).
    struct Tearing<'a> {
        inner: &'a crate::live::mem::SnapshotMem,
        alt: crate::live::mem::SnapshotMem,
        switched: std::cell::Cell<bool>,
        switch_on: u64,
    }
    impl MemRead for Tearing<'_> {
        fn read(&self, addr: u64, buf: &mut [u8]) -> Result<(), crate::live::mem::MemError> {
            let r = if self.switched.get() { self.alt.read(addr, buf) } else { self.inner.read(addr, buf) };
            if addr == self.switch_on {
                self.switched.set(true);
            }
            r
        }
        fn regions(&self) -> Vec<crate::live::mem::Region> {
            self.inner.regions()
        }
    }

    #[test]
    fn torn_read_is_dropped() {
        let (s, b) = one_player([100.0, 10.0, 100.0]);
        let mut alt = s.mem.clone();
        assert_eq!(s.mem.read_u32(b.records[1].1 + s.lay.record_index).unwrap(), 2);
        alt.put_u32(b.records[1].1 + s.lay.record_index, 1); // сущность переехала в другую строку чанка
        let t = Tearing { inner: &s.mem, alt: alt.clone(), switched: false.into(), switch_on: b.records[1].2 };
        let mut r = PositionReader::new(b.w);
        assert_eq!(r.tick(&t, &s.lay), Frame::Rejected(Reject::Torn));
        // Запись переехала на другой адрес в карте сущностей — тоже «рваное».
        let mut alt2 = s.mem.clone();
        let vals = s.mem.read_u64(b.entity_map + s.lay.hash_map.values).unwrap();
        for i in 0..64 {
            if s.mem.read_u64(vals + i * 8).unwrap() == b.records[1].1 {
                alt2.put_u64(vals + i * 8, b.records[0].1);
            }
        }
        let t2 = Tearing { inner: &s.mem, alt: alt2, switched: false.into(), switch_on: b.records[1].2 };
        let mut r = PositionReader::new(b.w);
        assert_eq!(r.tick(&t2, &s.lay), Frame::Rejected(Reject::Torn));
        // Без изменений — кадр принят.
        let mut r = PositionReader::new(b.w);
        accepted(r.tick(&s.mem, &s.lay));
    }
    #[test]
    fn implausible_coordinates() {
        for pos in [[0.0, 10.0, 0.0], [-5000.0, 10.0, 100.0], [100.0, 10.0, 20000.0], [100.0, 9000.0, 100.0], [100.0, -900.0, 100.0]] {
            let (s, b) = one_player(pos);
            let mut r = PositionReader::new(b.w);
            assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::Implausible), "{pos:?}");
        }
    }

    #[test]
    fn jump_needs_confirmation() {
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        let tr = b.records[1].2;
        let mut r = PositionReader::new(b.w);
        accepted(r.tick(&s.mem, &s.lay));
        // Обычное движение.
        s.mem.put(tr, &raw_pos(110.0).to_le_bytes());
        assert!((accepted(r.tick(&s.mem, &s.lay)).x - 110.0).abs() < 1e-6);
        // Одиночный выброс на 5 км — не принят, потом вернулись — принято.
        s.mem.put(tr, &raw_pos(5110.0).to_le_bytes());
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::JumpPending));
        s.mem.put(tr, &raw_pos(111.0).to_le_bytes());
        assert!((accepted(r.tick(&s.mem, &s.lay)).x - 111.0).abs() < 1e-6);
        // Настоящий телепорт: два кадра подряд там же — принят со второго.
        s.mem.put(tr, &raw_pos(6000.0).to_le_bytes());
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::JumpPending));
        s.mem.put(tr, &raw_pos(6002.0).to_le_bytes());
        assert!((accepted(r.tick(&s.mem, &s.lay)).x - 6002.0).abs() < 1e-6);
    }

    #[test]
    fn world_is_rechecked_every_tick() {
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        let mut r = PositionReader::new(b.w);
        accepted(r.tick(&s.mem, &s.lay));
        // Мир разрушен (самоссылка затёрта), остальная память цела — позиция больше не принимается.
        let (at, _) = s.lay.self_pointers[2];
        s.mem.put_u64(b.w + at, 0);
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::WorldLost));
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::WorldLost));
        // Вид мира сменился (не клиентский) — тоже отказ.
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        let mut r = PositionReader::new(b.w);
        accepted(r.tick(&s.mem, &s.lay));
        s.mem.put_u8(b.w + s.lay.kind, 0);
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::WorldLost));
    }

    #[test]
    fn singleton_moved_is_noticed() {
        // Выход в меню и вход: LocalPlayerData пересоздан по другому адресу, старый объект читается
        // и содержит id другой сущности. Должны взять новый, а не старый.
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        let lay = s.lay.clone();
        let mut r = PositionReader::new(b.w);
        assert!((accepted(r.tick(&s.mem, &s.lay)).x - 100.0).abs() < 1e-6);
        let new_lpd = s.alloc(0x40);
        s.mem.put_u32(new_lpd + lay.local_player_entity_id, 3);
        s.mem.put_u32(b.lpd + lay.local_player_entity_id, 7); // старый объект: чужой id
        let arr = s.mem.read_u64(b.w + lay.singleton_array).unwrap();
        s.mem.put_u64(arr + lay.singleton_stride + lay.singleton_ptr, new_lpd);
        assert!((accepted(r.tick(&s.mem, &s.lay)).x - 100.0).abs() < 1e-6);
    }

    #[test]
    fn menu_resets_history() {
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        let tr = b.records[1].2;
        let mut r = PositionReader::new(b.w);
        accepted(r.tick(&s.mem, &s.lay));
        s.mem.put_u32(b.lpd + s.lay.local_player_entity_id, 0);
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::InMenu);
        // Новый вход в мир в другом месте: первый кадр принимается сразу (истории нет).
        s.mem.put_u32(b.lpd + s.lay.local_player_entity_id, 3);
        s.mem.put(tr, &raw_pos(7000.0).to_le_bytes());
        assert!((accepted(r.tick(&s.mem, &s.lay)).x - 7000.0).abs() < 1e-6);
    }

    #[test]
    fn pending_jump_dropped_after_rejects() {
        let (mut s, b) = one_player([100.0, 10.0, 100.0]);
        let tr = b.records[1].2;
        let mut r = PositionReader::new(b.w);
        accepted(r.tick(&s.mem, &s.lay));
        s.mem.put(tr, &raw_pos(6000.0).to_le_bytes());
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::JumpPending));
        // Отказ между кадрами (неправдоподобные координаты) — ожидание скачка сбрасывается.
        s.mem.put(tr, &raw_pos(99999.0).to_le_bytes());
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::Implausible));
        s.mem.put(tr, &raw_pos(6001.0).to_le_bytes());
        assert_eq!(r.tick(&s.mem, &s.lay), Frame::Rejected(Reject::JumpPending));
        s.mem.put(tr, &raw_pos(6002.0).to_le_bytes());
        assert!((accepted(r.tick(&s.mem, &s.lay)).x - 6002.0).abs() < 1e-6);
    }

    /// Клиентский мир (свой игрок id 2) и серверный (игроки 1, 2, 3).
    fn host_worlds(server_pos_of_2: [f64; 3]) -> (Synth, crate::live::synth::Built, crate::live::synth::Built) {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let c = s.world(WB, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
        let sv = s.world(
            0x20_0000_0000,
            ws,
            0,
            &WorldSpec {
                kind: ecs::KIND_SERVER,
                entities: vec![(1, [10.0, 1.0, 10.0], true), (2, server_pos_of_2, true), (3, [900.0, 9.0, 900.0], true), (900, [5.0; 3], false)],
                local_player: None,
            },
        );
        (s, c, sv)
    }

    fn worlds_of(s: &Synth) -> Vec<ecs::World> {
        scan_worlds(&s.mem, &s.lay, 1 << 20).unwrap()
    }

    #[test]
    fn own_server_player_found() {
        let (s, _c, sv) = host_worlds([501.0, 50.0, 500.5]);
        let ws = worlds_of(&s);
        assert_eq!(ecs::player_ids(&s.mem, &s.lay, sv.w), Ok(vec![1, 2, 3]));
        let o = own_server_player(&s.mem, &s.lay, &ws).unwrap();
        assert_eq!((o.id, o.server_world, o.record_ptr), (2, sv.w, sv.records[1].1));
        assert!((o.position.x - 501.0).abs() < 1e-6);
    }

    #[test]
    fn stale_server_world_is_not_ours() {
        // Сервер от прошлой игры: у сущности 2 другая позиция — это не наш игрок.
        let (s, _, _) = host_worlds([3000.0, 50.0, 3000.0]);
        assert_eq!(own_server_player(&s.mem, &s.lay, &worlds_of(&s)).map(|o| o.id), Err(EcsError::Mismatch));
    }

    #[test]
    fn own_server_player_refusals() {
        // Серверный мир разрушен после скана: список устарел, мир заново не подтверждается.
        let (mut s, _, sv) = host_worlds([500.0, 50.0, 500.0]);
        let ws = worlds_of(&s);
        s.mem.put_u64(sv.w + s.lay.self_pointers[1].0, 0);
        assert_eq!(own_server_player(&s.mem, &s.lay, &ws).map(|o| o.id), Err(EcsError::NoServerWorld));
        // Вид в памяти сменился, а в списке старый — берём вид из памяти.
        let (mut s, _, sv) = host_worlds([500.0, 50.0, 500.0]);
        let ws = worlds_of(&s);
        s.mem.put_u8(sv.w + s.lay.kind, KIND_CLIENT);
        assert_eq!(own_server_player(&s.mem, &s.lay, &ws).map(|o| o.id), Err(EcsError::Ambiguous));
        // Только клиентский мир (присоединились к чужому).
        let (s, b) = one_player([100.0, 10.0, 100.0]);
        let _ = b;
        assert_eq!(own_server_player(&s.mem, &s.lay, &worlds_of(&s)).map(|o| o.id), Err(EcsError::NoServerWorld));
        // Два серверных мира.
        let (mut s, _, _) = host_worlds([500.0, 50.0, 500.0]);
        let ws0 = s.lay.world_size;
        s.world(0x30_0000_0000, ws0, 0, &WorldSpec { kind: ecs::KIND_SERVER, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: None });
        assert_eq!(own_server_player(&s.mem, &s.lay, &worlds_of(&s)).map(|o| o.id), Err(EcsError::Ambiguous));
        // Своего id в серверном мире нет.
        let (mut s, c, _) = host_worlds([500.0, 50.0, 500.0]);
        s.mem.put_u32(c.lpd + s.lay.local_player_entity_id, 7);
        assert!(own_server_player(&s.mem, &s.lay, &worlds_of(&s)).is_err());
        // id вне 1…64.
        s.mem.put_u32(c.lpd + s.lay.local_player_entity_id, 0);
        assert_eq!(own_server_player(&s.mem, &s.lay, &worlds_of(&s)).map(|o| o.id), Err(EcsError::NotFound));
        // У сущности в серверном мире нет PlayerState.
        let (mut s, _, sv) = host_worlds([500.0, 50.0, 500.0]);
        let arch = s.mem.read_u64(sv.records[1].1 + s.lay.record_layout).unwrap();
        let word = arch + (crate::live::synth::T_PLAYER_STATE as u64 >> 6) * 8;
        let v = s.mem.read_u64(word).unwrap();
        s.mem.put_u64(word, v & !(1 << (crate::live::synth::T_PLAYER_STATE & 63)));
        assert_eq!(own_server_player(&s.mem, &s.lay, &worlds_of(&s)).map(|o| o.id), Err(EcsError::NotFound));
    }

    #[test]
    fn fixture_records_only_fields_and_replays() {
        use crate::live::mem::{RecordingMem, SnapshotMem};
        use crate::live::synth::NICK;
        let (s, b) = one_player([3664.0, 120.5, 3556.25]);
        let rec = RecordingMem::new(s.mem.clone());
        let worlds = scan_worlds(rec.inner(), &s.lay, 1 << 20).unwrap(); // скан — мимо записи
        let mut r = PositionReader::new(worlds[0].base);
        let p = accepted(r.tick(&rec, &s.lay));
        accepted(r.tick(&rec, &s.lay));
        let snap = rec.into_snapshot().unwrap();
        assert!(snap.total_bytes() < 4096, "фикстура {} байт", snap.total_bytes());
        let json = snap.to_json().unwrap();
        // Ни имён синглтонов из записей, ни «ника» рядом с объектом игрока.
        let hex = |t: &str| t.bytes().map(|c| format!("{c:02x}")).collect::<String>();
        for t in [NICK, s.lay.local_player_data.as_str(), "ServerPlayers"] {
            assert!(!json.contains(&hex(t)), "в фикстуре {t}");
        }
        // Повтор по фикстуре даёт ту же позицию.
        let back = SnapshotMem::from_json(&json).unwrap();
        let mut r2 = PositionReader::new(b.w);
        assert_eq!(r2.tick(&back, &s.lay), Frame::Accepted(p));
    }

    #[test]
    fn decode_rejects_garbage() {
        assert_eq!(decode_transform(&[0u8; 10]), Err(Reject::Implausible));
        let mut b = [0u8; 56];
        b[0..8].copy_from_slice(&raw_pos(10.0).to_le_bytes());
        b[24..28].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(decode_transform(&b), Err(Reject::BadRotation));
        b[24..28].copy_from_slice(&0.0f32.to_le_bytes());
        b[36..40].copy_from_slice(&1.0f32.to_le_bytes());
        assert!(decode_transform(&b).is_ok());
        b[36..40].copy_from_slice(&3.0f32.to_le_bytes());
        assert_eq!(decode_transform(&b), Err(Reject::BadRotation));
        // Курс: единичный кватернион — смотрим на +Z, курс 0.
        assert!(yaw_from_quat([0.0, 0.0, 0.0, 1.0]).abs() < 1e-9);
    }
}
