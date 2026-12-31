// Управление записью (этап 4): что просил пользователь (`Ctl`, меняют команды) и что делается на
// каждом тике службы (`Run`). Правила:
// - запись включается только после решения `decide_write`: известная сборка, нет чужих патчей,
//   бэкап сейвов сделан, свой игрок найден в серверном мире; режим сессии не блокируем;
// - функция работает, если описана в профиле (`hold.<id>`); пометка «проверена в игре» доступ не
//   ограничивает, на подстроенном профиле (новая версия игры) тоже работают все;
// - чужие патчи — запись выключается совсем; иные нарушения — запись приостановлена, пока не пройдут;
// - сомнение при записи (не тот rootId, плохой заголовок, неправдоподобные числа) — функция выключается;
// - дескриптор записи открывается только при разрешении и закрывается при любом выключении.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use serde::Serialize;

use super::daytime::{self, Daytime, TodOutcome};
use super::fall::{fall_once, landing_once, FallOutcome};
use super::fish::{fish_once, FishState};
use super::hold::{hold_once, MemWrite, Refuse};
use super::instant::{instant_once, InstantState, Kind};
use super::inv::{durability_once, durability_selfcheck, stacks_once};
use super::slot::{experience_selfcheck, restore, slot_once, SlotOutcome, SlotState};
use super::teleport::{teleport_once, teleport_selfcheck, TpError};
use crate::live::adapt::{ADAPTED_OFF, ADAPTED_SELF_CHECKED};
use crate::live::ecs::{EcsError, World};
use crate::live::mem::MemRead;
use crate::live::profile::{Profile, SlotTarget};
use crate::live::session::{decide_write, Inputs, OwnPlayer, SessionState};

/// Что включил пользователь.
#[derive(Clone, Debug, Default)]
pub struct Ctl {
    /// «Активировать» на странице «Трейнер»: все функции записи.
    pub arm: bool,
    /// Телепорт с «Карты» без трейнера (решение 31.12.2026): разрешена только запись телепорта и страховки
    /// от падения после него. Защиты те же: копия сейвов, проверки перед записью, чужие изменения игры.
    pub teleport_arm: bool,
    /// Папка бэкапа, сделанного в этом сеансе программы.
    pub backup: Option<String>,
    pub holds: BTreeSet<String>,
    /// Ввод пользователя для функций с числом (`slotHolds`), в единицах слота.
    pub values: BTreeMap<String, f64>,
    /// Разовые записи («Добавить опыт»): id и число — выполняются на ближайшем тике.
    pub once: Vec<(String, f64)>,
    /// Телепорт по карте: точка (x, z) в метрах и необязательная точная высота `y` (точка приземления
    /// быстрого перемещения) — выполняется на ближайшем тике.
    pub teleport: Option<(f64, f64, Option<f64>)>,
    /// Окно подписалось позже (карта при включённом трейнере): прислать текущее состояние заново.
    pub refresh: bool,
    /// Пользователь согласился включить трейнер на свой риск, хотя игру уже изменил чужой мод или
    /// программа. Действует только для процесса `process`: новый запуск игры — спросить снова.
    pub risk: bool,
    /// Процесс игры (pid, время запуска), к которому подключена служба. None — не знаем.
    pub process: Option<(u32, u64)>,
}
pub type SharedCtl = Arc<Mutex<Ctl>>;

pub fn lock(c: &SharedCtl) -> std::sync::MutexGuard<'_, Ctl> {
    c.lock().unwrap_or_else(|e| e.into_inner())
}

/// Служба подключилась к процессу игры `key`. Другой процесс (или неизвестный) — согласие
/// «на свой риск» снимается: о чужих изменениях новой игры спрашиваем заново.
pub fn game_process(c: &SharedCtl, key: Option<(u32, u64)>) {
    let mut c = lock(c);
    if key.is_none() || c.process != key {
        c.risk = false;
    }
    c.process = key;
}

/// Согласие «на свой риск» для процесса `seen` — того, что был при нажатии кнопки. Пока шла копия
/// сейвов, игра могла перезапуститься: тогда согласие не ставится (новый процесс — спросить снова).
/// Процесс неизвестен — тоже нет.
pub fn grant_risk(c: &mut Ctl, seen: Option<(u32, u64)>) {
    if seen.is_some() && c.process == seen {
        c.risk = true;
    }
}

/// Чужие изменения игры с учётом согласия пользователя: согласился — они запись не останавливают.
/// «Не удалось сверить» (`None`) согласием не снимается.
pub fn accept_foreign(risk: bool, foreign: Option<bool>) -> Option<bool> {
    if risk && foreign == Some(true) {
        Some(false)
    } else {
        foreign
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainerState {
    /// Пользователь включил запись.
    pub armed: bool,
    /// Дескриптор записи открыт, функции работают.
    pub writing: bool,
    pub backup: Option<String>,
    pub holds: Vec<String>,
    /// Почему запись сейчас не идёт (тексты для показа).
    pub reasons: Vec<String>,
    /// Включённые функции, ещё не проверенные в игре (только в отладочной сборке).
    pub unverified: Vec<String>,
    /// Последнее автоотключение и его причина.
    pub notice: Option<String>,
    /// Новая версия игры: функции, которые на ней недоступны (id «держать значение»).
    pub unavailable: Vec<String>,
    /// Ввод пользователя для функций с числом (как принят, в единицах слота).
    pub values: BTreeMap<String, f64>,
    /// Сколько запросов телепорта обработано (растёт на каждом, чтобы окно видело и повторный отказ).
    pub tp_seq: u32,
    /// Итог последнего телепорта: None — перенесли, текст — почему нет.
    pub tp_error: Option<String>,
    /// Пользователь согласился работать при чужих изменениях игры (до перезапуска игры).
    pub risk: bool,
    /// Телепорт с «Карты» разрешён без трейнера (`Ctl::teleport_arm`).
    pub teleport_armed: bool,
}

// Числа ввода конечны (команда отклоняет NaN) — сравнение рефлексивно.
impl Eq for TrainerState {}

/// Все функции «держать значение» страницы трейнера (id как в профиле без `hold.`).
pub const ALL_HOLDS: &[&str] = &[
    "health", "mana", "stamina", "oxygen", "fogResistance", "bodyHeat", FALL, DURABILITY, STACKS,
    "focus", "comfort", "critChance", "critDamage", "damageMelee", "damageRanged", "damageSpell", "bowDraw", "addXp", "xpMultiplier", "glide", "runSpeed", "noDamage",
    // Телепорт по карте (02.12, в игре не проверен):
    TELEPORT,
    // Время суток (разово) — синглтон времени суток (05.12):
    TIME_OF_DAY,
    // Станции производства и растения сразу до готового (18.12, instant.rs):
    INSTANT_PRODUCTION, INSTANT_GROWTH,
    // Рыба ловится сразу (23.12, fish.rs):
    INSTANT_CATCH,
];
/// Через сколько тиков (≈1 с) повторять самопроверку раскладки подстроенного профиля, если она не прошла.
const SELFCHECK_RETRY_TICKS: u32 = 10;
/// Текст, когда функция на этой версии игры недоступна (без технических слов).
pub const UNAVAILABLE_TEXT: &str = "недоступно на этой версии игры";
/// Код отказа телепорта на этой версии игры (интерфейс карты переводит: `map.tp.tp-version`).
pub const TP_VERSION: &str = "tp-version";

/// Столько тиков подряд (≈1 с) самопроверка не сходится — функция выключается (на один тик — пропуск:
/// игра могла пересчитывать максимум).
const SELF_CHECK_TICKS: u32 = 10;

/// Подстроенный профиль: включённую функцию из `ADAPTED_SELF_CHECKED`, чья самопроверка ещё не прошла
/// (после загрузки, возрождения, пока инвентарь не подгружен), держим включённой и ничего не пишем
/// столько тиков (по 100 мс ≈ 60 с); не прошла и за это время — выключаем.
const SELFCHECK_WAIT_TICKS: u32 = 600;

/// Смерть, телепорт, смена локации, загрузка: игра на миг убирает или пересоздаёт данные персонажа,
/// и проверка перед записью отказывает (компонента нет, заголовок или числа не те, другой rootId).
/// Запись при этом не делается. Функцию не выключаем: пропускаем тик, закрепляем игрока заново и ждём
/// столько тиков подряд (по 100 мс ≈ 60 с); не прошло — выключаем с уведомлением.
const HOLD_GRACE_TICKS: u32 = 600;
/// Сущность переехала сразу после записи — так бывает в миг возрождения; столько раз подряд — выключаем.
const MOVED_LIMIT: u32 = 3;

/// id функции «без урона от падения» (`hold.fall` в профиле).
pub const FALL: &str = "fall";
/// Отказ телепорта, когда игрок не в мире или игра недоступна.
/// Причины отказа телепорта — коды, интерфейс переводит их (`map.tp.*`).
pub const TP_UNAVAILABLE: &str = "tp-unavailable";

/// id телепорта по карте (`hold.teleport` в профиле).
pub const TELEPORT: &str = "teleport";
/// После телепорта гасим урон от падения, пока персонаж не приземлится, но не дольше стольких тиков
/// (по 100 мс ≈ 30 с): вдали от игрока земля прогружается не сразу, персонаж висит и падает позже.
pub const LANDING_TICKS: u32 = 300;
/// После переноса столько тиков (≈2 с) сверяем высоту: игра иногда оставляет прежнюю высоту при новых
/// координатах (живая игра 02.12: цель 811 м, персонаж на 1374 м). Тогда переносим ещё раз.
pub const TP_CHECK_TICKS: u32 = 20;
/// Выше цели больше чем на столько метров — высота не наша, перенос повторяем.
pub const TP_HIGH_M: f64 = 5.0;
/// Повторов переноса не больше стольких.
pub const TP_RETRIES: u8 = 2;

/// Сверка высоты после переноса.
#[derive(Clone, Copy, Debug)]
struct TpCheck {
    target: [f64; 3],
    ticks: u32,
    retries: u8,
}

/// Время суток: разово перевести часы вперёд к выбранному часу (daytime.rs).
pub const TIME_OF_DAY: &str = "timeOfDay";
/// После перевода часов столько тиков (≈3 с) ждём, что сервер и клиент показывают новое время.
const TOD_CHECK_TICKS: u32 = 30;
/// Ход часов не сверился за столько тиков (~5 с: игра на паузе, формула не та) — сказать.
const DAY_WAIT_TICKS: u32 = 50;
/// Уведомления о времени (окно переводит их своими словами).
const NOT_TAKEN: &str = "не применено — игра не приняла время";
const GAME_OWN: &str = "не применено — у игры своя скорость";

/// «Бесконечная прочность» (держать) и «Максимальный стак» (разово) — инвентари своего игрока (inv.rs).
pub const DURABILITY: &str = "durability";
/// «Моментальное производство» и «Моментальный рост» — станции и растения мира своего игрока (instant.rs).
pub const INSTANT_PRODUCTION: &str = "instantProduction";
pub const INSTANT_GROWTH: &str = "instantGrowth";
/// «Моментальный улов» — рыбалка своего игрока (fish.rs).
pub const INSTANT_CATCH: &str = "instantCatch";
pub const STACKS: &str = "stacks";

/// Состояние на время одного подключения к игре: дескриптор записи и запомненные rootId.
#[derive(Default)]
pub struct Run {
    writer: Option<Box<dyn MemWrite>>,
    roots: BTreeMap<String, u32>,
    /// «Моментальное производство» и «Моментальный рост»: найденные сущности и что им записали.
    instant: BTreeMap<String, InstantState>,
    /// «Моментальный улов»: записали ли уже этой рыбе.
    fish: FishState,
    /// Сколько тиков подряд не сходится самопроверка (новая версия игры).
    self_check: BTreeMap<String, u32>,
    /// Функции «держать слот»: что записали и что было до нас (для «× k» и восстановления).
    slots: BTreeMap<String, SlotState>,
    /// Сколько тиков подряд возврат «как было» не удался (игрок не опознан) — потом бросаем.
    restore_tries: BTreeMap<String, u32>,
    notice: Option<String>,
    last: Option<TrainerState>,
    /// Сколько ещё тиков гасить урон от падения после телепорта.
    landing: u32,
    /// После телепорта уже видели падение: следующее «на земле» — приземление, страховку снимаем.
    landing_fell: bool,
    tp_check: Option<TpCheck>,
    tp_seq: u32,
    tp_error: Option<String>,
    /// Подстроенный профиль: функции из `ADAPTED_SELF_CHECKED`, у которых живая самопроверка прошла.
    /// Сбрасывается на паузе (после неё игрок и мир могут быть другими).
    checked: BTreeSet<String>,
    /// Тиков до следующей попытки самопроверки.
    check_wait: u32,
    /// Подстроенный профиль: у функции нужный тип не найден в игре — для неё недоступно до конца подключения.
    unavail: BTreeSet<String>,
    /// Сколько тиков подряд включённая функция ждёт своей самопроверки (`SELFCHECK_WAIT_TICKS`).
    check_pending: BTreeMap<String, u32>,
    /// После перевода часов: цель (нс от полуночи) и сколько тиков ещё ждать.
    tod_check: Option<(i64, u32)>,
    /// Первый замер времени с текущей базой (когда сделан) — для сверки хода часов.
    day_sample: Option<(std::time::Instant, Daytime)>,
    /// Сколько тиков «время суток» ждёт сверки хода часов.
    tod_wait: u32,
    /// Отказы проверки перед записью подряд по функциям (`HOLD_GRACE_TICKS`, `MOVED_LIMIT`).
    strikes: BTreeMap<String, u32>,
    /// «Здоровье» = бессмертие: из `IMMORTAL` функции, которые не удержались при включённом здоровье
    /// (выключены с уведомлением). Не повторяем их, пока здоровье не выключат.
    implied_off: BTreeSet<String>,
}

/// id функции «Здоровье» (`hold.health`).
pub const HEALTH: &str = "health";
/// «Здоровье» = бессмертие (решение 14.12): вместе со здоровьем держим «Не получать урон» и защиту от
/// падения. Свои кнопки у них остаются и работают сами по себе.
pub const IMMORTAL: &[&str] = &["noDamage", FALL];

/// Что держим на этом тике: включённые пользователем функции и то, что включает «Здоровье».
fn effective_holds(holds: &BTreeSet<String>, implied_off: &BTreeSet<String>) -> BTreeSet<String> {
    let mut eff = holds.clone();
    if holds.contains(HEALTH) {
        eff.extend(IMMORTAL.iter().filter(|id| !implied_off.contains(**id)).map(|id| id.to_string()));
    }
    eff
}

/// Функция не удержалась: снять её. Входит в бессмертие при включённом «Здоровье» — не повторять, пока оно включено.
fn drop_hold(holds: &mut BTreeSet<String>, implied_off: &mut BTreeSet<String>, eff: &mut BTreeSet<String>, id: &str) {
    if IMMORTAL.contains(&id) && holds.contains(HEALTH) {
        implied_off.insert(id.to_string());
    }
    holds.remove(id);
    eff.remove(id);
}

/// Можно ли держать функцию на этом тике: `Some((доступна, проверена))`; `None` — на подстроенном
/// профиле самопроверка ещё не прошла: пропустить тик, ничего не писать, удержание не снимать
/// (не дольше `SELFCHECK_WAIT_TICKS` подряд, потом — «недоступно»).
fn hold_ok(pending: &mut BTreeMap<String, u32>, unavail: &BTreeSet<String>, checked: &BTreeSet<String>, profile: &Profile, id: &str) -> Option<(bool, bool)> {
    if unavail.contains(id) {
        return Some((false, false));
    }
    let r = feature_ok_in(profile, id, checked);
    if r.0 || !profile.adapted || !ADAPTED_SELF_CHECKED.contains(&id) {
        pending.remove(id);
        return Some(r);
    }
    let n = pending.entry(id.to_string()).or_default();
    *n += 1;
    if *n < SELFCHECK_WAIT_TICKS {
        return None;
    }
    pending.remove(id);
    Some(r)
}

/// Сверенный замер времени: серверная копия с той же базой, что и первый замер, не меньше секунды
/// назад, и часы за это время ушли как положено (`daytime::rate_ok`). Иначе None (замер запомнен).
fn day_checked(slot: &mut Option<(std::time::Instant, Daytime)>, mem: &dyn MemRead, profile: &Profile, client: u64, worlds: &[World]) -> Option<Daytime> {
    let l = profile.ecs.daytime.as_ref()?;
    let Ok(cur) = daytime::sample(mem, &profile.ecs, l, client, worlds) else {
        *slot = None;
        return None;
    };
    let now = std::time::Instant::now();
    if let Some((t, first)) = slot.filter(|(_, d)| d.same_base(&cur)) {
        let real = now.duration_since(t).as_nanos().min(i64::MAX as u128) as i64;
        if daytime::rate_ok(&first, &cur, real) {
            return Some(cur);
        }
        if real < daytime::RATE_MIN_NS {
            return None;
        }
    }
    *slot = Some((now, cur)); // новая база или не сошлось (часы ещё не пересчитаны) — замер заново
    None
}

/// Столько тиков подряд (≈1 с) пробуем вернуть «как было», пока игрок не опознан.
const RESTORE_TICKS: u32 = 10;

/// Функция описана в профиле как `hold.<id>` и проверена в игре. В отладочной сборке снимается
/// (и в тестовой сборке `trainer-unverified`) только требование «проверена» (для опыта, с пометкой); без записи в профиле — нельзя никогда.
/// На подстроенном профиле (новая версия игры) функции из `ADAPTED_OFF` недоступны — без обхода в
/// отладочной сборке; из них возвращаются только прошедшие самопроверку (`checked`).
/// Выключено файлом поддержки: при подключении (`profile.off`) или позже (файл добавлен при работающей игре).
fn support_off(profile: &Profile, id: &str) -> bool {
    profile.off.contains(id) || crate::live::support::is_off(&profile.exe_sha256, id)
}

fn feature_ok_in(profile: &Profile, id: &str, checked: &BTreeSet<String>) -> (bool, bool) {
    // Выключено файлом поддержки — недоступно на любом профиле, без обхода.
    if support_off(profile, id) {
        return (false, false);
    }
    if profile.adapted && ADAPTED_OFF.contains(&id) && !(ADAPTED_SELF_CHECKED.contains(&id) && checked.contains(id)) {
        return (false, false);
    }
    let Some(f) = profile.feature(&format!("hold.{id}")).filter(|f| f.kind == "hold") else { return (false, false) };
    // Решение 15.12.2026: пометка «проверена в игре» функцию не ограничивает и в интерфейсе не показывается.
    let _ = f;
    (true, true)
}

/// Статическая часть: без самопроверок (на подстроенном профиле пять функций выключены).
fn feature_ok(profile: &Profile, id: &str) -> (bool, bool) {
    feature_ok_in(profile, id, &BTreeSet::new())
}

/// Тип компонента не найден в реестре серверного мира игры (на новой версии его могли переименовать).
fn type_missing(mem: &dyn MemRead, profile: &Profile, client: u64, worlds: &[World], e: &Refuse, hashes: &[u32]) -> bool {
    if !profile.adapted || *e != Refuse::Ecs(EcsError::NotFound) {
        return false;
    }
    let mut any = false;
    for w in worlds.iter().filter(|w| w.kind == crate::live::ecs::KIND_SERVER && w.base != client) {
        for &h in hashes {
            match crate::live::ecs::type_index(mem, &profile.ecs, w.base, h) {
                Err(EcsError::NotFound) => any = true,
                _ => {}
            }
        }
    }
    any
}

/// Синглтон `name` не найден в серверном мире (на новой версии его могли переименовать).
fn type_missing_singleton(mem: &dyn MemRead, profile: &Profile, client: u64, worlds: &[World], e: &Refuse, name: &str) -> bool {
    if !profile.adapted || *e != Refuse::Ecs(EcsError::NotFound) {
        return false;
    }
    worlds
        .iter()
        .filter(|w| w.kind == crate::live::ecs::KIND_SERVER && w.base != client)
        .any(|w| crate::live::ecs::find_singleton(mem, &profile.ecs, w.base, name) == Err(EcsError::NotFound))
}

/// Текст отказа: на подстроенном профиле — «недоступно на этой версии игры», иначе — «не проверена в игре».
fn off_notice(profile: &Profile, id: &str, unavail: &BTreeSet<String>) -> String {
    if support_off(profile, id) || (profile.adapted && (ADAPTED_OFF.contains(&id) || unavail.contains(id))) {
        format!("{id}: {UNAVAILABLE_TEXT}")
    } else {
        format!("{id}: {UNAVAILABLE_TEXT}")
    }
}

/// Игры нет (процесс исчез): запись выключена совсем, все удержания сняты, разовое и телепорт не копятся.
/// Бэкап этого сеанса остаётся. true — запись была включена. Включает снова пользователь вручную.
pub fn disarm_for_exit(c: &SharedCtl) -> bool {
    let mut c = lock(c);
    let was = c.arm;
    c.arm = false;
    c.teleport_arm = false;
    c.risk = false; // игра закрыта — согласие «на свой риск» было только для неё
    c.holds.clear();
    c.once.clear();
    c.teleport = None;
    was
}

/// Ввод пользователя для функции `id`: в пределах профиля. Нет такой функции с вводом — ошибка.
pub fn input_value(profile: &Profile, id: &str, value: f64) -> Result<f64, String> {
    if id == TIME_OF_DAY {
        if profile.ecs.daytime.is_none() {
            return Err("у функции нет числа".into());
        }
        if !value.is_finite() {
            return Err("не число".into());
        }
        return Ok(value.clamp(0.0, 24.0) % 24.0);
    }
    let h = profile.ecs.slot_holds.iter().find(|h| h.id == id).ok_or("у функции нет числа")?;
    let (lo, hi) = h.target.input_range().ok_or("у функции нет числа")?;
    if !value.is_finite() {
        return Err("не число".into());
    }
    Ok(match h.target {
        SlotTarget::Add { .. } => value.round().clamp(lo, hi),
        _ => value.clamp(lo, hi),
    })
}

/// Разовая ли функция (кнопка, а не «держать»): «Максимальный стак», время суток, «Добавить опыт».
pub fn is_once(profile: &Profile, id: &str) -> bool {
    id == STACKS || (id == TIME_OF_DAY && profile.ecs.daytime.is_some()) || profile.ecs.slot_holds.iter().any(|h| h.id == id && h.target.once())
}

/// Отказ при записи функции `id`: true — пропустить тик и держать дальше (игрок закрепляется заново),
/// false — выключать. Ошибка самой записи в память — сразу выключать. Поля `Run` по отдельности:
/// на тике дескриптор записи уже занят.
fn grace(strikes: &mut BTreeMap<String, u32>, roots: &mut BTreeMap<String, u32>, slots: &mut BTreeMap<String, SlotState>, id: &str, e: &Refuse) -> bool {
    let (key, limit) = match e {
        // Самопроверка новой версии игры считается своим счётчиком (SELF_CHECK_TICKS).
        Refuse::Write(_) | Refuse::SelfCheck => return false,
        // Ошибка разбора памяти может прийти и после записи (сверка «не переехала ли сущность») —
        // строже, как переезд.
        Refuse::MovedDuringWrite | Refuse::Ecs(_) => (format!("{id}/moved"), MOVED_LIMIT),
        _ => (id.to_string(), HOLD_GRACE_TICKS),
    };
    let n = strikes.entry(key.clone()).or_default();
    *n += 1;
    if *n >= limit {
        strikes.remove(&key);
        return false;
    }
    roots.remove(id);
    if let Some(st) = slots.get_mut(id) {
        st.root = None;
        st.last = None;
    }
    true
}

/// Функция `id` снова записала — прежние отказы не в счёт.
fn grace_ok(strikes: &mut BTreeMap<String, u32>, id: &str) {
    strikes.remove(id);
    strikes.remove(&format!("{id}/moved"));
}

fn soft(e: &Refuse) -> bool {
    // Не в мире / загрузка / рваное чтение — просто пропускаем тик. Mismatch — клиент и сервер на миг
    // разошлись (быстрое перемещение игры между шпилями, быстрое падение; живая проба 03.12): не пишем,
    // но и не выключаем — на следующем тике миры снова сходятся.
    matches!(e, Refuse::Torn | Refuse::Ecs(EcsError::NotFound | EcsError::BadPointer(_) | EcsError::Torn | EcsError::Mem(_) | EcsError::Mismatch))
}

impl Run {
    /// Вернуть «как было» функции «держать слот», которых нет в `keep` (пока дескриптор записи открыт).
    /// `write` false — только забыть (чужие патчи: в игру ничего не пишем). Ошибки не мешают выключению.
    /// Нет дескриптора, а возвращать есть что, или игрок на этом тике не опознан — состояние остаётся
    /// «к возврату» до тика, где получится (не дольше `RESTORE_TICKS` подряд).
    fn restore_removed(&mut self, keep: &BTreeSet<String>, mem: &dyn MemRead, profile: &Profile, client: u64, worlds: &[World], write: bool) {
        let gone: Vec<String> = self.slots.keys().filter(|k| !keep.contains(*k)).cloned().collect();
        for id in gone {
            let st = self.slots.get(&id).cloned().unwrap_or_default();
            let hold = profile.ecs.slot_holds.iter().find(|h| h.id == id);
            if let (true, Some(h)) = (write, hold) {
                match &self.writer {
                    Some(w) => {
                        if restore(mem, w.as_ref(), &profile.ecs, client, worlds, h, &st).is_err() {
                            // любая ошибка возврата — повтор на следующих тиках (restore сам сверяет игрока и
                            // при сомнении ничего не пишет); не вышло за RESTORE_TICKS — сказать пользователю
                            let n = self.restore_tries.entry(id.clone()).or_default();
                            *n += 1;
                            if *n < RESTORE_TICKS {
                                continue;
                            }
                            self.notice = Some(format!("{id}: не возвращено"));
                        }
                    }
                    None if st.pending() => continue,
                    None => {}
                }
            }
            self.slots.remove(&id);
            self.restore_tries.remove(&id);
        }
    }

    /// Есть слоты, которые ещё надо вернуть «как было».
    pub fn has_pending(&self) -> bool {
        self.slots.values().any(SlotState::pending)
    }

    /// Нужен ли ещё один шаг при остановке: дескриптор записи открыт или есть что возвращать.
    pub fn needs_final(&self) -> bool {
        self.writer.is_some() || self.has_pending()
    }

    /// Пауза без принятого кадра (меню, загрузка): дескриптор закрыт, rootId забыты (после неё игрок
    /// может быть другим), а что записали и что было до нас — помним (база «× k» не умножается повторно,
    /// выключенное возвращается на ближайшем тике с записью).
    pub fn pause(&mut self, notice: Option<String>) {
        self.writer = None;
        // Страховку после телепорта не снимаем: сразу после переноса игрок на миг не опознаётся.
        // Срок идёт и на паузе — в меню она не висит вечно.
        self.landing = self.landing.saturating_sub(1);
        self.roots.clear();
        self.instant.clear();
        self.fish = FishState::default();
        self.checked.clear();
        self.check_wait = 0;
        self.strikes.clear();
        // после паузы (перезаход, загрузка) части бессмертия пробуем снова
        self.implied_off.clear();
        for st in self.slots.values_mut() {
            st.root = None;
            st.last = None;
        }
        if notice.is_some() {
            self.notice = notice;
        }
    }

    /// Окну показали состояние не из этого `Run` (пауза сервиса: меню, загрузка, сон). Следующий тик
    /// должен прислать своё состояние, даже если оно совпадает с тем, что было до паузы, — иначе окно
    /// останется с причиной паузы и разовые кнопки («Максимальный стак», «Добавить опыт») погаснут.
    pub fn republish(&mut self) {
        self.last = None;
    }

    /// Запрос телепорта снят без исполнения (игрок не в мире): итог — отказ.
    pub fn teleport_dropped(&mut self) {
        self.tp_seq = self.tp_seq.wrapping_add(1);
        self.tp_error = Some(TP_UNAVAILABLE.into());
    }

    /// (счётчик запросов, итог последнего) — для состояния окна.
    pub fn teleport_result(&self) -> (u32, Option<String>) {
        (self.tp_seq, self.tp_error.clone())
    }

    /// Подстроенный профиль: живая самопроверка раскладки (только чтение) для функций, которые она
    /// может вернуть. Прошла — функция доступна до паузы; не прошла — повтор через `SELFCHECK_RETRY_TICKS`.
    fn run_selfchecks(&mut self, mem: &dyn MemRead, profile: &Profile, client: u64, worlds: &[World]) {
        if !profile.adapted {
            return;
        }
        if self.check_wait > 0 {
            self.check_wait -= 1;
            return;
        }
        let lay = &profile.ecs;
        let mut failed = false;
        for id in ADAPTED_SELF_CHECKED {
            if self.checked.contains(*id) || self.unavail.contains(*id) || profile.feature(&format!("hold.{id}")).is_none() {
                continue;
            }
            let pass = match *id {
                TELEPORT => lay.teleport.as_ref().is_some_and(|ty| teleport_selfcheck(mem, lay, client, worlds, ty).is_ok()),
                DURABILITY => lay.inventory.as_ref().is_some_and(|inv| durability_selfcheck(mem, lay, client, worlds, inv).is_ok()),
                TIME_OF_DAY => lay.daytime.as_ref().is_some_and(|l| daytime::selfcheck(mem, lay, l, client, worlds).is_ok()),
                xp => lay.slot_holds.iter().find(|h| h.id == xp).is_some_and(|h| experience_selfcheck(mem, lay, client, worlds, h).is_ok()),
            };
            if pass {
                self.checked.insert(id.to_string());
            } else {
                failed = true;
            }
        }
        if failed {
            self.check_wait = SELFCHECK_RETRY_TICKS;
        }
    }

    pub fn holding(&self) -> bool {
        (self.writer.is_some() && !self.roots.is_empty()) || self.landing > 0
    }

    /// Один тик. `open(risk)` открывает дескриптор записи; `risk` — пользователь согласился на чужие
    /// изменения игры (свежая сверка перед открытием их тогда не считает отказом). Возвращает состояние,
    /// если оно изменилось.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        ctl: &SharedCtl,
        mem: &dyn MemRead,
        profile: &Profile,
        client: u64,
        worlds: &[World],
        own: OwnPlayer,
        foreign: Option<bool>,
        open: &mut dyn FnMut(bool) -> Result<Box<dyn MemWrite>, String>,
    ) -> Option<TrainerState> {
        let mut c = lock(ctl);
        if std::mem::take(&mut c.refresh) {
            self.last = None;
        }
        let risk = c.risk;
        let foreign = accept_foreign(risk, foreign);
        let mut reasons = Vec::new();
        let mut unverified = Vec::new();
        if foreign == Some(true) && (c.arm || c.teleport_arm) {
            if c.arm {
                self.notice = Some("в коде игры чужие изменения — запись выключена".into());
            }
            c.arm = false;
            c.teleport_arm = false;
            c.holds.clear();
        }
        // Запись вообще разрешена: трейнером или телепортом с карты (тогда держать нечего — только телепорт).
        let write_on = c.arm || c.teleport_arm;
        if !c.arm || foreign == Some(true) {
            // Выключили — вернуть «как было» то, что ещё держим (только если в слоте наше значение).
            // Дескриптора нет (была пауза), а возвращать есть что — открываем ради возврата, но только
            // если игрок опознан; нечего возвращать — дескриптор не открываем.
            if foreign != Some(true) && self.writer.is_none() && self.has_pending() {
                let d = decide_write(&Inputs {
                    build_known: Some(true),
                    foreign_patches: foreign,
                    feature_verified: Some(true),
                    backup_done: Some(c.backup.is_some()),
                    own_player: own,
                    session: SessionState::Unknown,
                    players_in_server: None,
                });
                if d.allowed {
                    if let Ok(w) = open(risk) {
                        self.writer = Some(w);
                    }
                }
            }
            self.restore_removed(&BTreeSet::new(), mem, profile, client, worlds, foreign != Some(true));
        }
        if !c.arm {
            // Трейнер выключен: ничего из его функций не пишем, даже если запись открыта ради телепорта с карты
            // (разовое, поставленное до выключения, и сверка времени суток — тоже снимаются).
            c.holds.clear();
            c.once.clear();
            self.tod_check = None;
            self.day_sample = None;
            self.tod_wait = 0;
        }
        if !write_on {
            self.writer = None;
            self.roots.clear();
            self.instant.clear();
            self.fish = FishState::default();
        } else {
            let d = decide_write(&Inputs {
                build_known: Some(true),
                foreign_patches: foreign,
                feature_verified: Some(true), // проверка — по каждой функции ниже
                backup_done: Some(c.backup.is_some()),
                own_player: own,
                session: SessionState::Unknown,
                players_in_server: None,
            });
            if d.allowed {
                self.run_selfchecks(mem, profile, client, worlds);
            }
            if !d.allowed {
                // Пауза: после неё игрок может быть другим (перезаход) — rootId закрепляем заново.
                // Что записали и что было до нас — помним (база «× k» не должна умножаться повторно).
                self.pause(None);
                reasons = d.reasons.iter().map(|r| r.text().to_string()).collect();
            } else if self.writer.is_none() && (!c.holds.is_empty() || !c.once.is_empty() || c.teleport.is_some() || self.landing > 0 || self.has_pending()) {
                match open(risk) {
                    Ok(w) => self.writer = Some(w),
                    Err(e) => {
                        if c.arm {
                            self.notice = Some(format!("игра не открылась на запись: {e}"));
                        }
                        c.arm = false;
                        c.teleport_arm = false;
                        c.holds.clear();
                    }
                }
            }
            if !c.holds.contains(HEALTH) {
                self.implied_off.clear();
            }
            let mut eff = effective_holds(&c.holds, &self.implied_off);
            if self.writer.is_some() {
                let keep = eff.clone();
                self.restore_removed(&keep, mem, profile, client, worlds, true);
            }
            if !d.allowed {
                // Разовое не копим на потом: пользователь увидит, что не вышло.
                for (id, _) in std::mem::take(&mut c.once) {
                    self.notice = Some(format!("{id}: не применено — игра сейчас недоступна"));
                }
                if c.teleport.take().is_some() {
                    self.teleport_dropped();
                }
                // Страховку после телепорта не снимаем: на миг после переноса игрок не опознаётся,
                // а падение начнётся позже. Тики идут — срок всё равно истечёт.
                self.landing = self.landing.saturating_sub(1);
            }
            if let Some(w) = &self.writer {
                // Телепорт по карте — первым: «держать» на этом тике читают уже новое место.
                if let Some((x, z, y)) = c.teleport.take() {
                    self.tp_seq = self.tp_seq.wrapping_add(1);
                    let (ok, verified) = if self.unavail.contains(TELEPORT) { (false, false) } else { feature_ok_in(profile, TELEPORT, &self.checked) };
                    self.tp_error = match profile.ecs.teleport.as_ref().filter(|_| ok) {
                        None => Some(if profile.adapted { TP_VERSION } else { "Телепорт недоступен на этой версии игры" }.into()),
                        Some(ty) => {
                            if !verified {
                                unverified.push(TELEPORT.to_string());
                            }
                            match teleport_once(mem, w.as_ref(), &profile.ecs, client, worlds, ty, x, z, y) {
                                Ok(t) => {
                                    self.landing = LANDING_TICKS;
                                    self.landing_fell = false;
                                    self.tp_check = Some(TpCheck { target: t, ticks: TP_CHECK_TICKS, retries: 0 });
                                    None
                                }
                                Err(TpError::OffMap) => Some("tp-off-map".into()),
                                Err(TpError::Dead) => Some("tp-dead".into()),
                                Err(_) => Some("tp-retry".into()),
                            }
                        }
                    };
                }
                // После телепорта персонаж появляется над землёй — урон от падения гасим (как «без урона от падения»).
                // Игра оставила прежнюю высоту при новых координатах — переносим ещё раз.
                if let Some(mut chk) = self.tp_check.take() {
                    chk.ticks = chk.ticks.saturating_sub(1);
                    let mut pick = vec![World { base: client, kind: crate::live::ecs::KIND_CLIENT }];
                    pick.extend(worlds.iter().filter(|x| x.kind == crate::live::ecs::KIND_SERVER && x.base != client).cloned());
                    if let (Ok(own), Some(ty)) = (crate::live::player::own_server_player(mem, &profile.ecs, &pick), profile.ecs.teleport.as_ref()) {
                        let (p, t) = (own.position, chk.target);
                        let here = (p.x - t[0]).abs() < 2.0 && (p.z - t[2]).abs() < 2.0;
                        // повтор — по тем же правилам, что и сам телепорт (на подстроенном профиле самопроверка могла сброситься)
                        let allowed = !self.unavail.contains(TELEPORT) && feature_ok_in(profile, TELEPORT, &self.checked).0;
                        if allowed && here && p.y > t[1] + TP_HIGH_M && chk.retries < TP_RETRIES {
                            if teleport_once(mem, w.as_ref(), &profile.ecs, client, worlds, ty, t[0], t[2], Some(t[1])).is_ok() {
                                chk.retries += 1;
                                chk.ticks = TP_CHECK_TICKS;
                                self.landing = LANDING_TICKS;
                                self.landing_fell = false;
                            }
                        }
                    }
                    if chk.ticks > 0 {
                        self.tp_check = Some(chk);
                    }
                }
                if self.landing > 0 {
                    self.landing -= 1;
                    // Гашение падения пишет FallDamage: выключено файлом поддержки («fall») — не пишем.
                    let fall_type = profile.ecs.fall_damage.as_ref().filter(|_| !support_off(profile, FALL));
                    match fall_type.map(|ty| landing_once(mem, w.as_ref(), &profile.ecs, client, worlds, ty)) {
                        Some(Ok(FallOutcome::Ground)) if self.landing_fell => self.landing = 0, // приземлился
                        Some(Ok(FallOutcome::Lowered { .. } | FallOutcome::Low)) => self.landing_fell = true,
                        None => self.landing = 0, // на этой версии нечем гасить
                        _ => {}
                    }
                }
                // Разовые записи — до «держать»: «прирост × k» того же компонента в этот тик не считаем.
                let mut touched = BTreeSet::new();
                // Сверенный замер времени — только когда он нужен (время суток ждёт).
                let day_ok = if c.once.iter().any(|(i, _)| i == TIME_OF_DAY) {
                    day_checked(&mut self.day_sample, mem, profile, client, worlds)
                } else {
                    self.day_sample = None;
                    None
                };
                // Время суток: только последний выбор (две кнопки подряд — один перевод).
                let mut once = std::mem::take(&mut c.once);
                if let Some(last) = once.iter().rposition(|(i, _)| i == TIME_OF_DAY) {
                    let mut i = 0;
                    once.retain(|(id, _)| {
                        i += 1;
                        id != TIME_OF_DAY || i - 1 == last
                    });
                }
                let mut again = Vec::new();
                for (id, value) in once {
                    let (ok, verified) = if self.unavail.contains(&id) { (false, false) } else { feature_ok_in(profile, &id, &self.checked) };
                    if id == TIME_OF_DAY {
                        let Some(l) = profile.ecs.daytime.as_ref().filter(|_| ok) else {
                            self.notice = Some(off_notice(profile, &id, &self.unavail));
                            continue;
                        };
                        if !verified {
                            unverified.push(id.clone());
                        }
                        match daytime::set_time_once(mem, w.as_ref(), &profile.ecs, l, client, worlds, value, day_ok.as_ref()) {
                            Ok(TodOutcome::Moved(target)) => {
                                self.tod_check = Some((target, TOD_CHECK_TICKS));
                                self.tod_wait = 0;
                                self.day_sample = None;
                            }
                            Ok(TodOutcome::Near) => self.tod_wait = 0,
                            Ok(TodOutcome::Wait) => {
                                self.tod_wait += 1;
                                if self.tod_wait < DAY_WAIT_TICKS {
                                    again.push((id.clone(), value));
                                } else {
                                    self.tod_wait = 0;
                                    self.notice = Some(format!("{id}: {NOT_TAKEN}"));
                                }
                            }
                            Ok(TodOutcome::GameOwn) => {
                                self.tod_wait = 0;
                                self.notice = Some(format!("{id}: {GAME_OWN}"));
                            }
                            Err(e) if type_missing_singleton(mem, profile, client, worlds, &e, &l.name) => {
                                self.unavail.insert(id.clone());
                                self.notice = Some(off_notice(profile, &id, &self.unavail));
                            }
                            Err(e) if soft(&e) => {
                                self.tod_wait += 1;
                                if self.tod_wait < DAY_WAIT_TICKS {
                                    again.push((id.clone(), value));
                                } else {
                                    self.tod_wait = 0;
                                    self.notice = Some(format!("{id}: {NOT_TAKEN}"));
                                }
                            }
                            Err(e) => self.notice = Some(format!("{id}: не применено — {e:?}")),
                        }
                        continue;
                    }
                    if id == STACKS {
                        let Some(inv) = profile.ecs.inventory.as_ref().filter(|_| ok) else {
                            self.notice = Some(off_notice(profile, &id, &self.unavail));
                            continue;
                        };
                        if !verified {
                            unverified.push(id.clone());
                        }
                        match stacks_once(mem, w.as_ref(), &profile.ecs, client, worlds, inv) {
                            Ok(0) => self.notice = Some(format!("{id}: не применено — уже полные")),
                            Ok(_) => {}
                            Err(e) if type_missing(mem, profile, client, worlds, &e, &[inv.setup.hash, inv.inventory.hash]) => {
                                self.unavail.insert(id.clone());
                                self.notice = Some(off_notice(profile, &id, &self.unavail));
                            }
                            Err(e) => self.notice = Some(format!("{id}: не применено — {e:?}")),
                        }
                        continue;
                    }
                    let Some(h) = profile.ecs.slot_holds.iter().find(|h| h.id == id && h.target.once()).filter(|_| ok) else {
                        self.notice = Some(off_notice(profile, &id, &self.unavail));
                        continue;
                    };
                    if !verified {
                        unverified.push(id.clone());
                    }
                    let mut st = SlotState::default();
                    match slot_once(mem, w.as_ref(), &profile.ecs, client, worlds, h, &mut st, Some(value)) {
                        Ok(SlotOutcome::Wrote { .. }) => {
                            touched.insert(h.ty.hash);
                        }
                        Ok(_) => self.notice = Some(format!("{id}: не применено — уже у порога")),
                        Err(e) if type_missing(mem, profile, client, worlds, &e, &[h.ty.hash]) => {
                            self.unavail.insert(id.clone());
                            self.notice = Some(off_notice(profile, &id, &self.unavail));
                        }
                        Err(e) => self.notice = Some(format!("{id}: не применено — {e:?}")),
                    }
                }
                c.once.extend(again); // время суток ждёт сверки хода часов — на следующий тик
                for (id, st) in self.slots.iter_mut() {
                    if profile.ecs.slot_holds.iter().any(|h| &h.id == id && touched.contains(&h.ty.hash)) {
                        st.last = None;
                    }
                }
                for id in eff.clone() {
                    if let Some(h) = profile.ecs.slot_holds.iter().find(|h| h.id == id && !h.target.once()) {
                        let Some((ok, verified)) = hold_ok(&mut self.check_pending, &self.unavail, &self.checked, profile, &id) else { continue };
                        if !ok {
                            drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                            self.notice = Some(off_notice(profile, &id, &self.unavail));
                            continue;
                        }
                        if !verified {
                            unverified.push(id.clone());
                        }
                        if touched.contains(&h.ty.hash) {
                            continue;
                        }
                        let st = self.slots.entry(id.clone()).or_default();
                        match slot_once(mem, w.as_ref(), &profile.ecs, client, worlds, h, st, c.values.get(&id).copied()) {
                            Ok(o) => {
                                self.roots.insert(id.clone(), o.root_id());
                                // функция снова держит значение — прежние неудачные попытки возврата не в счёт
                                self.restore_tries.remove(&id);
                                grace_ok(&mut self.strikes, &id);
                            }
                            Err(e) if soft(&e) => {
                                if type_missing(mem, profile, client, worlds, &e, &[h.ty.hash]) {
                                    drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                                    self.roots.remove(&id);
                                    self.unavail.insert(id.clone());
                                    self.notice = Some(off_notice(profile, &id, &self.unavail));
                                }
                            }
                            Err(e) if grace(&mut self.strikes, &mut self.roots, &mut self.slots, &id, &e) => {}
                            Err(e) => {
                                drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                                self.roots.remove(&id);
                                // Вернуть «как было» — restore сам заново проверит игрока и заголовок
                                // (при сомнении ничего не пишет). Не вышло — состояние остаётся «к возврату»:
                                // restore_removed повторит на следующих тиках.
                                if let Some(st) = self.slots.get(&id) {
                                    if restore(mem, w.as_ref(), &profile.ecs, client, worlds, h, st).is_ok() {
                                        self.slots.remove(&id);
                                    }
                                }
                                self.notice = Some(format!("{id}: выключено — {e:?}"));
                            }
                        }
                        continue;
                    }
                    if id == DURABILITY {
                        let Some((ok, verified)) = hold_ok(&mut self.check_pending, &self.unavail, &self.checked, profile, &id) else { continue };
                        let Some(inv) = profile.ecs.inventory.as_ref().filter(|_| ok) else {
                            drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                            self.notice = Some(off_notice(profile, &id, &self.unavail));
                            continue;
                        };
                        if !verified {
                            unverified.push(id.clone());
                        }
                        match durability_once(mem, w.as_ref(), &profile.ecs, client, worlds, inv) {
                            Ok(_) => {
                                self.roots.insert(id.clone(), 0);
                                grace_ok(&mut self.strikes, &id);
                            }
                            Err(e) if soft(&e) => {
                                if type_missing(mem, profile, client, worlds, &e, &[inv.setup.hash, inv.inventory.hash, inv.durability.hash]) {
                                    drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                                    self.roots.remove(&id);
                                    self.unavail.insert(id.clone());
                                    self.notice = Some(off_notice(profile, &id, &self.unavail));
                                }
                            }
                            Err(e) if grace(&mut self.strikes, &mut self.roots, &mut self.slots, &id, &e) => {}
                            Err(e) => {
                                drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                                self.roots.remove(&id);
                                self.notice = Some(format!("{id}: выключено — {e:?}"));
                            }
                        }
                        continue;
                    }
                    if id == INSTANT_PRODUCTION || id == INSTANT_GROWTH {
                        let (ok, verified) = if self.unavail.contains(&id) { (false, false) } else { feature_ok_in(profile, &id, &self.checked) };
                        let (ty, kind) = if id == INSTANT_PRODUCTION {
                            (profile.ecs.factory_station.as_ref(), Kind::Production)
                        } else {
                            (profile.ecs.dynamic_growth.as_ref(), Kind::Growth)
                        };
                        let Some(ty) = ty.filter(|_| ok) else {
                            drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                            self.notice = Some(off_notice(profile, &id, &self.unavail));
                            continue;
                        };
                        if !verified {
                            unverified.push(id.clone());
                        }
                        let st = self.instant.entry(id.clone()).or_default();
                        match instant_once(mem, w.as_ref(), &profile.ecs, client, worlds, ty, kind, st) {
                            Ok(_) => {
                                self.roots.insert(id.clone(), 0);
                                grace_ok(&mut self.strikes, &id);
                            }
                            Err(e) if type_missing(mem, profile, client, worlds, &e, &[ty.hash]) => {
                                drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                                self.roots.remove(&id);
                                self.unavail.insert(id.clone());
                                self.notice = Some(off_notice(profile, &id, &self.unavail));
                            }
                            Err(e) if soft(&e) => {}
                            Err(e) if grace(&mut self.strikes, &mut self.roots, &mut self.slots, &id, &e) => {}
                            Err(e) => {
                                drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                                self.roots.remove(&id);
                                self.notice = Some(format!("{id}: выключено — {e:?}"));
                            }
                        }
                        continue;
                    }
                    if id == INSTANT_CATCH {
                        // «Моментальный улов»: свой ServerFishing, одна запись на рыбу (fish.rs). Вернуть нечего.
                        let (ok, verified) = if self.unavail.contains(&id) { (false, false) } else { feature_ok_in(profile, &id, &self.checked) };
                        let Some(ty) = profile.ecs.server_fishing.as_ref().filter(|_| ok) else {
                            drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                            self.notice = Some(off_notice(profile, &id, &self.unavail));
                            continue;
                        };
                        if !verified {
                            unverified.push(id.clone());
                        }
                        match fish_once(mem, w.as_ref(), &profile.ecs, client, worlds, ty, &mut self.fish) {
                            Ok(_) => {
                                self.roots.insert(id.clone(), 0);
                                grace_ok(&mut self.strikes, &id);
                            }
                            Err(e) if type_missing(mem, profile, client, worlds, &e, &[ty.hash]) => {
                                drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                                self.roots.remove(&id);
                                self.unavail.insert(id.clone());
                                self.notice = Some(off_notice(profile, &id, &self.unavail));
                            }
                            Err(e) if soft(&e) => {}
                            Err(e) if grace(&mut self.strikes, &mut self.roots, &mut self.slots, &id, &e) => {}
                            Err(e) => {
                                drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                                self.roots.remove(&id);
                                self.notice = Some(format!("{id}: выключено — {e:?}"));
                            }
                        }
                        continue;
                    }
                    if id == FALL {
                        // «Без урона от падения»: свой FallDamage, отдельная цепочка (fall.rs).
                        let (ok, verified) = if self.unavail.contains(&id) { (false, false) } else { feature_ok_in(profile, &id, &self.checked) };
                        let Some(ty) = profile.ecs.fall_damage.as_ref().filter(|_| ok) else {
                            drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                            self.notice = Some(off_notice(profile, &id, &self.unavail));
                            continue;
                        };
                        if !verified {
                            unverified.push(id.clone());
                        }
                        match fall_once(mem, w.as_ref(), &profile.ecs, client, worlds, ty) {
                            Ok(_) => {
                                self.roots.insert(id.clone(), 0);
                                grace_ok(&mut self.strikes, &id);
                            }
                            // При быстром падении клиент и сервер могут разойтись больше допуска — пропуск тика.
                            Err(e) if type_missing(mem, profile, client, worlds, &e, &[ty.hash]) => {
                                drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                                self.roots.remove(&id);
                                self.unavail.insert(id.clone());
                                self.notice = Some(off_notice(profile, &id, &self.unavail));
                            }
                            Err(e) if soft(&e) => {}
                            Err(e) if grace(&mut self.strikes, &mut self.roots, &mut self.slots, &id, &e) => {}
                            Err(e) => {
                                drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                                self.roots.remove(&id);
                                self.notice = Some(format!("{id}: выключено — {e:?}"));
                            }
                        }
                        continue;
                    }
                    let Some(attr) = profile.ecs.attributes.iter().find(|a| a.id == id) else {
                        drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                        continue;
                    };
                    let (ok, verified) = if self.unavail.contains(&id) { (false, false) } else { feature_ok_in(profile, &id, &self.checked) };
                    if !ok {
                        drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                        self.notice = Some(off_notice(profile, &id, &self.unavail));
                        continue;
                    }
                    if !verified {
                        unverified.push(id.clone());
                    }
                    let res = hold_once(mem, w.as_ref(), &profile.ecs, client, worlds, attr, self.roots.get(&id).copied());
                    if res == Err(Refuse::SelfCheck) {
                        let n = self.self_check.entry(id.clone()).or_default();
                        *n += 1;
                        if *n < SELF_CHECK_TICKS {
                            continue;
                        }
                    }
                    self.self_check.remove(&id);
                    match res {
                        Ok(o) => {
                            self.roots.insert(id.clone(), o.root_id());
                            grace_ok(&mut self.strikes, &id);
                        }
                        Err(e) if soft(&e) => {
                            if type_missing(mem, profile, client, worlds, &e, &[attr.ty.hash]) {
                                drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                                self.roots.remove(&id);
                                self.unavail.insert(id.clone());
                                self.notice = Some(off_notice(profile, &id, &self.unavail));
                            }
                        }
                        Err(e) if grace(&mut self.strikes, &mut self.roots, &mut self.slots, &id, &e) => {}
                        Err(e) => {
                            drop_hold(&mut c.holds, &mut self.implied_off, &mut eff, &id);
                            self.roots.remove(&id);
                            self.notice = Some(format!("{id}: выключено — {e:?}"));
                        }
                    }
                }
            }
            // Перевели часы — сервер и клиент должны показать новое время; нет за ~3 с — сказать.
            if let (true, Some((target, ticks)), Some(l)) = (d.allowed, self.tod_check, profile.ecs.daytime.as_ref()) {
                let near = |wd: u64| daytime::read(mem, &profile.ecs, l, wd).is_ok_and(|(_, d)| daytime::tod_distance(d.time_of_day(), target) <= daytime::CHECK_TOLERANCE);
                let server = daytime::server_world(mem, &profile.ecs, client, worlds).ok();
                if server.is_some_and(near) && near(client) {
                    self.tod_check = None;
                } else if ticks <= 1 {
                    self.tod_check = None;
                    self.notice = Some(format!("{TIME_OF_DAY}: {NOT_TAKEN}"));
                } else {
                    self.tod_check = Some((target, ticks - 1));
                }
            }
            self.roots.retain(|k, _| eff.contains(k));
            // Выключенное, но ещё не возвращённое (запись была на паузе), остаётся «к возврату».
            self.slots.retain(|k, st| eff.contains(k) || st.pending());
            self.self_check.retain(|k, _| eff.contains(k));
            self.strikes.retain(|k, _| eff.contains(k.split('/').next().unwrap_or(k)));
            if c.holds.is_empty() && !self.has_pending() && self.landing == 0 {
                self.writer = None; // нечего держать и возвращать — дескриптор записи не держим открытым
            }
        }
        if !c.arm {
            self.slots.retain(|_, st| st.pending());
            self.implied_off.clear();
            c.once.clear();
            self.tod_check = None;
            self.day_sample = None;
            self.tod_wait = 0;
        }
        if !(c.arm || c.teleport_arm) {
            // Запись выключили (или не открылась) до переноса — карта должна узнать, что телепорта не было.
            if c.teleport.take().is_some() {
                self.teleport_dropped();
            }
            self.landing = 0;
        }
        let state = TrainerState {
            armed: c.arm,
            teleport_armed: c.teleport_arm,
            writing: self.writer.is_some(),
            backup: c.backup.clone(),
            holds: c.holds.iter().cloned().collect(),
            reasons,
            unverified,
            notice: self.notice.clone(),
            unavailable: if profile.adapted {
                ALL_HOLDS.iter().filter(|id| self.unavail.contains(**id) || (!feature_ok_in(profile, id, &self.checked).0 && !self.check_pending.contains_key(**id))).map(|s| s.to_string()).collect()
            } else {
                ALL_HOLDS.iter().filter(|id| support_off(profile, id)).map(|s| s.to_string()).collect()
            },
            values: c.values.clone(),
            tp_seq: self.tp_seq,
            tp_error: self.tp_error.clone(),
            risk,
        };
        drop(c);
        (self.last.as_ref() != Some(&state)).then(|| {
            self.last = Some(state.clone());
            state
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::attrs::{decode_attr, AttrRead};
    use crate::live::ecs::{self, scan_worlds, tests::layout, KIND_CLIENT, KIND_SERVER};
    use crate::live::mem::SnapshotMem;
    use crate::live::synth::{Synth, WorldSpec};
    use crate::trainer::hold::tests::FakeWriter;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn stamina(cur: i32, max: i32, root: u32) -> Vec<u8> {
        let mut b = vec![0u8; 40];
        b[0..4].copy_from_slice(&root.to_le_bytes());
        b[4] = 8;
        b[6] = 1;
        b[8..12].copy_from_slice(&cur.to_le_bytes());
        b[16..20].copy_from_slice(&max.to_le_bytes());
        b
    }

    struct World2 {
        mem: Rc<RefCell<SnapshotMem>>,
        client: u64,
        worlds: Vec<World>,
        profile: Profile,
        stamina_at: u64,
    }

    fn world(cur: i32) -> World2 {
        world_at(cur, [500.0, 50.0, 500.0])
    }

    /// Свой игрок на сервере в `server_pos` (клиент — в 500, 50, 500): далеко — миры «не сходятся».
    fn world_at(cur: i32, server_pos: [f64; 3]) -> World2 {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
        let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, entities: vec![(2, server_pos, true)], local_player: None });
        s.attach(sv.w, &sv.records[0], "stamina", &stamina(cur, 220, 7));
        let lay = s.lay.clone();
        let st = lay.attributes.iter().find(|a| a.id == "stamina").unwrap();
        let t = ecs::type_index(&s.mem, &lay, sv.w, st.ty.hash).unwrap();
        let rec = ecs::read_record(&s.mem, &lay, sv.records[0].1).unwrap();
        let stamina_at = ecs::component_addr(&s.mem, &lay, &rec, t, 40).unwrap().unwrap();
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let profile = crate::live::profile::all().remove(0);
        World2 { mem: Rc::new(RefCell::new(s.mem)), client: c.w, worlds, profile, stamina_at }
    }

    fn cur(w: &World2) -> i32 {
        let AttrRead::Ok(v) = decode_attr(&w.mem.borrow().read_vec(w.stamina_at, 40).unwrap(), 8) else { panic!() };
        v.slots[0]
    }

    /// Писатель поверх общей памяти теста (FakeWriter берёт ссылку — тут держим Rc).
    struct RcWriter(Rc<RefCell<SnapshotMem>>, Rc<RefCell<u32>>);
    impl MemWrite for RcWriter {
        fn write(&self, addr: u64, bytes: &[u8]) -> Result<(), crate::live::mem::MemError> {
            *self.1.borrow_mut() += 1;
            let f = FakeWriter { mem: &self.0, log: RefCell::default() };
            f.write(addr, bytes)
        }
        fn write_block(&self, addr: u64, bytes: &[u8]) -> Result<(), crate::live::mem::MemError> {
            *self.1.borrow_mut() += 1;
            let f = FakeWriter { mem: &self.0, log: RefCell::default() };
            f.write_block(addr, bytes)
        }
    }

    /// Свой игрок у алтаря мира «442» с компонентами телепорта; профиль — с `hold.teleport` (не проверен).
    fn tp_world() -> (World2, u64, [u64; 3]) {
        tp_world_with(false, None)
    }

    /// То же; `adapted` — профиль новой версии игры (точные шаги компонентов), `last` — LastTransform игрока.
    fn tp_world_with(adapted: bool, last: Option<[f64; 3]>) -> (World2, u64, [u64; 3]) {
        let mut s = Synth::new(layout());
        s.exact = adapted;
        s.lay.exact_sizes = adapted;
        let n = |name: &str, size| crate::live::profile::TypeInfo { name: name.into(), hash: ecs::fnv1a32(name.as_bytes()), size };
        let tt = crate::live::profile::TeleportTypes { last_transform: n("keen::ecs::LastTransform", 72), teleport_count: n("keen::ecs::TeleportCount", 16) };
        s.lay.teleport = Some(tt.clone());
        let ws = s.lay.world_size;
        let own = [3737.7, 843.5, 1428.0];
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, own, true)], local_player: Some(2) });
        let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, entities: vec![(2, own, true)], local_player: None });
        let mut lt_bytes = vec![0u8; 72];
        for (k, v) in last.unwrap_or([0.0; 3]).iter().enumerate() {
            lt_bytes[8 * k..8 * k + 8].copy_from_slice(&crate::trainer::teleport::q32(*v));
        }
        s.attach(sv.w, &sv.records[0], "lastTransform", &lt_bytes);
        s.attach(sv.w, &sv.records[0], "teleportCount", &[0u8; 16]);
        let fdt = n("keen::ecs::FallDamage", 16);
        s.lay.fall_damage = Some(fdt.clone());
        s.attach(sv.w, &sv.records[0], "fallDamage", &[0u8; 16]);
        let hb = crate::trainer::teleport::tests::health(&s.lay, 100);
        s.attach(sv.w, &sv.records[0], "health", &hb);
        let lay = s.lay.clone();
        let t = ecs::type_index(&s.mem, &lay, sv.w, tt.teleport_count.hash).unwrap();
        let rec = ecs::read_record(&s.mem, &lay, sv.records[0].1).unwrap();
        let tc = ecs::component_addr(&s.mem, &lay, &rec, t, 16).unwrap().unwrap();
        let t = ecs::type_index(&s.mem, &lay, sv.w, fdt.hash).unwrap();
        let fd = ecs::component_addr(&s.mem, &lay, &rec, t, 16).unwrap().unwrap();
        // Позиция в мирах сервера и клиента: клиент догоняет сервер после переноса.
        let ct = |wb: u64, r: u64| {
            let t = ecs::type_index(&s.mem, &lay, wb, lay.current_transform.hash).unwrap();
            let rec = ecs::read_record(&s.mem, &lay, r).unwrap();
            ecs::component_addr(&s.mem, &lay, &rec, t, 56).unwrap().unwrap()
        };
        let (sct, cct) = (ct(sv.w, sv.records[0].1), ct(c.w, c.records[0].1));
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mut profile = crate::live::profile::all().remove(0);
        profile.ecs.teleport = Some(tt);
        profile.ecs.fall_damage = Some(fdt);
        profile.features.push(crate::live::profile::Feature { id: "hold.teleport".into(), kind: "hold".into(), verified_in_game: false });
        profile.adapted = adapted;
        profile.ecs.exact_sizes = adapted;
        (World2 { mem: Rc::new(RefCell::new(s.mem)), client: c.w, worlds, profile, stamina_at: 0 }, tc, [fd, sct, cct])
    }

    /// Падение в игре: флаг (1 — в воздухе) и высота начала падения.
    fn set_fall(w: &World2, fd: u64, flag: u32, start: f32) {
        let mut b = flag.to_le_bytes().to_vec();
        b.extend(start.to_le_bytes());
        FakeWriter { mem: &w.mem, log: RefCell::default() }.write(fd, &b).unwrap();
    }
    fn fall_start(w: &World2, fd: u64) -> f32 {
        f32::from_le_bytes(w.mem.borrow().read_vec(fd + 4, 4).unwrap().try_into().unwrap())
    }

    #[test]
    fn teleport_repeats_when_game_keeps_old_height() {
        let (w, tc, [_, sct, cct]) = tp_world();
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.teleport = Some((3770.0, 1430.0, None));
        }
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        let count = || w.mem.borrow().read_vec(tc, 1).unwrap()[0];
        assert_eq!(count(), 1);
        // Игра оставила прежнюю высоту (на 500 м выше цели) при новых координатах; клиент — там же.
        let target = crate::trainer::teleport::target(3770.0, 1430.0).unwrap();
        let high = |dy: f64| {
            let mut b = w.mem.borrow().read_vec(sct, 24).unwrap();
            b[8..16].copy_from_slice(&crate::trainer::teleport::q32(target[1] + dy));
            let f = FakeWriter { mem: &w.mem, log: RefCell::default() };
            f.write_block(sct, &b).unwrap();
            f.write_block(cct, &b).unwrap();
        };
        high(500.0);
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!(count(), 2, "перенесли ещё раз");
        // Падает вниз от цели — это обычное падение, не повтор.
        high(-3.0);
        for _ in 0..TP_CHECK_TICKS + 5 {
            tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        }
        assert_eq!(count(), 2);
        // Повторов — не больше TP_RETRIES даже если игра упорно возвращает высоту.
        lock(&ctl).teleport = Some((3770.0, 1430.0, None));
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        for _ in 0..10 {
            high(500.0);
            tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        }
        assert_eq!(count(), 3 + TP_RETRIES);
    }

    /// Телепорт с карты без трейнера (решение 31.12.2026): переносит, а «держать» при этом не работают;
    /// чужие изменения игры без согласия снимают разрешение; без разрешения запрос — отказ, не «потом».
    #[test]
    fn teleport_works_without_trainer_but_nothing_else_does() {
        let (w, tc, [_, sct, cct]) = tp_world();
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        {
            let mut c = lock(&ctl);
            c.teleport_arm = true;
            c.backup = Some("b".into());
            c.holds.insert("stamina".into()); // осталось с прошлого включения — без трейнера не держим
            c.teleport = Some((3770.0, 1430.0, None));
        }
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        let count = || w.mem.borrow().read_vec(tc, 1).unwrap()[0];
        assert_eq!(count(), 1, "перенесли");
        assert!(s.tp_error.is_none() && s.tp_seq == 1);
        assert!(!s.armed && s.teleport_armed, "трейнер не включился");
        assert!(lock(&ctl).holds.is_empty());
        // Разовое, поставленное трейнером до выключения, при открытой ради телепорта записи не выполняется.
        lock(&ctl).once.push(("addXp".into(), 1000.0));
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert!(lock(&ctl).once.is_empty());
        let n = s.and_then(|s| s.notice); assert!(n.is_none(), "разовое не выполнялось: {n:?}");
        // Клиент догнал сервер (как в игре через миг после переноса).
        let pos = w.mem.borrow().read_vec(sct, 24).unwrap();
        FakeWriter { mem: &w.mem, log: RefCell::default() }.write_block(cct, &pos).unwrap();
        // Без копии сейвов — не пишем (то же правило, что у трейнера).
        lock(&ctl).backup = None;
        lock(&ctl).teleport = Some((3770.0, 1430.0, None));
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!(count(), 1, "без копии сейвов не переносим");
        lock(&ctl).backup = Some("b".into());
        // Чужие изменения игры без согласия — разрешение снято, запрос отклонён (окно видит отказ).
        lock(&ctl).teleport = Some((3770.0, 1430.0, None));
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(true), &writes, &mut opens).unwrap();
        assert_eq!(count(), 1);
        assert!(!s.teleport_armed && s.tp_error.as_deref() == Some(TP_UNAVAILABLE));
        assert!(lock(&ctl).teleport.is_none());
        // С согласием «на свой риск» — переносит и при чужих изменениях.
        {
            let mut c = lock(&ctl);
            c.teleport_arm = true;
            c.risk = true;
            c.teleport = Some((3770.0, 1430.0, None));
        }
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(true), &writes, &mut opens);
        assert_eq!(count(), 2, "{s:?}");
        // Игра закрылась — разрешение снято вместе с трейнером.
        disarm_for_exit(&ctl);
        assert!(!lock(&ctl).teleport_arm);
    }

    #[test]
    fn landing_guard_lasts_until_landed_and_survives_short_loss() {
        let (w, _, [fd, sct, cct]) = tp_world();
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.teleport = Some((3770.0, 1430.0, None));
        }
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        let own_y = crate::trainer::teleport::target(3770.0, 1430.0).unwrap()[1] as f32;
        // Сразу после переноса игрок на миг не опознаётся — страховка не снимается.
        for _ in 0..3 {
            tick(&mut r, &ctl, &w, OwnPlayer::Unknown, Some(false), &writes, &mut opens);
        }
        assert!(r.holding(), "страховка держится");
        // Клиент догнал сервер.
        let pos = w.mem.borrow().read_vec(sct, 24).unwrap();
        FakeWriter { mem: &w.mem, log: RefCell::default() }.write_block(cct, &pos).unwrap();
        // Земля прогрузилась не сразу: персонаж ещё долго висит на земле (флаг 0) — страховка ждёт.
        for _ in 0..100 {
            tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        }
        assert!(r.holding(), "дольше прежних 6 с");
        // Падает: высота начала падения опускается до текущей.
        set_fall(&w, fd, 1, own_y + 40.0);
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        let ground = crate::live::ground::ground_at(3770.0, 1430.0, 0).unwrap().surface;
        assert_eq!(fall_start(&w, fd), (ground - crate::trainer::fall::LANDING_BELOW_M) as f32, "начало падения — у земли под игроком");
        assert!(r.holding());
        // Приземлился — страховку сняли, дескриптор закрыт.
        set_fall(&w, fd, 0, own_y);
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert!(!r.holding() && r.writer.is_none());
        // Следующее падение уже не трогаем.
        set_fall(&w, fd, 1, own_y + 40.0);
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!(fall_start(&w, fd), own_y + 40.0);
    }

    #[test]
    fn health_holds_fall_guard_too() {
        // «Здоровье» = бессмертие (14.12): без своей кнопки «Без урона от падения» падение тоже гасится.
        let (w, _, [fd, _, _]) = tp_world();
        let ctl = armed();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        lock(&ctl).holds.insert(HEALTH.into());
        let own_y = 843.5_f32;
        set_fall(&w, fd, 1, own_y + 40.0);
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert_eq!(fall_start(&w, fd), own_y, "высота начала падения опущена до текущей");
        assert_eq!(s.holds, [HEALTH], "кнопки «Не получать урон» и «Без урона от падения» не включаются: {s:?}");
        assert!(r.holding());
        // Здоровье выключили — падение больше не трогаем.
        lock(&ctl).holds.clear();
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        set_fall(&w, fd, 1, own_y + 40.0);
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!(fall_start(&w, fd), own_y + 40.0);
        // Своя кнопка «Без урона от падения» работает и без здоровья.
        lock(&ctl).holds.insert(FALL.into());
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!(fall_start(&w, fd), own_y);
    }

    #[test]
    fn immortal_part_that_fails_is_not_retried_while_health_on() {
        let (mut holds, mut off) = (BTreeSet::from([HEALTH.to_string()]), BTreeSet::new());
        let mut eff = effective_holds(&holds, &off);
        assert_eq!(eff, BTreeSet::from([HEALTH.to_string(), "noDamage".to_string(), FALL.to_string()]));
        drop_hold(&mut holds, &mut off, &mut eff, "noDamage");
        assert!(holds.contains(HEALTH) && !eff.contains("noDamage"));
        assert!(!effective_holds(&holds, &off).contains("noDamage"), "не повторяем, пока здоровье включено");
        // Своя кнопка снята при отказе — и бессмертие её не возвращает.
        holds.insert(FALL.into());
        drop_hold(&mut holds, &mut off, &mut eff, FALL);
        assert_eq!(effective_holds(&holds, &off), BTreeSet::from([HEALTH.to_string()]));
    }

    #[test]
    fn teleport_once_then_landing_guard() {
        let (w, tc, _) = tp_world();
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        // Без включённой записи — запрос снимается, ничего не пишется.
        lock(&ctl).teleport = Some((3770.0, 1430.0, None));
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!((opens, *writes.borrow()), (0, 0));
        assert!(lock(&ctl).teleport.is_none());
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.teleport = Some((3770.0, 1430.0, None));
        }
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert!(s.writing && s.notice.is_none() && s.tp_error.is_none(), "{s:?}");
        assert_eq!(s.tp_seq, 2, "первый запрос без записи — отказ, окно его видит (31.12)");
        assert!(s.unverified.is_empty(), "пометки «не проверено» нет");
        assert_eq!(w.mem.borrow().read_vec(tc, 1).unwrap()[0], 1, "счётчик телепортов + 1");
        assert!(lock(&ctl).teleport.is_none(), "разово");
        // После переноса служба тикает чаще и держит запись открытой, пока гасит падение.
        assert!(r.holding());
        for _ in 0..LANDING_TICKS {
            tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        }
        assert!(!r.holding() && r.writer.is_none(), "потом дескриптор закрыт");
        assert_eq!(w.mem.borrow().read_vec(tc, 1).unwrap()[0], 1, "повторно не переносит");
        // Точка за краем карты — отказ простыми словами.
        lock(&ctl).teleport = Some((20.0, 20.0, None));
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert_eq!((s.tp_seq, s.tp_error.as_deref()), (3, Some("tp-off-map")));
        // Тот же отказ ещё раз — состояние всё равно новое (счётчик), окно его покажет.
        lock(&ctl).teleport = Some((20.0, 20.0, None));
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).expect("повторный отказ виден");
        assert_eq!(s.tp_seq, 4);
        // Игрок не опознан — запрос не копится.
        lock(&ctl).teleport = Some((3770.0, 1430.0, None));
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Unknown, Some(false), &writes, &mut opens).unwrap();
        assert_eq!((s.tp_seq, s.tp_error.as_deref()), (5, Some("tp-unavailable")));
        assert_eq!(w.mem.borrow().read_vec(tc, 1).unwrap()[0], 1);
    }

    /// Решение 15.12.2026: на подстроенном профиле доступны все функции из профиля, как на известной версии.
    #[test]
    fn adapted_profile_feature_matrix() {
        let mut p = crate::live::profile::all().into_iter().find(|p| p.feature("hold.teleport").is_some() && p.feature("hold.stacks").is_some() && p.feature("hold.timeOfDay").is_some() && p.feature("hold.instantProduction").is_some() && p.feature("hold.instantGrowth").is_some()).unwrap();
        assert!(ADAPTED_OFF.is_empty() && ADAPTED_SELF_CHECKED.is_empty());
        let base: Vec<(bool, bool)> = ALL_HOLDS.iter().map(|id| feature_ok(&p, id)).collect();
        assert!(base.iter().all(|b| b.0), "на известной версии доступно всё: {base:?}");
        p.adapted = true;
        for (id, b) in ALL_HOLDS.iter().zip(&base) {
            assert_eq!(feature_ok(&p, id), *b, "{id}");
        }
        // Пометка «проверена в игре» доступ не ограничивает.
        for f in &mut p.features {
            f.verified_in_game = false;
        }
        assert!(ALL_HOLDS.iter().all(|id| feature_ok(&p, id) == (true, true)));
        // Нет записи в профиле — нельзя никогда.
        assert_eq!(feature_ok(&p, "nonsense"), (false, false));
        assert!(ALL_HOLDS.iter().all(|id| !["walkSpeed", "swimSpeed", "staminaCost", "toolDamage", "healthRecharge", "staminaRecharge", "manaRecharge", "damageTaken"].contains(id)));
    }

    /// Раскладка не сошлась (проверки перед самой записью): телепорт и опыт на подстроенном профиле ничего не пишут.
    #[test]
    fn adapted_profile_requests_write_nothing() {
        let (w, tc, _) = tp_world_with(true, None); // LastTransform у нуля, игрок — у алтаря: не сходится
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.teleport = Some((3770.0, 1430.0, None));
            c.once.push((STACKS.into(), 0.0));
            c.once.push(("addXp".into(), 500.0));
            c.once.push(("xpMultiplier".into(), 2.0));
        }
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert_eq!(*writes.borrow(), 0, "ничего не записано");
        assert_eq!(w.mem.borrow().read_vec(tc, 1).unwrap()[0], 0);
        assert_eq!((s.tp_seq, s.tp_error.as_deref()), (1, Some("tp-retry")));
        assert!(s.unverified.is_empty());
        // Остальное — как на известной версии.
        assert!(!s.unavailable.iter().any(|u| ["health", "mana", "stamina", "fall", "critChance", "runSpeed", "glide"].contains(&u.as_str())), "{:?}", s.unavailable);
    }

    /// Подстроенный профиль, раскладка сошлась: телепорт работает сразу, без ожидания самопроверки.
    #[test]
    fn adapted_profile_teleport_works_at_once() {
        let (w, tc, _) = tp_world_with(true, Some([3737.7, 843.5, 1428.0]));
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.teleport = Some((3770.0, 1430.0, None));
            c.once.push((STACKS.into(), 0.0));
        }
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert_eq!(s.tp_error, None, "{s:?}");
        assert_eq!(w.mem.borrow().read_vec(tc, 1).unwrap()[0], 1);
        assert!(!s.unavailable.iter().any(|u| u == "teleport"), "{:?}", s.unavailable);
        assert!(s.unverified.is_empty());
        assert!(r.checked.is_empty(), "самопроверки не нужны для доступа");
    }

    /// Подстроенный профиль: включённая прочность не ждёт самопроверку — доступна сразу.
    #[test]
    fn adapted_hold_is_available_without_waiting() {
        let mut p = crate::live::profile::all().into_iter().find(|p| p.feature("hold.durability").is_some()).unwrap();
        p.adapted = true;
        let mut r = Run::default();
        for id in [DURABILITY, STACKS] {
            assert_eq!(hold_ok(&mut r.check_pending, &r.unavail, &r.checked, &p, id), Some((true, true)), "{id}");
        }
        assert!(r.check_pending.is_empty());
    }

    /// Точная высота (точка приземления) идёт через очередь трейнера как есть.
    #[test]
    fn teleport_with_exact_height_through_tick() {
        let (w, _, [_, sct, _]) = tp_world();
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        let g = crate::trainer::teleport::target(3770.0, 1430.0).unwrap()[1] - crate::trainer::teleport::LIFT_M;
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.teleport = Some((3770.0, 1430.0, Some(g + 20.0)));
        }
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert_eq!(s.tp_error, None, "{s:?}");
        let b = w.mem.borrow().read_vec(sct, 24).unwrap();
        assert_eq!(&b[8..16], &crate::trainer::teleport::q32(g + 20.0));
        // Слишком высоко над землёй — отказ «сюда нельзя», ничего не пишется.
        let n = *writes.borrow();
        lock(&ctl).teleport = Some((3770.0, 1430.0, Some(g + 500.0)));
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert_eq!(s.tp_error.as_deref(), Some("tp-off-map"));
        assert_eq!(*writes.borrow(), n);
    }

    /// Подстроенный профиль: тип компонента не найден в игре — функция «недоступна», а не молча «включена».
    #[test]
    fn adapted_profile_missing_type_shows_unavailable() {
        for adapted in [false, true] {
            let mut w = world(50);
            w.profile.adapted = adapted;
            let ctl = SharedCtl::default();
            let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
            {
                let mut c = lock(&ctl);
                c.arm = true;
                c.backup = Some("b".into());
                c.holds.insert("mana".into()); // типа Mana в этом мире нет
                c.holds.insert("stamina".into());
            }
            let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
            assert_eq!(cur(&w), 220, "выносливость держится");
            if adapted {
                assert_eq!(s.holds, ["stamina"], "{s:?}");
                assert!(s.unavailable.iter().any(|u| u == "mana"));
                assert!(s.notice.as_deref().is_some_and(|n| n.starts_with("mana:") && n.contains(UNAVAILABLE_TEXT)), "{:?}", s.notice);
            } else {
                assert_eq!(s.holds, ["mana", "stamina"], "на известной версии — как раньше");
                assert!(s.unavailable.is_empty() && s.notice.is_none());
            }
        }
    }

    /// Файл поддержки выключил функцию — на известной версии она недоступна и не держится (без обхода).
    #[test]
    fn support_off_disables_hold_on_known_profile() {
        let mut w = world(50);
        w.profile.off.insert("stamina".into());
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("stamina".into());
        }
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert!(s.holds.is_empty(), "{s:?}");
        assert_eq!(s.unavailable, ["stamina"]);
        assert!(s.notice.as_deref().is_some_and(|n| n.starts_with("stamina:") && n.contains(UNAVAILABLE_TEXT)), "{:?}", s.notice);
        assert_ne!(cur(&w), 220, "выносливость не держится");
    }

    fn tick(r: &mut Run, ctl: &SharedCtl, w: &World2, own: OwnPlayer, foreign: Option<bool>, writes: &Rc<RefCell<u32>>, opens: &mut u32) -> Option<TrainerState> {
        let snap = w.mem.borrow().clone();
        let (m, wr) = (w.mem.clone(), writes.clone());
        let mut open = |_risk: bool| -> Result<Box<dyn MemWrite>, String> {
            *opens += 1;
            Ok(Box::new(RcWriter(m.clone(), wr.clone())))
        };
        r.tick(ctl, &snap, &w.profile, w.client, &w.worlds, own, foreign, &mut open)
    }

    // --- Время суток и скорость времени (05.12) ---

    const MIN: i64 = 60_000_000_000;

    /// Байты синглтона «время суток»: 09:31, день 06–22 за 30 мин, ночь за 12 мин, скорость 1, версия 4.
    fn daytime_bytes(l: &crate::live::profile::DaytimeLayout, clock: i64) -> Vec<u8> {
        let mut b = vec![0u8; l.span() as usize];
        let mut put = |o: u64, v: &[u8]| b[o as usize..o as usize + v.len()].copy_from_slice(v);
        put(l.sync, &11_030_000_000i64.to_le_bytes());
        put(l.sync + 8, &881_272_000_000i64.to_le_bytes());
        put(l.sync + 16, &1.0f32.to_le_bytes());
        put(l.sync + 20, &4u32.to_le_bytes());
        put(l.day_start, &(6 * daytime::HOUR).to_le_bytes());
        put(l.day_end, &(22 * daytime::HOUR).to_le_bytes());
        put(l.day_length, &(30 * MIN).to_le_bytes());
        put(l.night_length, &(12 * MIN).to_le_bytes());
        put(l.clock, &clock.to_le_bytes());
        b
    }

    /// Мир с синглтонами времени суток и настроек в обоих мирах; профиль — последний (с `daytime`).
    /// `night` — длина ночи в настройках мира (для самопроверки: 12 мин — сходится).
    fn day_world(adapted: bool, night: i64) -> (World2, [u64; 2]) {
        let profile = crate::live::profile::all().into_iter().find(|p| p.ecs.daytime.is_some()).unwrap();
        let l = profile.ecs.daytime.clone().unwrap();
        let gs = l.settings.clone().unwrap();
        let mut s = Synth::new(layout());
        let mut settings = vec![0u8; 0x90];
        settings[gs.day_length as usize..][..8].copy_from_slice(&(30 * MIN).to_le_bytes());
        settings[gs.night_length as usize..][..8].copy_from_slice(&night.to_le_bytes());
        s.singletons = vec![(l.name.clone(), daytime_bytes(&l, 34_280_002_929_687)), (gs.name.clone(), settings)];
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
        let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: None });
        let lay = s.lay.clone();
        let ps = [sv.w, c.w].map(|wb| ecs::find_singleton(&s.mem, &lay, wb, &l.name).unwrap());
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let mut profile = profile;
        profile.ecs = crate::live::profile::EcsLayout { daytime: Some(l), ..lay };
        profile.adapted = adapted;
        (World2 { mem: Rc::new(RefCell::new(s.mem)), client: c.w, worlds, profile, stamina_at: 0 }, ps)
    }

    fn day_read(w: &World2, p: u64) -> daytime::Daytime {
        let l = w.profile.ecs.daytime.as_ref().unwrap();
        daytime::parse(&w.mem.borrow().read_vec(p, l.span() as usize).unwrap(), l).unwrap()
    }

    /// «Игра» пересчитала часы в мире по своей базе (как каждый кадр): clock = часы для времени мира W.
    fn day_set_clock(w: &World2, p: u64, clock: i64) {
        let l = w.profile.ecs.daytime.as_ref().unwrap();
        FakeWriter { mem: &w.mem, log: RefCell::default() }.write(p + l.clock, &clock.to_le_bytes()).unwrap();
    }

    /// «Прошло 1,5 с реального времени»: первый замер — 1,5 с назад, а игра пересчитала часы в обоих
    /// мирах на 1,5 с × scale хода мира вперёд. На следующем тике ход часов сверен — запись разрешена.
    fn day_ready(r: &mut Run, w: &World2, ps: [u64; 2]) {
        let d = day_read(w, ps[0]);
        let clock = d.tod_after(d.clock, (1.5e9 * d.scale as f64) as i64); // мир идёт × scale
        r.day_sample = Some((std::time::Instant::now() - std::time::Duration::from_millis(1500), d));
        for p in ps {
            day_set_clock(w, p, clock);
        }
    }

    fn armed() -> SharedCtl {
        let ctl = SharedCtl::default();
        let mut c = lock(&ctl);
        c.arm = true;
        c.backup = Some("b".into());
        drop(c);
        ctl
    }

    #[test]
    fn time_of_day_moves_base_forward_once() {
        let (w, [sp, cp]) = day_world(false, 12 * MIN);
        let ctl = armed();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        lock(&ctl).once.push((TIME_OF_DAY.into(), 12.0));
        lock(&ctl).once.push((TIME_OF_DAY.into(), 12.0)); // двойной щелчок — один перевод
        // Ход часов ещё не сверен — не пишем, выбор ждёт.
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!(*writes.borrow(), 0);
        assert_eq!(lock(&ctl).once.len(), 1);
        day_ready(&mut r, &w, [sp, cp]);
        let before = day_read(&w, sp);
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert!(!r.last.as_ref().unwrap().unverified.contains(&TIME_OF_DAY.to_string()), "проверено в игре — без пометки");
        let after = day_read(&w, sp);
        assert_eq!(*writes.borrow(), 1, "одна запись блока");
        assert_eq!((after.ecs_time, after.scale, after.version), (before.ecs_time, before.scale, before.version + 1));
        let dw = after.game_time - before.game_time;
        assert!(dw > 4 * MIN && dw < 5 * MIN, "09:31 → 12:00 ≈ 4,7 мин дня: {dw}");
        assert_eq!(day_read(&w, cp).version, before.version, "клиентскую копию не трогаем — её обновляет игра");
        // Игра приняла: оба мира показывают 12:00 — проверка снимается без сообщения.
        for p in [sp, cp] {
            day_set_clock(&w, p, 12 * daytime::HOUR);
        }
        let st = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert!(st.map_or(true, |s| s.notice.is_none()));
        assert!(r.tod_check.is_none());
        assert!(lock(&ctl).once.is_empty(), "разовое не повторяется");
        assert_eq!(*writes.borrow(), 1);
    }

    #[test]
    fn time_of_day_not_taken_is_reported() {
        let (w, ps) = day_world(false, 12 * MIN);
        let ctl = armed();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        lock(&ctl).once.push((TIME_OF_DAY.into(), 20.0));
        day_ready(&mut r, &w, ps);
        let mut last = None;
        for _ in 0..TOD_CHECK_TICKS + 2 {
            if let Some(s) = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens) {
                last = s.notice;
            }
        }
        assert!(last.is_some_and(|n| n.starts_with("timeOfDay: не применено")));
        assert_eq!(*writes.borrow(), 1, "повторно не пишем");
    }

    #[test]
    fn time_input_limits() {
        let (w, _) = day_world(false, 12 * MIN);
        assert_eq!(input_value(&w.profile, TIME_OF_DAY, 24.0), Ok(0.0));
        assert_eq!(input_value(&w.profile, TIME_OF_DAY, -3.0), Ok(0.0));
        assert!(input_value(&w.profile, TIME_OF_DAY, f64::NAN).is_err());
        assert!(is_once(&w.profile, TIME_OF_DAY));
        assert!(input_value(&w.profile, "timeSpeed", 2.0).is_err(), "скорости времени нет");
        let old = crate::live::profile::all().into_iter().find(|p| p.ecs.daytime.is_none()).unwrap();
        assert!(input_value(&old, TIME_OF_DAY, 12.0).is_err() && !is_once(&old, TIME_OF_DAY));
    }

    #[test]
    fn time_on_new_game_version_checks_layout_without_selfcheck_gate() {
        // Длины дня/ночи не сходятся с настройками мира — раскладка под сомнением: ничего не пишем.
        let (w, [sp, _]) = day_world(true, 20 * MIN);
        let ctl = armed();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        lock(&ctl).once.push((TIME_OF_DAY.into(), 12.0));
        
        let st = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert_eq!(*writes.borrow(), 0);
        drop(st);
        assert_eq!(day_read(&w, sp).version, 4);
        // Сходится — функция работает.
        let (w, [sp, cp]) = day_world(true, 12 * MIN);
        let mut r = Run::default();
        lock(&ctl).once.push((TIME_OF_DAY.into(), 12.0));
        day_ready(&mut r, &w, [sp, cp]);
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!(day_read(&w, sp).version, 5);
    }

    /// Через полночь часы снова с нуля (счёта суток в них нет) — сверка хода всё равно сходится,
    /// и вечер → утро переводится вперёд через ночь.
    #[test]
    fn time_of_day_across_midnight() {
        let (w, [sp, cp]) = day_world(false, 12 * MIN);
        for p in [sp, cp] {
            day_set_clock(&w, p, daytime::DAY - 10_000_000_000); // 23:59:50
        }
        let ctl = armed();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        lock(&ctl).once.push((TIME_OF_DAY.into(), 9.0));
        day_ready(&mut r, &w, [sp, cp]);
        assert!(day_read(&w, sp).clock < daytime::HOUR, "часы перешли через полночь");
        let before = day_read(&w, sp);
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!(*writes.borrow(), 1);
        let dw = day_read(&w, sp).game_time - before.game_time;
        assert!(dw > 14 * MIN && dw < 15 * MIN, "00:00 → 09:00: 6 ч ночи (9 мин) + 3 ч дня (5,6 мин): {dw}");
    }

    #[test]
    fn nothing_without_arm_and_backup() {
        let w = world(50);
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        lock(&ctl).holds.insert("stamina".into());
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert!(!s.armed && !s.writing && s.holds.is_empty(), "без включения записи функции снимаются");
        lock(&ctl).arm = true;
        lock(&ctl).holds.insert("stamina".into());
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert!(s.armed && !s.writing);
        assert_eq!(s.reasons, ["нет резервной копии сейвов"]);
        assert_eq!((opens, *writes.borrow(), cur(&w)), (0, 0, 50), "дескриптор записи не открыт, ничего не записано");
    }

    /// Быстрое перемещение игры (шпиль → шпиль, 03.12): на миг клиент и сервер расходятся (Mismatch).
    /// Это не повод выключать «держать»: тик пропускается, функция остаётся включённой.
    #[test]
    fn hold_survives_client_server_mismatch_during_fast_travel() {
        let w = world_at(50, [3500.0, 50.0, 1500.0]);
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("stamina".into());
        }
        for _ in 0..3 {
            if let Some(s) = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens) {
                assert_eq!(s.holds, ["stamina"], "{s:?}");
                assert_eq!(s.notice, None, "{s:?}");
            }
        }
        assert!(lock(&ctl).holds.contains("stamina"));
        assert_eq!(cur(&w), 50, "пока миры не сходятся — не пишем");
        assert_eq!(*writes.borrow(), 0);
    }

    #[test]
    fn holds_stamina_and_disarms_cleanly() {
        let w = world(50);
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("stamina".into());
        }
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert!(s.writing && s.reasons.is_empty());
        assert_eq!(s.holds, ["stamina"]);
        assert_eq!(cur(&w), 220);
        assert!(s.unverified.is_empty(), "выносливость проверена в игре (Э5)");
        assert!(r.holding());
        // Полная — не пишем; состояние не изменилось — события нет.
        assert!(tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).is_none());
        assert_eq!(*writes.borrow(), 1);
        // Игрок не найден (меню) — приостановка с причиной, дескриптор закрыт.
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Unknown, Some(false), &writes, &mut opens).unwrap();
        assert!(s.armed && !s.writing && !s.reasons.is_empty());
        // Снова в мире — дескриптор открывается заново.
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!(opens, 2);
        // Пауза сервиса (окну показали чужое состояние) — следующий тик присылает своё, даже без изменений.
        assert!(tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).is_none());
        r.republish();
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).expect("состояние после паузы");
        assert!(s.writing && s.reasons.is_empty());
        // Выключили — всё снято.
        lock(&ctl).arm = false;
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert!(!s.armed && !s.writing && s.holds.is_empty());
        assert!(!r.holding());
    }

    #[test]
    fn root_stays_pinned_between_ticks_and_resets_after_pause() {
        let w = world(50);
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("stamina".into());
        }
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!(r.roots.get("stamina"), Some(&7));
        // Пустые тики (всё полно, состояние то же) rootId не сбрасывают.
        for _ in 0..3 {
            tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
            assert_eq!(r.roots.get("stamina"), Some(&7));
        }
        // Пауза (игрок не найден) — закрепление снято; после неё другой rootId не считается подменой.
        tick(&mut r, &ctl, &w, OwnPlayer::Unknown, Some(false), &writes, &mut opens);
        assert!(r.roots.is_empty());
        w.mem.borrow_mut().put_u32(w.stamina_at, 999);
        w.mem.borrow_mut().put(w.stamina_at + 8, &10i32.to_le_bytes());
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!(r.roots.get("stamina"), Some(&999));
        assert!(lock(&ctl).holds.contains("stamina"));
        // Выключение — всё сброшено.
        lock(&ctl).arm = false;
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert!(r.roots.is_empty());
    }

    #[test]
    fn doubt_waits_before_switching_off() {
        let (mut st, mut roots, mut slots) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
        roots.insert("fall".to_string(), 7);
        // Ошибка записи в память — выключать сразу.
        assert!(!grace(&mut st, &mut roots, &mut slots, "fall", &Refuse::Write(crate::live::mem::MemError::Unmapped(0))));
        // Отказ проверки (компонента нет на миг) — держим до HOLD_GRACE_TICKS подряд, игрок закрепляется заново.
        for _ in 1..HOLD_GRACE_TICKS {
            assert!(grace(&mut st, &mut roots, &mut slots, "fall", &Refuse::NoComponent));
        }
        assert!(roots.is_empty());
        assert!(!grace(&mut st, &mut roots, &mut slots, "fall", &Refuse::NoComponent));
        // Удачная запись сбрасывает счёт.
        for _ in 0..5 {
            assert!(grace(&mut st, &mut roots, &mut slots, "fall", &Refuse::BadHeader));
        }
        grace_ok(&mut st, "fall");
        assert!(st.is_empty());
        // Переезд сразу после записи — не больше MOVED_LIMIT раз подряд.
        for _ in 1..MOVED_LIMIT {
            assert!(grace(&mut st, &mut roots, &mut slots, "health", &Refuse::MovedDuringWrite));
        }
        assert!(!grace(&mut st, &mut roots, &mut slots, "health", &Refuse::MovedDuringWrite));
        // Самопроверка новой версии — не здесь: у неё свой счётчик.
        assert!(!grace(&mut st, &mut roots, &mut slots, "health", &Refuse::SelfCheck));
        for _ in 1..MOVED_LIMIT {
            assert!(grace(&mut st, &mut roots, &mut slots, "mana", &Refuse::Ecs(EcsError::Overflow)));
        }
        assert!(!grace(&mut st, &mut roots, &mut slots, "mana", &Refuse::Ecs(EcsError::Overflow)));
    }

    #[test]
    fn foreign_patches_and_doubt_switch_off() {
        let w = world(50);
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("stamina".into());
        }
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(true), &writes, &mut opens).unwrap();
        assert!(!s.armed && !s.writing && s.notice.unwrap().contains("чужие"));
        assert_eq!((opens, cur(&w)), (0, 50));
        // rootId сменился после включения (смерть, загрузка): на этом тике не пишем и не выключаем,
        // на следующем игрок закреплён заново и значение держится.
        let w = world(50);
        let ctl = SharedCtl::default();
        let mut r = Run::default();
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("stamina".into());
        }
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        w.mem.borrow_mut().put_u32(w.stamina_at, 999); // другой rootId
        w.mem.borrow_mut().put(w.stamina_at + 8, &10i32.to_le_bytes());
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert!(s.is_none_or(|s| s.holds == ["stamina"] && s.notice.is_none()));
        assert_eq!(cur(&w), 10, "в миг смены rootId не пишем");
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert!(lock(&ctl).holds.contains("stamina"));
        assert!(cur(&w) > 10, "закреплён заново — держит");
        assert_eq!(r.roots.get("stamina"), Some(&999));
        // Неизвестная функция в списке — просто убирается.
        lock(&ctl).holds.insert("nonsense".into());
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!(lock(&ctl).holds.iter().collect::<Vec<_>>(), ["stamina"]);
    }

    /// Согласие «на свой риск»: при чужих изменениях игры запись идёт, свежая сверка перед
    /// открытием получает согласие; без согласия — как раньше.
    #[test]
    fn foreign_patches_with_consent_keep_writing() {
        let w = world(50);
        let ctl = SharedCtl::default();
        let (mut r, writes) = (Run::default(), Rc::new(RefCell::new(0)));
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.risk = true;
            c.backup = Some("b".into());
            c.holds.insert("stamina".into());
        }
        let mut seen = Vec::new();
        let snap = w.mem.borrow().clone();
        let (m, wr) = (w.mem.clone(), writes.clone());
        let mut open = |risk: bool| -> Result<Box<dyn MemWrite>, String> {
            seen.push(risk);
            Ok(Box::new(RcWriter(m.clone(), wr.clone())))
        };
        let s = r.tick(&ctl, &snap, &w.profile, w.client, &w.worlds, OwnPlayer::Found, Some(true), &mut open).unwrap();
        assert!(s.armed && s.writing && s.risk && s.notice.is_none(), "{s:?}");
        assert!(s.reasons.is_empty(), "{:?}", s.reasons);
        assert_eq!(seen, [true], "открытие знает о согласии");
        assert_eq!(cur(&w), 220, "выносливость держится");
        // «Не удалось сверить» согласием не снимается.
        assert_eq!(accept_foreign(true, None), None);
        assert_eq!(accept_foreign(true, Some(true)), Some(false));
        assert_eq!(accept_foreign(false, Some(true)), Some(true));
        // Без согласия — как раньше: выключено, в игру не пишем.
        let w = world(50);
        let ctl = SharedCtl::default();
        let (mut r, mut opens) = (Run::default(), 0);
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("stamina".into());
        }
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(true), &writes, &mut opens).unwrap();
        assert!(!s.armed && !s.writing && !s.risk && s.notice.unwrap().contains("чужие"));
        assert_eq!((opens, cur(&w)), (0, 50));
    }

    /// Согласие действует только для своего процесса игры: новый процесс, неизвестный процесс
    /// и закрытие игры его снимают; переподключение к тому же процессу — нет.
    #[test]
    fn consent_lives_until_game_restart() {
        let ctl = SharedCtl::default();
        game_process(&ctl, Some((10, 111)));
        lock(&ctl).risk = true;
        game_process(&ctl, Some((10, 111)));
        assert!(lock(&ctl).risk, "тот же процесс — согласие остаётся");
        game_process(&ctl, Some((10, 222)));
        assert!(!lock(&ctl).risk, "новый запуск игры — спросить снова");
        lock(&ctl).risk = true;
        game_process(&ctl, None);
        assert!(!lock(&ctl).risk, "процесс неизвестен — согласия нет");
        game_process(&ctl, Some((11, 1)));
        lock(&ctl).risk = true;
        lock(&ctl).arm = true;
        assert!(disarm_for_exit(&ctl));
        assert!(!lock(&ctl).risk, "игра закрыта — согласие снято");
        // Согласие ставится только для процесса, что был при нажатии кнопки.
        let mut c = Ctl { process: Some((5, 1)), ..Ctl::default() };
        grant_risk(&mut c, Some((4, 1)));
        assert!(!c.risk, "игра перезапустилась, пока шла копия сейвов");
        grant_risk(&mut c, None);
        assert!(!c.risk, "процесс неизвестен");
        grant_risk(&mut c, Some((5, 1)));
        assert!(c.risk);
    }

    /// Функции «держать слот» через тик: планер (возврат при выключении), крит с вводом, разовый опыт.
    #[test]
    fn slot_holds_through_tick() {
        use crate::trainer::slot::tests::attr;
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
        let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: None });
        let lay = s.lay.clone();
        let h = |id: &str| lay.slot_holds.iter().find(|h| h.id == id).unwrap().clone();
        s.attach(sv.w, &sv.records[0], "glide", &attr(&h("glide"), 3, &[1.0, 1.0, 0.64, 1.0, 1.0]));
        s.attach(sv.w, &sv.records[0], "critChance", &attr(&h("critChance"), 4, &[0.12, 0.05, 1.0, 0.07, 0.75, 0.0, 0.0, 0.0, 0.0]));
        s.attach(sv.w, &sv.records[0], "addXp", &attr(&h("addXp"), 5, &[6283.0, 0.0, 7325.0]));
        let at = |id: &str| {
            let t = ecs::type_index(&s.mem, &lay, sv.w, h(id).ty.hash).unwrap();
            let rec = ecs::read_record(&s.mem, &lay, sv.records[0].1).unwrap();
            ecs::component_addr(&s.mem, &lay, &rec, t, h(id).ty.size).unwrap().unwrap() + 8
        };
        let (glide, crit, xp) = (at("glide") + 8, at("critChance"), at("addXp"));
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let profile = crate::live::profile::all().remove(0);
        let w = World2 { mem: Rc::new(RefCell::new(s.mem)), client: c.w, worlds, profile, stamina_at: 0 };
        let f32_at = |a: u64| f32::from_bits(w.mem.borrow().read_u32(a).unwrap());
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("glide".into());
            c.holds.insert("critChance".into());
            c.values.insert("critChance".into(), 0.5);
            c.once.push(("addXp".into(), 500.0));
        }
        let st = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert!(st.writing && st.notice.is_none(), "{st:?}");
        assert_eq!((f32_at(glide), f32_at(crit)), (0.0, 0.5));
        assert_eq!(w.mem.borrow().read_u32(xp).unwrap(), 6783, "опыт добавлен один раз");
        assert!(st.unverified.is_empty(), "планер и крит проверены в игре 29.11.2026");
        // Второй тик: всё на месте, разовое не повторяется.
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!(w.mem.borrow().read_u32(xp).unwrap(), 6783);
        // Сняли планер — вернули 0.64; крит держится.
        lock(&ctl).holds.remove("glide");
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!((f32_at(glide), f32_at(crit)), (0.64, 0.5));
        // Выключили запись — крит вернулся к 0.12.
        lock(&ctl).arm = false;
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!(f32_at(crit), 0.12);
        assert!(r.slots.is_empty());
        // Без записи разовое не принимается и не копится.
        lock(&ctl).once.push(("addXp".into(), 1.0));
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert!(lock(&ctl).once.is_empty());
        assert_eq!(w.mem.borrow().read_u32(xp).unwrap(), 6783);
    }

    /// Мир с планером (`glide`, «держать значение 0»): слот 2 = 0.64; адрес слота.
    fn glide_world() -> (World2, u64) {
        use crate::trainer::slot::tests::attr;
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let c = s.world(0x10_0000_0000, ws, 0, &WorldSpec { kind: KIND_CLIENT, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: Some(2) });
        let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, entities: vec![(2, [500.0, 50.0, 500.0], true)], local_player: None });
        let lay = s.lay.clone();
        let h = lay.slot_holds.iter().find(|h| h.id == "glide").unwrap().clone();
        s.attach(sv.w, &sv.records[0], "glide", &attr(&h, 3, &[1.0, 1.0, 0.64, 1.0, 1.0]));
        let t = ecs::type_index(&s.mem, &lay, sv.w, h.ty.hash).unwrap();
        let rec = ecs::read_record(&s.mem, &lay, sv.records[0].1).unwrap();
        let at = ecs::component_addr(&s.mem, &lay, &rec, t, h.ty.size).unwrap().unwrap() + 8 + 8;
        let worlds = scan_worlds(&s.mem, &lay, 1 << 20).unwrap();
        let profile = crate::live::profile::all().remove(0);
        (World2 { mem: Rc::new(RefCell::new(s.mem)), client: c.w, worlds, profile, stamina_at: 0 }, at)
    }

    /// Функцию выключили (или запись целиком), пока запись на паузе, — «как было» возвращается на
    /// первом же тике с дескриптором; без возвращаемого дескриптор не открывается.
    #[test]
    fn restore_survives_pause_when_feature_switched_off() {
        for full_disarm in [false, true] {
            let (w, glide) = glide_world();
            let f32_at = |a: u64| f32::from_bits(w.mem.borrow().read_u32(a).unwrap());
            let ctl = SharedCtl::default();
            let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
            {
                let mut c = lock(&ctl);
                c.arm = true;
                c.backup = Some("b".into());
                c.holds.insert("glide".into());
            }
            tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
            assert_eq!((f32_at(glide), opens), (0.0, 1));
            // Пауза: игрок не опознан, дескриптор закрыт; в паузе функцию (или запись) выключили.
            tick(&mut r, &ctl, &w, OwnPlayer::Unknown, Some(false), &writes, &mut opens);
            assert!(r.writer.is_none() && r.slots.get("glide").is_some_and(|s| s.root.is_none()));
            if full_disarm {
                lock(&ctl).arm = false;
            } else {
                lock(&ctl).holds.clear();
            }
            tick(&mut r, &ctl, &w, OwnPlayer::Unknown, Some(false), &writes, &mut opens);
            assert!(r.has_pending(), "состояние не выброшено, пока возврата не было");
            assert_eq!((f32_at(glide), opens), (0.0, 1), "на паузе в игру не пишем");
            // Игрок снова найден — открыли ради возврата и вернули 0.64.
            tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
            assert_eq!((f32_at(glide), opens), (0.64, 2), "full_disarm={full_disarm}");
            assert!(r.slots.is_empty() && r.writer.is_none());
            // Больше нечего возвращать — дескриптор не открывается.
            tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
            assert_eq!(opens, 2);
        }
    }

    /// Если в слоте уже не наше значение (игра сама поменяла), возврат ничего не пишет и состояние забывается.
    #[test]
    fn pending_restore_dropped_when_slot_is_not_ours() {
        let (w, glide) = glide_world();
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("glide".into());
        }
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        tick(&mut r, &ctl, &w, OwnPlayer::Unknown, Some(false), &writes, &mut opens);
        lock(&ctl).arm = false;
        w.mem.borrow_mut().put(glide, &0.9f32.to_bits().to_le_bytes());
        tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens);
        assert_eq!(f32::from_bits(w.mem.borrow().read_u32(glide).unwrap()), 0.9);
        assert!(r.slots.is_empty());
    }

    #[test]
    fn disarm_for_exit_clears_everything() {
        let ctl = SharedCtl::default();
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("stamina".into());
            c.values.insert("critChance".into(), 0.5);
            c.once.push(("addXp".into(), 1.0));
            c.teleport = Some((1.0, 2.0, None));
        }
        assert!(disarm_for_exit(&ctl));
        let c = lock(&ctl);
        assert!(!c.arm && c.holds.is_empty() && c.once.is_empty() && c.teleport.is_none());
        assert_eq!(c.backup.as_deref(), Some("b"), "бэкап сеанса остаётся");
        drop(c);
        assert!(!disarm_for_exit(&ctl), "уже выключено");
    }

    /// Игры нет: служба сообщает окну, что запись выключена; потом включить снова можно вручную.
    #[test]
    fn disarmed_state_reaches_window_when_game_is_gone() {
        let w = world(50);
        let ctl = SharedCtl::default();
        let (mut r, writes, mut opens) = (Run::default(), Rc::new(RefCell::new(0)), 0);
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("stamina".into());
        }
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert!(s.armed && s.writing && s.holds == ["stamina"]);
        assert!(disarm_for_exit(&ctl));
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert!(!s.armed && !s.writing && s.holds.is_empty() && s.reasons.is_empty(), "{s:?}");
        assert!(r.writer.is_none() && !r.holding());
        // Вручную снова.
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.holds.insert("stamina".into());
        }
        let s = tick(&mut r, &ctl, &w, OwnPlayer::Found, Some(false), &writes, &mut opens).unwrap();
        assert!(s.armed && s.writing);
    }

    #[test]
    fn input_values_are_clamped_to_profile_limits() {
        let p = crate::live::profile::all().remove(0);
        assert_eq!(input_value(&p, "runSpeed", 9.0), Ok(3.0));
        assert_eq!(input_value(&p, "addXp", 12.6), Ok(13.0));
        assert_eq!(input_value(&p, "critChance", -1.0), Ok(0.0));
        assert!(input_value(&p, "glide", 1.0).is_err(), "у планера нет числа");
        assert!(input_value(&p, "stamina", 1.0).is_err());
        assert!(input_value(&p, "runSpeed", f64::NAN).is_err());
    }
}
