// Время суток (05.12). Синглтон `g38_daytime::Daytime` серверного мира; копия есть
// и в клиентском мире, её игра обновляет сама по счётчику версии (как после сна и смены настроек).
// Устройство (живая игра и код exe 05.12, сборка 27093864):
//   время мира W = gameTime + (времяECS − ecsTime) × scale  (нс; растёт вровень с реальным временем);
//   часы (clock, нс) = только время суток 0…24 ч (игра берёт W по модулю суток dayLength + nightLength;
//   код exe 0xeabd70, живая проба через полночь 05.12), отсчёт от полуночи: ночь [0, dayStart) и
//   [dayEnd, 24 ч) идёт со скоростью ночи, день — со скоростью дня. Счёта суток в часах нет.
// Запись — блок синхронизации (ecsTime, gameTime, scale, version) одним вызовом (24 байта), версия +1:
// по ней игра рассылает новую базу клиентской копии (как после сна).
//   «Время суток» — только вперёд: база gameTime сдвигается на нужный кусок суток (как будто время прошло).
//   Скорость времени не делаем: множитель scale игра выставляет сама каждый кадр (1, во сне — по доле
//   спящих; живая проба 05.12: записанные ×3 тут же вернула в 1).
// Перед записью — проверки правдоподобия всех чисел; сомнение — ничего не пишем.
use crate::live::ecs::{self, EcsError, World};
use crate::live::mem::MemRead;
use crate::live::profile::{DaytimeLayout, EcsLayout};

use super::hold::{MemWrite, Refuse};

/// Сутки игры, нс.
pub const DAY: i64 = 86_400_000_000_000;
pub const HOUR: i64 = 3_600_000_000_000;
/// Скорость самой игры (без сна).
pub const GAME_SCALE: f32 = 1.0;
/// Ближе к цели, чем на столько, — время уже то, что просили, не двигаем.
const NEAR: i64 = 60_000_000_000 * 5; // 5 игровых минут
/// После записи время суток должно стать таким в пределах стольких игровых минут.
pub const CHECK_TOLERANCE: i64 = 30 * 60_000_000_000;
/// Верхняя граница времени ECS и мира (нс, ~31 год) — больше не бывает, это мусор.
const MAX_NS: i64 = 1_000_000_000_000_000_000;
/// Сверка хода часов: замеры с одной базой не реже чем через секунду реального времени.
pub const RATE_MIN_NS: i64 = 1_000_000_000;

/// Числа синглтона «время суток».
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Daytime {
    pub ecs_time: i64,
    pub game_time: i64,
    pub scale: f32,
    pub version: u32,
    pub day_start: i64,
    pub day_end: i64,
    pub day_length: i64,
    pub night_length: i64,
    pub clock: i64,
}

/// Новые значения блока синхронизации (ecsTime, gameTime, scale, version) — 24 байта одной записью.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyncBlock {
    pub ecs_time: i64,
    pub game_time: i64,
    pub scale: f32,
    pub version: u32,
}

impl SyncBlock {
    pub fn bytes(&self) -> [u8; 24] {
        let mut b = [0u8; 24];
        b[0..8].copy_from_slice(&self.ecs_time.to_le_bytes());
        b[8..16].copy_from_slice(&self.game_time.to_le_bytes());
        b[16..20].copy_from_slice(&self.scale.to_le_bytes());
        b[20..24].copy_from_slice(&self.version.to_le_bytes());
        b
    }
}

fn i64_at(b: &[u8], o: u64) -> i64 {
    i64::from_le_bytes(b[o as usize..o as usize + 8].try_into().unwrap())
}

/// Разобрать байты синглтона (с начала объекта) и проверить правдоподобие. None — сомнение.
pub fn parse(b: &[u8], l: &DaytimeLayout) -> Option<Daytime> {
    if b.len() < l.span() as usize {
        return None;
    }
    let s = l.sync;
    let d = Daytime {
        ecs_time: i64_at(b, s),
        game_time: i64_at(b, s + 8),
        scale: f32::from_le_bytes(b[s as usize + 16..s as usize + 20].try_into().unwrap()),
        version: u32::from_le_bytes(b[s as usize + 20..s as usize + 24].try_into().unwrap()),
        day_start: i64_at(b, l.day_start),
        day_end: i64_at(b, l.day_end),
        day_length: i64_at(b, l.day_length),
        night_length: i64_at(b, l.night_length),
        clock: i64_at(b, l.clock),
    };
    d.plausible().then_some(d)
}

impl Daytime {
    /// Все числа в разумных пределах: день не короче часа и внутри суток, длины от 10 с до суток
    /// реального времени, множитель конечный и положительный, часы не отрицательные и меньше 100 лет игры.
    pub fn plausible(&self) -> bool {
        let len_ok = |x: i64| (10_000_000_000..=DAY).contains(&x);
        self.day_start >= 0
            && self.day_end <= DAY
            && self.day_end - self.day_start >= HOUR
            && self.day_end - self.day_start <= DAY - HOUR
            && len_ok(self.day_length)
            && len_ok(self.night_length)
            && self.scale.is_finite()
            && self.scale > 0.0
            && self.scale <= 1000.0
            && (0..MAX_NS).contains(&self.ecs_time)
            && (0..MAX_NS).contains(&self.game_time)
            && (0..DAY).contains(&self.clock)
    }

    fn night_span(&self) -> i64 {
        DAY - (self.day_end - self.day_start)
    }

    fn cycle(&self) -> i64 {
        self.day_length + self.night_length
    }

    /// Доля суток реального времени (нс от полуночи), когда наступает время суток `tod`.
    pub fn phase(&self, tod: i64) -> i64 {
        let tod = tod.rem_euclid(DAY) as i128;
        let (ds, de, dl, nl, ns) =
            (self.day_start as i128, self.day_end as i128, self.day_length as i128, self.night_length as i128, self.night_span() as i128);
        let p = if tod < ds {
            tod * nl / ns
        } else if tod < de {
            ds * nl / ns + (tod - ds) * dl / (de - ds)
        } else {
            ds * nl / ns + dl + (tod - de) * nl / ns
        };
        p as i64
    }

    /// Время суток через `world_ns` хода мира от `tod` (через полночь — по кругу; для проверок и тестов).
    pub fn tod_after(&self, tod: i64, world_ns: i64) -> i64 {
        let p = (self.phase(tod) + world_ns).rem_euclid(self.cycle());
        let (mut lo, mut hi) = (0i64, DAY - 1);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.phase(mid) < p {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }

    /// Та же база (ecsTime, gameTime, scale, version), что у `o`.
    pub fn same_base(&self, o: &Daytime) -> bool {
        (self.ecs_time, self.game_time, self.scale.to_bits(), self.version) == (o.ecs_time, o.game_time, o.scale.to_bits(), o.version)
    }

    /// Время суток сейчас, нс от полуночи.
    pub fn time_of_day(&self) -> i64 {
        self.clock.rem_euclid(DAY)
    }

    /// Ночь по самой игре: от конца дня до начала следующего.
    pub fn is_night(&self, tod: i64) -> bool {
        let tod = tod.rem_euclid(DAY);
        tod < self.day_start || tod >= self.day_end
    }

    /// Перевести время суток вперёд на `hour` (0…24). None — уже почти столько (ближе 5 игровых минут)
    /// или просят ночь, а ночь уже идёт (иначе часы ушли бы почти на сутки вперёд).
    pub fn shift_to(&self, hour: f64) -> Option<SyncBlock> {
        let target = ((hour.clamp(0.0, 24.0) * HOUR as f64) as i64).rem_euclid(DAY);
        let dist = (target - self.time_of_day()).rem_euclid(DAY);
        if dist < NEAR || DAY - dist < NEAR || (self.is_night(target) && self.is_night(self.time_of_day())) {
            return None;
        }
        let dw = (self.phase(target) - self.phase(self.time_of_day())).rem_euclid(self.cycle());
        let game_time = self.game_time.checked_add(dw).filter(|t| *t < MAX_NS)?;
        Some(SyncBlock { ecs_time: self.ecs_time, game_time, scale: self.scale, version: self.version.wrapping_add(1) })
    }

}

/// Сверка хода часов с реальным временем: замеры `a` и `b` с одной базой, между ними `real_ns` реального
/// времени (не меньше секунды) — и время мира по часам (через полночь — по кругу суток) ушло на
/// столько же × scale (±25 %). Сходится — формула часов верна для этого мира, а часы свежие (игра
/// пересчитала их после смены базы: сразу после записи первый замер ещё старый — не сойдётся).
pub fn rate_ok(a: &Daytime, b: &Daytime, real_ns: i64) -> bool {
    if real_ns < RATE_MIN_NS || !a.same_base(b) {
        return false;
    }
    let want = real_ns as f64 * a.scale as f64;
    let got = (b.phase(b.time_of_day()) - a.phase(a.time_of_day())).rem_euclid(a.cycle()) as f64;
    want < a.cycle() as f64 / 2.0 && (got - want).abs() <= want / 4.0
}

/// Расстояние между временами суток по кругу.
pub fn tod_distance(a: i64, b: i64) -> i64 {
    let d = (a - b).rem_euclid(DAY);
    d.min(DAY - d)
}

/// Указатель синглтона и его разобранные числа в мире `w`.
pub fn read(mem: &dyn MemRead, lay: &EcsLayout, l: &DaytimeLayout, w: u64) -> Result<(u64, Daytime), Refuse> {
    let p = ecs::find_singleton(mem, lay, w, &l.name).map_err(Refuse::Ecs)?;
    let b = mem.read_vec(p, l.span() as usize).map_err(|e| Refuse::Ecs(EcsError::Mem(e)))?;
    let d = parse(&b, l).ok_or(Refuse::BadRange)?;
    Ok((p, d))
}

/// Серверный мир своего игрока (сверка игрока — как у остальных функций записи).
pub fn server_world(mem: &dyn MemRead, lay: &EcsLayout, client: u64, worlds: &[World]) -> Result<u64, Refuse> {
    let mut pick = vec![World { base: client, kind: ecs::KIND_CLIENT }];
    pick.extend(worlds.iter().filter(|x| x.kind == ecs::KIND_SERVER && x.base != client).cloned());
    Ok(crate::live::player::own_server_player(mem, lay, &pick).map_err(Refuse::Ecs)?.server_world)
}

/// Записать новый блок синхронизации, если мир и синглтон всё те же (поиск по имени даёт тот же адрес),
/// а с момента чтения ничего не поменялось (версия и база те же). После записи — перечитать и сверить.
fn put(mem: &dyn MemRead, w: &dyn MemWrite, lay: &EcsLayout, l: &DaytimeLayout, world: u64, p: u64, was: &Daytime, block: &SyncBlock) -> Result<(), Refuse> {
    if ecs::find_singleton(mem, lay, world, &l.name).map_err(Refuse::Ecs)? != p {
        return Err(Refuse::Torn);
    }
    let b = mem.read_vec(p, l.span() as usize).map_err(|e| Refuse::Ecs(EcsError::Mem(e)))?;
    let now = parse(&b, l).ok_or(Refuse::BadRange)?;
    if !now.same_base(was) {
        return Err(Refuse::Torn);
    }
    w.write_block(p + l.sync, &block.bytes()).map_err(Refuse::Write)?;
    // Перечитать: там наш блок (или прежний — чтение из снимка памяти); третье — игра сменила базу в тот же
    // миг. Тогда её запись поверх нашей — не беда, но записанным не считаем.
    let back = mem.read_vec(p + l.sync, 24).map_err(|e| Refuse::Ecs(EcsError::Mem(e)))?;
    if back != block.bytes() && back != b[l.sync as usize..l.sync as usize + 24] {
        return Err(Refuse::Torn);
    }
    Ok(())
}

/// Свежий замер серверной копии (для сверки хода часов).
pub fn sample(mem: &dyn MemRead, lay: &EcsLayout, l: &DaytimeLayout, client: u64, worlds: &[World]) -> Result<Daytime, Refuse> {
    let sw = server_world(mem, lay, client, worlds)?;
    Ok(read(mem, lay, l, sw)?.1)
}

/// Что сделал шаг «время суток».
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TodOutcome {
    /// Уже почти столько.
    Near,
    /// Записано; цель — нс от полуночи.
    Moved(i64),
    /// Ход часов ещё не сверен с реальным временем — ждать.
    Wait,
    /// У игры своя скорость (сон в кровати) — не трогаем.
    GameOwn,
}

/// Перевести часы вперёд к часу `hour`. `checked` — замер, чей ход часов сверен (`rate_ok`); пишем, только
/// если база с тех пор та же (часы свежие — сдвиг считается от верного времени, дважды не сдвинем).
/// Скорость не 1 — у игры своя (сон), не трогаем.
#[allow(clippy::too_many_arguments)]
pub fn set_time_once(mem: &dyn MemRead, w: &dyn MemWrite, lay: &EcsLayout, l: &DaytimeLayout, client: u64, worlds: &[World], hour: f64, checked: Option<&Daytime>) -> Result<TodOutcome, Refuse> {
    if !hour.is_finite() {
        return Err(Refuse::BadRange);
    }
    let sw = server_world(mem, lay, client, worlds)?;
    let (p, d) = read(mem, lay, l, sw)?;
    if d.scale != GAME_SCALE {
        return Ok(TodOutcome::GameOwn);
    }
    let Some(c) = checked.filter(|c| c.same_base(&d)) else { return Ok(TodOutcome::Wait) };
    let Some(block) = c.shift_to(hour) else { return Ok(TodOutcome::Near) };
    put(mem, w, lay, l, sw, p, c, &block)?;
    Ok(TodOutcome::Moved(((hour.clamp(0.0, 24.0) * HOUR as f64) as i64).rem_euclid(DAY)))
}

/// Живая самопроверка раскладки на новой версии игры (только чтение): числа правдоподобны в серверном и
/// клиентском мирах, длины дня и ночи совпадают с настройками мира (`settings`, другая структура игры),
/// а время суток сервера и клиента расходится меньше чем на полчаса, множитель у них один.
/// Без настроек мира в профиле — не проходит.
pub fn selfcheck(mem: &dyn MemRead, lay: &EcsLayout, l: &DaytimeLayout, client: u64, worlds: &[World]) -> Result<(), Refuse> {
    let gs = l.settings.as_ref().ok_or(Refuse::BadRange)?;
    let sw = server_world(mem, lay, client, worlds)?;
    let (_, s) = read(mem, lay, l, sw)?;
    let (_, c) = read(mem, lay, l, client)?;
    if tod_distance(s.time_of_day(), c.time_of_day()) > CHECK_TOLERANCE || s.scale != c.scale {
        return Err(Refuse::BadRange);
    }
    let p = ecs::find_singleton(mem, lay, sw, &gs.name).map_err(Refuse::Ecs)?;
    let rd = |o: u64| mem.read_u64(p + o).map(|x| x as i64).map_err(|e| Refuse::Ecs(EcsError::Mem(e)));
    if (rd(gs.day_length)?, rd(gs.night_length)?) != (s.day_length, s.night_length) {
        return Err(Refuse::BadRange);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000_000_000;

    /// Как в живой игре 05.12: день 06:00–22:00 за 30 мин, ночь за 12 мин, 09:31.
    fn live() -> Daytime {
        Daytime {
            ecs_time: 11_030_000_000,
            game_time: 881_272_000_000,
            scale: 1.0,
            version: 4,
            day_start: 6 * HOUR,
            day_end: 22 * HOUR,
            day_length: 30 * MIN,
            night_length: 12 * MIN,
            clock: 34_280_002_929_687,
        }
    }

    #[test]
    fn phase_matches_live_game() {
        let d = live();
        // 6 ч ночи за 9 мин (12 мин на 8 ч) + 3,52 ч дня (30 мин на 16 ч) ≈ 15,6 мин реального времени.
        let w = d.phase(d.clock);
        assert!((w - 936 * 1_000_000_000).abs() < 2_000_000_000, "{w}");
        assert_eq!(d.phase(0), 0);
        assert_eq!(d.phase(6 * HOUR), 9 * MIN);
        assert_eq!(d.phase(22 * HOUR), 39 * MIN);
        assert_eq!(d.phase(DAY - 1) / MIN, 41);
        assert_eq!(d.phase(DAY + 6 * HOUR), 9 * MIN, "часы — только время суток");
    }

    #[test]
    fn shift_only_forward_and_lands_on_target() {
        let d = live();
        // 09:31 → 12:00: 2,48 ч дня ≈ 4,66 мин
        let b = d.shift_to(12.0).unwrap();
        assert_eq!((b.ecs_time, b.scale, b.version), (d.ecs_time, d.scale, 5));
        let dw = b.game_time - d.game_time;
        assert!(dw > 0 && dw < 5 * MIN, "{dw}");
        // после сдвига часы игры: та же формула от новой базы
        let moved = Daytime { game_time: b.game_time, clock: d.clock + 3 * HOUR, ..d };
        let _ = moved;
        assert_eq!(d.phase(12 * HOUR) - d.phase(d.time_of_day()), dw);
        // 09:31 → 06:00: вперёд через ночь, почти целые сутки реального времени цикла
        let b = d.shift_to(6.0).unwrap();
        let dw = b.game_time - d.game_time;
        assert!(dw > 30 * MIN && dw < 42 * MIN, "{dw}");
        // ночь уже идёт — «ночь» ничего не делает (ни в 23:00, ни в 02:47), днём — до полуночи
        for tod in [23 * HOUR, 2 * HOUR + 47 * MIN, 5 * HOUR + 59 * MIN] {
            assert!(Daytime { clock: tod, ..d }.shift_to(0.0).is_none(), "{tod}");
        }
        let b = Daytime { clock: 20 * HOUR, ..d }.shift_to(0.0).unwrap();
        assert!(b.game_time - d.game_time < 10 * MIN, "20:00 → 00:00 — вперёд меньше суток");
        // ночью «утро» — вперёд до утра этих же суток
        let n = Daytime { clock: 2 * HOUR, ..d };
        let b = n.shift_to(9.0).unwrap();
        assert!(b.game_time - d.game_time < 15 * MIN, "02:00 → 09:00");
        // уже почти столько — не двигаем
        assert!(d.shift_to(9.5).is_none());
        assert!(d.shift_to(9.55).is_none());
        assert!(d.shift_to(f64::NAN.max(0.0) + 9.53).is_none());
    }

    #[test]
    fn implausible_numbers_refused() {
        let ok = live();
        assert!(ok.plausible());
        for bad in [
            Daytime { day_start: -1, ..ok },
            Daytime { day_end: DAY + 1, ..ok },
            Daytime { day_end: ok.day_start, ..ok },
            Daytime { day_length: 0, ..ok },
            Daytime { night_length: DAY * 2, ..ok },
            Daytime { scale: f32::NAN, ..ok },
            Daytime { scale: 0.0, ..ok },
            Daytime { scale: 5000.0, ..ok },
            Daytime { clock: -5, ..ok },
            Daytime { clock: DAY, ..ok },
            Daytime { game_time: -5, ..ok },
            Daytime { game_time: i64::MAX, ..ok },
            Daytime { ecs_time: i64::MAX - 1, ..ok },
        ] {
            assert!(!bad.plausible(), "{bad:?}");
        }
    }

    /// Сверка хода: секунда реального времени — часы ушли на секунду мира; часы стоят (пауза, устаревшие),
    /// база сменилась или прошло меньше секунды — нет.
    #[test]
    fn rate_check_needs_a_real_second_of_matching_time() {
        let a = live();
        // часы через `real_s` секунд реального хода (днём: 32 игровые секунды за реальную)
        let at = |real_s: f64| Daytime { clock: a.tod_after(a.clock, (real_s * 1e9) as i64), ..a };
        assert!(rate_ok(&a, &at(1.5), 1_500_000_000));
        assert!(rate_ok(&a, &at(2.0), 2_200_000_000));
        assert!(!rate_ok(&a, &at(0.5), 500_000_000), "меньше секунды");
        assert!(!rate_ok(&a, &a, 2_000_000_000), "часы стоят");
        assert!(!rate_ok(&a, &at(4.0), 2_000_000_000), "часы бегут вдвое");
        let moved = Daytime { version: a.version + 1, ..at(2.0) };
        assert!(!rate_ok(&a, &moved, 2_000_000_000), "база сменилась");
        // через полночь: 23:59:50 → после 2 с ночного хода часы снова с нуля — по кругу сходится
        let late = Daytime { clock: DAY - 10_000_000_000, ..a };
        let next = Daytime { clock: late.tod_after(late.clock, 2_000_000_000), ..a };
        assert!(next.clock < HOUR, "{}", next.clock);
        assert!(rate_ok(&late, &next, 2_000_000_000));
    }

    #[test]
    fn block_bytes_layout() {
        let b = SyncBlock { ecs_time: 1, game_time: 2, scale: 1.5, version: 7 }.bytes();
        assert_eq!(&b[0..8], &1i64.to_le_bytes());
        assert_eq!(&b[8..16], &2i64.to_le_bytes());
        assert_eq!(&b[16..20], &1.5f32.to_le_bytes());
        assert_eq!(&b[20..24], &7u32.to_le_bytes());
    }

    #[test]
    fn tod_distance_wraps() {
        assert_eq!(tod_distance(23 * HOUR, HOUR), 2 * HOUR);
        assert_eq!(tod_distance(HOUR, 23 * HOUR), 2 * HOUR);
        assert_eq!(tod_distance(5 * HOUR, 5 * HOUR), 0);
    }
}
