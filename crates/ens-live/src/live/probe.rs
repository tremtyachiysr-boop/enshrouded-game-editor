// Проверки и обзор для живой пробы: сверка заголовков и `.text` с файлом, обзор найденных миров,
// запись фикстуры, расхождение позиции с точками карты. Чистые функции поверх MemRead — Windows здесь нет.
use std::f64::consts::TAU;
use std::time::{Duration, SystemTime};

use super::ecs::{self, EcsError, World, KIND_CLIENT, KIND_SERVER};
use super::mem::{ImageMem, MemRead, RecordingMem};
use super::pe::PeFile;
use super::player::{self, Frame, OwnServerPlayer, PositionReader};
use super::profile::EcsLayout;

/// Точки карты проекта — чтобы сразу видеть расхождение позиции с известными объектами.
#[cfg(any(not(feature = "external-data"), test))]
pub const MAP_JSON: &str = include_str!("../../../../src/data/map.json");

/// Наибольший объём, который проба согласна прочитать за один скан.
pub const SCAN_LIMIT: u64 = 8 << 30;

/// Сколько байт прочитает скан: читаемые куски крупных выделений.
pub fn scan_volume(mem: &dyn MemRead, lay: &EcsLayout) -> u64 {
    mem.regions()
        .into_iter()
        .filter(|r| r.size >= lay.world_size)
        .flat_map(|r| mem.readable(r))
        .fold(0u64, |a, r| a.saturating_add(r.size))
}

pub fn check_scan_volume(bytes: u64) -> Result<(), String> {
    if bytes > SCAN_LIMIT {
        return Err(format!(
            "скан прочитал бы {:.1} ГБ — больше предела {} ГБ, отказ",
            bytes as f64 / (1u64 << 30) as f64,
            SCAN_LIMIT >> 30
        ));
    }
    Ok(())
}

/// Пауза перед повторным сканом в слежении: каждый следующий без результата — реже.
pub fn rescan_pause(failed: u32) -> Duration {
    Duration::from_secs(match failed {
        0 => 5,
        1 => 15,
        _ => 60,
    })
}

/// Насколько строка лога со временем `line_ms` (от старта процесса) старше текущего момента, секунд.
pub fn log_lag(started: Option<SystemTime>, now: SystemTime, line_ms: u64) -> Option<f64> {
    let age = now.duration_since(started?).ok()?;
    Some(age.as_secs_f64() - line_ms as f64 / 1000.0)
}

/// Заголовок модуля в памяти должен совпасть с профилем по TimeDateStamp и SizeOfImage.
pub fn check_headers(mem: &dyn MemRead, base: u64, time_date_stamp: u32, size_of_image: u32) -> Result<(), String> {
    let at = |o: u64| base.checked_add(o).ok_or_else(|| "заголовок: переполнение адреса".to_string());
    let fail = |_| "заголовок модуля в памяти не читается".to_string();
    if mem.read_u16(at(0)?).map_err(fail)? != 0x5A4D {
        return Err("по базе модуля нет MZ".into());
    }
    let pe = mem.read_u32(at(0x3C)?).map_err(fail)? as u64;
    if pe > 0x1000 {
        return Err("странное смещение заголовка PE".into());
    }
    if mem.read_u32(at(pe)?).map_err(fail)? != 0x4550 {
        return Err("в памяти нет подписи PE".into());
    }
    let stamp = mem.read_u32(at(pe + 8)?).map_err(fail)?;
    let size = mem.read_u32(at(pe + 24 + 56)?).map_err(fail)?;
    if stamp != time_date_stamp || size != size_of_image {
        return Err(format!("модуль в памяти не тот: TimeDateStamp {stamp}, SizeOfImage {size:#x}"));
    }
    Ok(())
}

/// Сколько участков отличий запоминать для отчёта (байты считаются все).
const MAX_RANGES: usize = 32;
const PAGE: u64 = ecs::PAGE;

/// Итог сверки `.text` памяти с файлом.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextCheck {
    pub total: u64,
    /// Байт, которые прочитать не удалось (их совпадение неизвестно).
    pub unreadable: u64,
    pub diff_bytes: u64,
    /// Первые участки отличий: (RVA, длина).
    pub ranges: Vec<(u32, u32)>,
}

impl TextCheck {
    /// Вход решений защиты: есть чужие изменения / нет / неизвестно.
    pub fn foreign_patches(&self) -> Option<bool> {
        if self.diff_bytes > 0 {
            Some(true)
        } else if self.unreadable > 0 {
            None
        } else {
            Some(false)
        }
    }
}

/// Сравнить `.text` в памяти (по страницам) с тем, что положил бы загрузчик из файла.
pub fn compare_text(mem: &dyn MemRead, base: u64, pe: &PeFile) -> Result<TextCheck, String> {
    let t = pe.section(".text").ok_or("в файле exe нет .text")?;
    let file = ImageMem::new(pe, base);
    let start = base.checked_add(t.rva as u64).ok_or("переполнение адреса .text")?;
    let total = t.virtual_size as u64;
    let end = start.checked_add(total).ok_or("переполнение адреса .text")?;
    let mut c = TextCheck { total, unreadable: 0, diff_bytes: 0, ranges: Vec::new() };
    let mut last_end = None; // RVA сразу за последним отличием — чтобы склеивать участки
    let mut at = start;
    while at < end {
        let len = (PAGE - at % PAGE).min(end - at);
        let want = file.read_vec(at, len as usize).map_err(|_| "страница .text не читается из файла")?;
        match mem.read_vec(at, len as usize) {
            Err(_) => c.unreadable += len,
            Ok(got) => {
                for (i, (a, b)) in got.iter().zip(&want).enumerate() {
                    if a == b {
                        continue;
                    }
                    let rva = (at - base) as u32 + i as u32;
                    c.diff_bytes += 1;
                    if last_end == Some(rva) {
                        // Продолжение участка (если он поместился в список).
                        if let Some(r) = c.ranges.last_mut().filter(|r| r.0 + r.1 == rva) {
                            r.1 += 1;
                        }
                    } else if c.ranges.len() < MAX_RANGES {
                        c.ranges.push((rva, 1));
                    }
                    last_end = Some(rva + 1);
                }
            }
        }
        at += len;
    }
    Ok(c)
}

/// Обзор найденных миров: позиция по каждому клиентскому, число игроков по каждому серверному,
/// свой игрок в серверном мире (или причина, почему он не определён).
#[derive(Debug, PartialEq)]
pub struct Survey {
    pub clients: Vec<(u64, Frame)>,
    pub players: Vec<(u64, Result<usize, EcsError>)>,
    pub own: Result<OwnServerPlayer, EcsError>,
}

pub fn survey(mem: &dyn MemRead, lay: &EcsLayout, worlds: &[World]) -> Survey {
    let of = |kind: u8| worlds.iter().filter(move |w| w.kind == kind);
    Survey {
        clients: of(KIND_CLIENT).map(|w| (w.base, PositionReader::new(w.base).tick(mem, lay))).collect(),
        players: of(KIND_SERVER).map(|w| (w.base, ecs::player_ids(mem, lay, w.base).map(|v| v.len()))).collect(),
        own: player::own_server_player(mem, lay, worlds),
    }
}

/// Тот же обзор с записью прочитанных полей. Второе значение — JSON фикстуры или причина отказа
/// (фильтр текста, чтение не по полям).
pub fn record_survey<M: MemRead>(mem: &M, lay: &EcsLayout, worlds: &[World]) -> (Survey, Result<String, String>) {
    let rec = RecordingMem::new(mem);
    // Подтверждение миров тоже записывается: по фикстуре видно, что это миры.
    for w in worlds {
        let _ = ecs::confirm_world(&rec, lay, w.base);
    }
    let s = survey(&rec, lay, worlds);
    let json = rec.into_snapshot().and_then(|snap| snap.to_json());
    (s, json)
}

/// Точка карты.
#[derive(Clone, Debug, PartialEq)]
pub struct MapPoint {
    pub group: String,
    pub x: f64,
    pub z: f64,
    pub name: String,
}

pub fn map_points(json: &str) -> Result<Vec<MapPoint>, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let list = v.get("points").and_then(|x| x.as_array()).ok_or("в карте нет points")?;
    list.iter()
        .map(|p| {
            let s = |k: &str| p.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            let n = |k: &str| p.get(k).and_then(|x| x.as_f64()).ok_or_else(|| format!("у точки нет {k}"));
            Ok(MapPoint { group: s("g"), x: n("x")?, z: n("z")?, name: s("ru") })
        })
        .collect()
}

/// `n` ближайших точек по горизонтали: (расстояние в метрах, точка).
pub fn nearest(points: &[MapPoint], x: f64, z: f64, n: usize) -> Vec<(f64, &MapPoint)> {
    let mut v: Vec<(f64, &MapPoint)> = points.iter().map(|p| ((p.x - x).hypot(p.z - z), p)).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v.truncate(n);
    v
}

/// Угол в радианах (0 — север, +Z; по часовой стрелке, +X — восток) словами.
pub fn compass(rad: f64) -> String {
    let deg = (rad.rem_euclid(TAU).to_degrees().round() as u32) % 360;
    const NAMES: [&str; 8] = ["север", "северо-восток", "восток", "юго-восток", "юг", "юго-запад", "запад", "северо-запад"];
    let name = NAMES[((deg as f64 + 22.5) / 45.0) as usize % 8];
    format!("{deg}° ({name})")
}

/// Что изменилось с прошлой позиции `(x, z)`.
pub fn movement(prev: (f64, f64), cur: (f64, f64)) -> String {
    let (east, north) = (cur.0 - prev.0, cur.1 - prev.1);
    let d = east.hypot(north);
    if d < 0.1 {
        return "на месте".into();
    }
    format!("на восток {east:+.1} м, на север {north:+.1} м, всего {d:.1} м, направление {}", compass(east.atan2(north)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::ecs::tests::layout;
    use crate::live::ecs::{World, KIND_CLIENT, KIND_SERVER};
    use crate::live::mem::{ImageMem, MemRead, SnapshotMem};
    use crate::live::pe::{tests::tiny_pe, PeFile};
    use crate::live::player::Frame;
    use crate::live::synth::{Synth, WorldSpec};

    const BASE: u64 = 0x1_4000_0000;

    fn headers(stamp: u32, size: u32) -> SnapshotMem {
        let mut m = SnapshotMem::new();
        let mut h = tiny_pe(&[]);
        h[0x88..0x8C].copy_from_slice(&stamp.to_le_bytes());
        h[0x98 + 56..0x98 + 60].copy_from_slice(&size.to_le_bytes());
        m.put(BASE, &h);
        m
    }

    #[test]
    fn headers_must_match_profile() {
        assert!(check_headers(&headers(11, 0x3000), BASE, 11, 0x3000).is_ok());
        assert!(check_headers(&headers(12, 0x3000), BASE, 11, 0x3000).is_err());
        assert!(check_headers(&headers(11, 0x4000), BASE, 11, 0x3000).is_err());
        assert!(check_headers(&SnapshotMem::new(), BASE, 11, 0x3000).is_err());
        let mut m = headers(11, 0x3000);
        m.put(BASE, b"XX");
        assert!(check_headers(&m, BASE, 11, 0x3000).is_err());
        let mut m = headers(11, 0x3000);
        m.put_u32(BASE + 0x3C, 0x7FFF_FFFF);
        assert!(check_headers(&m, BASE, 11, 0x3000).is_err());
    }

    /// `.text` в 3 страницы, из них данных в файле 0x2800 (хвост должен быть нулями).
    fn pe_with_text() -> PeFile {
        let code: Vec<u8> = (0..0x2800u32).map(|i| (i % 251) as u8).collect();
        let mut pe = PeFile::parse(tiny_pe(&code)).unwrap();
        pe.sections[0].virtual_size = 0x3000;
        pe
    }

    fn memory_of(pe: &PeFile) -> SnapshotMem {
        let img = ImageMem::new(pe, BASE);
        let mut m = SnapshotMem::new();
        m.put(BASE + 0x1000, &img.read_vec(BASE + 0x1000, 0x3000).unwrap());
        m
    }

    #[test]
    fn clean_text() {
        let pe = pe_with_text();
        let c = compare_text(&memory_of(&pe), BASE, &pe).unwrap();
        assert_eq!((c.total, c.unreadable, c.diff_bytes), (0x3000, 0, 0));
        assert!(c.ranges.is_empty());
        assert_eq!(c.foreign_patches(), Some(false));
    }

    #[test]
    fn patched_text_is_reported_by_ranges() {
        let pe = pe_with_text();
        let mut m = memory_of(&pe);
        m.put(BASE + 0x1010, &[0xCC, 0xCC, 0xCC]);
        m.put(BASE + 0x1FFF, &[0xCC, 0xCC]); // через границу страницы — один участок
        m.put_u8(BASE + 0x3900, 0x90); // хвост за данными файла должен быть нулями
        let c = compare_text(&m, BASE, &pe).unwrap();
        assert_eq!(c.diff_bytes, 6);
        assert_eq!(c.ranges, vec![(0x1010, 3), (0x1FFF, 2), (0x3900, 1)]);
        assert_eq!(c.foreign_patches(), Some(true));
    }

    #[test]
    fn unreadable_page_is_not_clean() {
        let pe = pe_with_text();
        let mut m = memory_of(&pe);
        m.forget(BASE + 0x2000, 0x1000);
        let c = compare_text(&m, BASE, &pe).unwrap();
        assert_eq!(c.unreadable, 0x1000);
        assert_eq!(c.foreign_patches(), None);
        m.put_u8(BASE + 0x1010, 0xCC);
        assert_eq!(compare_text(&m, BASE, &pe).unwrap().foreign_patches(), Some(true));
        let mut no_text = pe_with_text();
        no_text.sections[0].name = ".data".into();
        assert!(compare_text(&m, BASE, &no_text).is_err());
    }

    #[test]
    fn nearest_map_points() {
        let json = r#"{"size":10240,"points":[
            {"g":"shrine","x":3664.1,"z":3556.2,"ru":"Часовня","en":"Shrine"},
            {"g":"mine","x":3700.0,"z":3556.2,"ru":"Шахта","en":"Mine"},
            {"g":"cave","x":9000.0,"z":100.0,"ru":"Пещера","en":"Cave"}]}"#;
        let pts = map_points(json).unwrap();
        let n = nearest(&pts, 3665.1, 3556.2, 2);
        assert_eq!(n.len(), 2);
        assert_eq!(n[0].1.name, "Часовня");
        assert!((n[0].0 - 1.0).abs() < 1e-9);
        assert_eq!(n[1].1.group, "mine");
        assert!(map_points("{}").is_err());
        // Настоящий файл карты проекта разбирается.
        assert!(map_points(MAP_JSON).unwrap().len() > 800);
    }

    #[test]
    fn compass_and_movement() {
        use std::f64::consts::{FRAC_PI_2, PI};
        // 0° — север (+Z), по часовой стрелке; +X — восток.
        assert_eq!(compass(0.0), "0° (север)");
        assert_eq!(compass(FRAC_PI_2), "90° (восток)");
        assert_eq!(compass(PI), "180° (юг)");
        assert_eq!(compass(-FRAC_PI_2), "270° (запад)");
        assert_eq!(compass(-0.01), "359° (север)");
        assert_eq!(movement((10.0, 10.0), (10.0, 15.0)), "на восток +0.0 м, на север +5.0 м, всего 5.0 м, направление 0° (север)");
        assert_eq!(movement((10.0, 10.0), (7.0, 10.0)), "на восток -3.0 м, на север +0.0 м, всего 3.0 м, направление 270° (запад)");
        assert_eq!(movement((10.0, 10.0), (10.01, 10.0)), "на месте");
    }

    #[test]
    fn scan_volume_is_counted_and_limited() {
        let lay = layout();
        let mut m = SnapshotMem::new();
        m.add_region(0x10_0000, 0x1000); // мала для мира — не читается
        m.add_region(0x10_0000_0000, lay.world_size);
        m.add_region(0x20_0000_0000, lay.world_size * 2);
        assert_eq!(scan_volume(&m, &lay), lay.world_size * 3);
        assert!(check_scan_volume(SCAN_LIMIT).is_ok());
        assert!(check_scan_volume(SCAN_LIMIT + 1).is_err());
    }

    #[test]
    fn rescan_pause_grows() {
        let secs: Vec<u64> = (0..5).map(|n| rescan_pause(n).as_secs()).collect();
        assert_eq!(secs, [5, 15, 60, 60, 60]);
    }

    #[test]
    fn log_lag_seconds() {
        use std::time::{Duration, SystemTime};
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        let now = start + Duration::from_secs(70);
        assert_eq!(log_lag(Some(start), now, 68_500), Some(1.5));
        assert_eq!(log_lag(None, now, 68_500), None);
        assert_eq!(log_lag(Some(now), start, 0), None);
    }

    #[test]
    fn survey_of_two_worlds() {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let spec = |kind, local| WorldSpec { kind, entities: vec![(3, [100.0, 5.0, 200.0], true), (4, [900.0, 5.0, 900.0], true)], local_player: local };
        let c = s.world(0x10_0000_0000, ws, 0, &spec(KIND_CLIENT, Some(3)));
        let sv = s.world(0x20_0000_0000, ws, 0, &spec(KIND_SERVER, None));
        let worlds = [World { base: c.w, kind: KIND_CLIENT }, World { base: sv.w, kind: KIND_SERVER }];
        let r = survey(&s.mem, &s.lay, &worlds);
        assert_eq!(r.players, vec![(sv.w, Ok(2))]);
        assert_eq!(r.clients.len(), 1);
        assert!(matches!(r.clients[0].1, Frame::Accepted(p) if (p.x - 100.0).abs() < 1e-6));
        assert_eq!(r.own.as_ref().map(|o| o.id), Ok(3));
        let only_client = survey(&s.mem, &s.lay, &worlds[..1]);
        assert!(only_client.players.is_empty() && only_client.own.is_err());
    }

    /// Фикстура, записанная во время обзора, повторяет тот же результат без процесса.
    #[test]
    fn recorded_survey_replays_from_fixture() {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let spec = WorldSpec { kind: KIND_CLIENT, entities: vec![(3, [100.0, 5.0, 200.0], true)], local_player: Some(3) };
        let c = s.world(0x10_0000_0000, ws, 0, &spec);
        let worlds = [World { base: c.w, kind: KIND_CLIENT }];
        let (live, json) = record_survey(&s.mem, &s.lay, &worlds);
        let json = json.expect("фикстура не собрана");
        assert_eq!(live, survey(&s.mem, &s.lay, &worlds));
        let replay = SnapshotMem::from_json(&json).unwrap();
        assert_eq!(survey(&replay, &s.lay, &worlds), live);
        assert!(json.len() < 20_000, "{}", json.len());
    }
}
