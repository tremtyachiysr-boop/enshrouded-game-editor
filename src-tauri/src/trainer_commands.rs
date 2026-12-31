// Команды трейнера (запись в игру): тонкая прослойка над `trainer::control`. Без признака сборки
// `trainer-write` команды есть, но всегда отвечают отказом — кода записи в программе нет.
// `(async)` — не в главном потоке: бэкап сейвов может занять время.
use serde::Serialize;
use tauri::State;

use ens_live::live::service::LiveService;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArmResult {
    /// Папка бэкапа сейвов этого сеанса (делается один раз, перед первым включением записи).
    pub backup: Option<String>,
}

/// Текст отказа, когда игры нет: включить трейнер можно только при запущенной игре.
/// Код отказа «игра не запущена»: интерфейс переводит (`trainer.alert.noGame`).
const GAME_OFF: &str = "game-not-running";

/// Включение разрешено, только когда процесс игры есть (выключение — всегда).
fn arm_allowed(on: bool, game_running: bool) -> Result<(), String> {
    if on && !game_running {
        return Err(GAME_OFF.into());
    }
    Ok(())
}

/// Включить/выключить запись. Перед первым включением за сеанс — бэкап всех папок сейвов;
/// не вышел — запись не включается. Игра не запущена — отказ сразу (переключатель гаснет).
/// Само открытие игры на запись — в службе, после проверок.
/// `risk` — пользователь согласился включить трейнер, хотя игру уже изменил чужой мод или программа:
/// действует до перезапуска игры (служба снимает согласие при новом процессе и при закрытии игры).
#[tauri::command(async)]
#[cfg_attr(not(feature = "trainer-write"), allow(unused_variables))]
pub fn trainer_arm(service: State<'_, LiveService>, on: bool, risk: Option<bool>) -> Result<ArmResult, String> {
    #[cfg(feature = "trainer-write")]
    {
        arm_allowed(on, crate::game::is_running())?;
        use ens_live::trainer::control::lock;
        if !on {
            let mut c = lock(&service.trainer);
            c.arm = false;
            c.holds.clear();
            return Ok(ArmResult { backup: c.backup.clone() });
        }
        let (made, mut c) = backup_and_risk(&service, risk)?;
        c.arm = true;
        Ok(ArmResult { backup: Some(made) })
    }
    #[cfg(not(feature = "trainer-write"))]
    Err("запись в игру в эту сборку не встроена".into())
}

/// Перед включением записи (трейнер или телепорт с карты): копия всех папок сейвов — одна за сеанс; не вышла —
/// запись не включается. `risk` — согласие работать при чужих изменениях игры: только для процесса, что был
/// при нажатии (копия идёт долго). Возвращает папку копии и замок управления.
#[cfg(feature = "trainer-write")]
fn backup_and_risk<'a>(service: &'a State<'_, LiveService>, risk: Option<bool>) -> Result<(String, std::sync::MutexGuard<'a, ens_live::trainer::control::Ctl>), String> {
    use ens_live::trainer::{backup, control::lock};
    let (have, seen) = {
        let c = lock(&service.trainer);
        (c.backup.clone(), c.process)
    };
    let made = match have {
        Some(b) => b,
        None => {
            let root = ens_save::io::backup_root()?;
            let (dir, _) = backup::backup_saves(&root, &ens_save::io::stamp_now(), &backup::save_dirs())
                .map_err(|e| format!("бэкап сейвов не сделан — запись не включена: {e}"))?;
            dir.to_string_lossy().into_owned()
        }
    };
    // Копия шла долго: игру за это время могли закрыть или перезапустить — тогда запись не включаем
    // (сторож выхода из игры мог уже отработать, и включённое осталось бы без игры).
    if !crate::game::is_running() {
        return Err(GAME_OFF.into());
    }
    let mut c = lock(&service.trainer);
    if seen.is_some() && c.process != seen {
        return Err(GAME_OFF.into()); // за время копии игру перезапустили
    }
    c.backup = Some(made.clone());
    if risk == Some(true) {
        ens_live::trainer::control::grant_risk(&mut c, seen);
    }
    Ok((made, c))
}

/// Включить/выключить одну функцию «держать значение» (`stamina` и т. п.). Только при включённой записи.
/// `value` — число для функций с вводом (крит, скорость бега…): приводится к пределам профиля;
/// можно менять и при включённой функции.
#[tauri::command(async)]
#[cfg_attr(not(feature = "trainer-write"), allow(unused_variables))]
pub fn trainer_hold(service: State<'_, LiveService>, id: String, on: bool, value: Option<f64>) -> Result<(), String> {
    #[cfg(feature = "trainer-write")]
    {
        let value = match value {
            Some(v) => Some(ens_live::trainer::control::input_value(&profile(&service)?, &id, v)?),
            None => None,
        };
        let mut c = ens_live::trainer::control::lock(&service.trainer);
        if on && !c.arm {
            return Err("tp-not-armed".into());
        }
        if let Some(v) = value {
            c.values.insert(id.clone(), v);
        }
        if on {
            c.holds.insert(id);
        } else {
            c.holds.remove(&id);
        }
        Ok(())
    }
    #[cfg(not(feature = "trainer-write"))]
    Err("запись в игру в эту сборку не встроена".into())
}

/// Разовая запись («Добавить опыт», время суток): выполнится на ближайшем тике службы. Только при включённой записи.
#[tauri::command(async)]
#[cfg_attr(not(feature = "trainer-write"), allow(unused_variables))]
pub fn trainer_once(service: State<'_, LiveService>, id: String, value: f64) -> Result<(), String> {
    #[cfg(feature = "trainer-write")]
    {
        let p = profile(&service)?;
        if !ens_live::trainer::control::is_once(&p, &id) {
            return Err("это не разовая функция".into());
        }
        let value = if id == ens_live::trainer::control::STACKS {
            0.0 // «Максимальный стак» — без числа
        } else {
            ens_live::trainer::control::input_value(&p, &id, value)? // число опыта или час суток
        };
        let mut c = ens_live::trainer::control::lock(&service.trainer);
        if !c.arm {
            return Err("tp-not-armed".into());
        }
        c.once.push((id, value));
        Ok(())
    }
    #[cfg(not(feature = "trainer-write"))]
    Err("запись в игру в эту сборку не встроена".into())
}

/// Окно подписалось на состояние трейнера позже (карта): прислать текущее состояние заново.
#[tauri::command]
#[cfg_attr(not(feature = "trainer-write"), allow(unused_variables))]
pub fn trainer_refresh(service: State<'_, LiveService>) {
    #[cfg(feature = "trainer-write")]
    {
        ens_live::trainer::control::lock(&service.trainer).refresh = true;
    }
}

/// Можно ли телепортироваться в точку (x, z): на суше ли она (для пункта меню на карте). Только расчёт.
/// `y` — точная высота (точка приземления быстрого перемещения): тогда ещё и «не ниже земли по карте больше
/// чем на 5 м и не выше больше чем на 300 м». Без неё высота берётся по карте высот.
#[tauri::command]
#[cfg_attr(not(feature = "trainer-write"), allow(unused_variables))]
pub fn trainer_teleport_check(x: f64, z: f64, y: Option<f64>) -> bool {
    #[cfg(feature = "trainer-write")]
    return ens_live::trainer::teleport::target_for(x, z, y).is_some();
    #[cfg(not(feature = "trainer-write"))]
    false
}

/// Телепорт по карте в точку (x, z), метры; точка — только на суше. Работает без трейнера (решение 31.12.2026):
/// первый телепорт сам разрешает запись телепорта (`teleport_arm`) с теми же защитами, что «Активировать»:
/// игра запущена, копия сейвов за сеанс, `risk` — согласие при чужих изменениях игры (окно передаёт его, когда
/// игра изменена; надпись об этом — на карте). Остальные проверки перед записью — в службе, как у трейнера.
/// `y` — точная высота (точка приземления быстрого перемещения, её считает интерфейс из данных игры):
/// без неё высота — земля по карте + 1,5 м. Выполнится на ближайшем тике службы (свой игрок, серверный
/// мир), итог — в состоянии трейнера (`tpSeq` / `tpError`).
#[tauri::command(async)]
#[cfg_attr(not(feature = "trainer-write"), allow(unused_variables))]
pub fn trainer_teleport(service: State<'_, LiveService>, x: f64, z: f64, y: Option<f64>, risk: Option<bool>) -> Result<(), String> {
    #[cfg(feature = "trainer-write")]
    {
        use ens_live::trainer::control::{grant_risk, lock};
        if ens_live::trainer::teleport::target_for(x, z, y).is_none() {
            return Err("tp-off-map".into());
        }
        arm_allowed(true, crate::game::is_running())?;
        let armed = {
            let c = lock(&service.trainer);
            c.arm || c.teleport_arm
        };
        let mut c = if armed {
            let mut c = lock(&service.trainer);
            if risk == Some(true) && !c.risk {
                let seen = c.process;
                grant_risk(&mut c, seen);
            }
            c
        } else {
            // Коды для карты: игра не запущена — `game-not-running`, копия сейвов не вышла — `tp-backup`.
            let (_, mut c) = backup_and_risk(&service, risk).map_err(|e| if e == GAME_OFF { e } else { "tp-backup".to_string() })?;
            c.teleport_arm = true;
            c
        };
        if !(c.arm || c.teleport_arm) {
            return Err("tp-unavailable".into()); // запись сняли, пока шла копия сейвов (игра закрылась)
        }
        c.teleport = Some((x, z, y));
        Ok(())
    }
    #[cfg(not(feature = "trainer-write"))]
    Err("запись в игру в эту сборку не встроена".into())
}

/// Описания функций с вводом — из самого нового вшитого профиля: в нём есть все функции (время суток
/// появилось только в 27093864; первый профиль его не знает — кнопка отвечала «это не разовая функция»,
/// проверка в exe 05.12). Запись всё равно проверяется по профилю текущей игры и приводится к пределам на тике.
#[cfg(feature = "trainer-write")]
fn profile(_service: &State<'_, LiveService>) -> Result<ens_live::live::profile::Profile, String> {
    newest_profile().ok_or_else(|| "нет профиля".to_string())
}

/// Самый новый вшитый профиль (по номеру сборки Steam).
#[cfg(feature = "trainer-write")]
fn newest_profile() -> Option<ens_live::live::profile::Profile> {
    ens_live::live::profile::all().into_iter().max_by_key(|p| p.steam_build)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Время суток — разовая кнопка; профиль для проверки ввода должен её знать (ошибка 05.12:
    /// брался первый профиль 26430625 без времени суток — «это не разовая функция»).
    #[cfg(feature = "trainer-write")]
    #[test]
    fn input_profile_knows_every_once_feature() {
        use ens_live::trainer::control::{input_value, is_once, STACKS, TIME_OF_DAY};
        let p = newest_profile().expect("есть профиль");
        assert!(is_once(&p, TIME_OF_DAY), "время суток");
        assert!(is_once(&p, STACKS), "стак");
        assert!(is_once(&p, "addXp"), "опыт");
        assert_eq!(input_value(&p, TIME_OF_DAY, 6.0), Ok(6.0));
    }

    #[test]
    fn arming_needs_running_game_but_disarming_never_does() {
        assert_eq!(arm_allowed(true, false), Err(GAME_OFF.to_string()));
        assert_eq!(arm_allowed(true, true), Ok(()));
        assert_eq!(arm_allowed(false, false), Ok(()));
        assert_eq!(arm_allowed(false, true), Ok(()));
    }

    #[cfg(feature = "trainer-write")]
    #[test]
    fn teleport_check_with_exact_height() {
        // Высоты задаёт кэш первого запуска — в тесте берём их из папки данных ens-live.
        {
            let packed = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/ens-live/data/ground-1280.u16.zst")).unwrap();
            ens_live::live::ground::set_grid(&zstd::decode_all(&packed[..]).unwrap()).unwrap();
        }
        let g = ens_live::trainer::teleport::target(3770.0, 1430.0).unwrap()[1] - ens_live::trainer::teleport::LIFT_M;
        assert!(trainer_teleport_check(3770.0, 1430.0, None));
        assert!(trainer_teleport_check(3770.0, 1430.0, Some(g + 10.0)));
        assert!(!trainer_teleport_check(3770.0, 1430.0, Some(g + 400.0)));
        assert!(!trainer_teleport_check(3770.0, 1430.0, Some(g - 20.0)));
        assert!(!trainer_teleport_check(3770.0, 1430.0, Some(f64::NAN)));
        assert!(!trainer_teleport_check(20.0, 20.0, Some(5.0)), "не на суше");
    }
}
