// Этап 2, «Онлайн» на карте: автомат состояний и фоновый поток чтения позиции. ТОЛЬКО ЧТЕНИЕ.
// Windows и Tauri здесь не видны: процесс игры — за трейтом `Source` (настоящий — в `game_link.rs`,
// в тестах — синтетика), наружу — события `LiveEvent`. Строк из памяти и из лога здесь нет:
// от лога берётся только число переходов сессии.
//
// Правила (по живым опытам этапа 1):
// - скан миров — после подключения и после потери мира; без результата — всё реже (`rescan_pause`),
//   объём ограничен (`check_scan_volume`); новый переход сессии в логе — повод поискать раньше;
// - в меню миры не исчезают: «не в мире» приходит как `Ecs(NotFound)` / `BadPointer`;
// - если после перехода сессии позиции долго нет, старый мир мог стать «призраком» (игра сделала
//   новый) — один проверочный скан на переход; из нескольких миров берём тот, где игрок читается;
// - «выключить» обрывает чтение и посреди скана;
// - всё сомнительное — отказ: позиция отдаётся только из принятых кадров.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Serialize;

use super::attrs::{self, AttrRead};
use super::ecs::{self, EcsError, World, KIND_CLIENT};
use super::mem::{MemError, MemRead, Region};
use super::player::{Frame, PositionReader, Reject};
use super::probe;
use super::profile::Profile;

/// Частота чтения — 4 раза в секунду.
pub const TICK: Duration = Duration::from_millis(250);
/// Пока трейнер что-то удерживает — 10 раз в секунду.
pub const HOLD_TICK: Duration = Duration::from_millis(100);
/// События позиции и показателей — не чаще, чем при обычном чтении.
const EMIT_EVERY: Duration = Duration::from_millis(240);
/// Как часто искать процесс игры, пока он не найден.
const FIND_RETRY: Duration = Duration::from_secs(3);
/// Повтор после отказа, который сам быстро не пройдёт (чужая сборка, нет доступа).
const REFUSED_RETRY: Duration = Duration::from_secs(15);
/// Как часто смотреть, не появились ли новые переходы сессии.
const SESSION_CHECK: Duration = Duration::from_secs(1);
/// Через сколько после перехода сессии искать мир.
const SESSION_SCAN_DELAY: Duration = Duration::from_secs(3);
/// Сколько после перехода сессии искать мир часто: загрузка мира бывает долгой,
/// и обычные паузы (5, 15, 60 с) дали бы ждать «Активировать» до минуты.
const SESSION_BURST: Duration = Duration::from_secs(90);
/// Пауза между поисками в это время.
const BURST_PAUSE: Duration = Duration::from_secs(2);
/// Сколько после перехода сессии ждать позицию в найденном мире, прежде чем искать мир заново
/// (запас на обычную загрузку).
const SESSION_VERIFY: Duration = Duration::from_secs(30);
/// Пауза после нескольких поисков без результата, если о входе в мир подскажет лог.
const LONG_PAUSE: Duration = Duration::from_secs(300);
/// После стольких поисков без результата — `LONG_PAUSE`.
const LONG_AFTER: u32 = 3;
/// Столько непринятых кадров подряд (≈2 с) — уже не случайность: «позиция не читается».
const BAD_FRAMES: u32 = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LiveGame {
    #[default]
    Off,
    Connecting,
    Absent,
    UnknownBuild,
    NoAccess,
    Searching,
    /// Игрок не в мире: меню или загрузка.
    InMenu,
    Ready,
    /// Мир найден, но кадры раз за разом отклоняются.
    NoPosition,
    /// Отказ; причина — в `problem`.
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Problem {
    SeveralProcesses,
    /// Не прошла проверка подключения (файл exe, список модулей, заголовок, сверка кода).
    CheckFailed,
    /// Чтение позиции для этой сборки не проверено в игре.
    NotVerified,
    ScanTooLarge,
    ScanFailed,
    SeveralWorlds,
    /// Поток чтения упал.
    Internal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveStatus {
    pub game: LiveGame,
    /// Сборка Steam из профиля, когда игра опознана.
    pub build: Option<u64>,
    /// Код игры в памяти отличается от файла (для чтения — только предупреждение). None — не знаем.
    pub foreign_patches: Option<bool>,
    pub problem: Option<Problem>,
    /// Новая версия игры: программа подстроилась сама (профиль выведен из кода exe).
    pub adapted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct LivePlayer {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Радианы: 0 — север (+Z), по часовой стрелке, +X — восток.
    pub yaw: f64,
    /// Миллисекунды от включения «Онлайн».
    pub t: u64,
}

/// Один показатель игрока для страницы «Трейнер» (этап 3, только чтение). Слоты — сырыми;
/// подписи и номера `current`/`max` — из профиля (сверены с игрой 29.11.2026, опыт Э4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LiveAttr {
    pub id: String,
    pub slots: Vec<String>,
    pub current: usize,
    pub max: usize,
    /// Свой игрок в серверном мире.
    pub server: AttrRead,
    /// Тот же id в клиентском мире; None — сущность там не прочиталась.
    pub client: Option<AttrRead>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AttrState {
    Ok,
    /// Серверного мира нет: присоединились к чужой игре — своей серверной копии нет.
    NoServer,
    /// Свой игрок в серверном мире не найден или данные не сходятся.
    Unreadable,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveAttributes {
    pub state: AttrState,
    /// Чтение показателей проверено в игре (профиль сборки).
    pub verified: bool,
    pub attrs: Vec<LiveAttr>,
    pub network_server: Option<BTreeMap<String, f64>>,
    pub network_client: Option<BTreeMap<String, f64>>,
    /// Миллисекунды от включения.
    pub t: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LiveEvent {
    Status(LiveStatus),
    Player(LivePlayer),
    Attributes(LiveAttributes),
    #[cfg(feature = "trainer-write")]
    Trainer(crate::trainer::control::TrainerState),
}

/// Что читать кроме позиции.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LiveOptions {
    /// Показатели своего игрока из серверного мира (страница «Трейнер»).
    pub attributes: bool,
}

/// Почему не вышло подключиться.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectError {
    Absent,
    SeveralProcesses,
    NoAccess,
    UnknownBuild,
    NotVerified,
    CheckFailed,
}

/// Подключение к игре: только чтение.
pub trait Link: MemRead {
    fn is_alive(&self) -> bool;
    /// Сколько переходов сессии в логе этого запуска игры. Только число. None — не знаем.
    fn session_changes(&mut self) -> Option<usize>;
    /// Открыть игру на ЗАПИСЬ (отдельный дескриптор). Только трейнер, только после проверок защиты.
    #[cfg(feature = "trainer-write")]
    fn open_writer(&self) -> Result<Box<dyn crate::trainer::hold::MemWrite>, String> {
        Err("запись недоступна".into())
    }
    /// Свежая сверка кода игры с файлом прямо перед открытием записи: есть ли чужие патчи.
    /// `Some(false)` — нет; `Some(true)` — есть; `None` — проверить не вышло (запись не открываем).
    /// По умолчанию — `Some(false)`; настоящее подключение должно переопределить (`probe::compare_text`).
    #[cfg(feature = "trainer-write")]
    fn recheck_foreign_patches(&self) -> Option<bool> {
        Some(false)
    }
    /// Процесс игры (pid, время запуска): согласие «на свой риск» действует только для него.
    /// None — не знаем (согласие при подключении снимается).
    #[cfg(feature = "trainer-write")]
    fn process_key(&self) -> Option<(u32, u64)> {
        None
    }
}

pub struct Connected<L> {
    pub link: L,
    pub profile: Profile,
    pub foreign_patches: Option<bool>,
}

/// Откуда берётся подключение.
pub trait Source {
    type Link: Link;
    fn connect(&mut self) -> Result<Connected<Self::Link>, ConnectError>;
}

/// Живое подключение и всё, что к нему относится.
struct Session<L> {
    link: L,
    profile: Profile,
    reader: Option<PositionReader>,
    /// Миры последнего скана (для показателей нужен серверный).
    worlds: Vec<World>,
    /// Повторный скан ради серверного мира уже был (один раз на найденный мир).
    server_retry: bool,
    /// Когда можно сканировать снова.
    next_scan: Duration,
    /// Сканов с последнего принятого кадра: чем больше, тем реже следующий.
    scans: u32,
    /// Непринятых кадров подряд.
    bad: u32,
    next_session_check: Duration,
    changes: Option<usize>,
    /// Когда искать мир заново, если позиция так и не появилась после перехода сессии.
    verify_at: Option<Duration>,
    /// До какого момента искать мир часто (после перехода сессии).
    burst_until: Duration,
    /// Запись трейнера на время этого подключения (дескриптор закрывается вместе с сессией).
    #[cfg(feature = "trainer-write")]
    run: crate::trainer::control::Run,
}

/// Автомат состояний. Время даёт вызывающий: монотонные «часы» от включения «Онлайн».
pub struct Monitor<S: Source> {
    source: S,
    status: LiveStatus,
    conn: Option<Session<S::Link>>,
    next_connect: Duration,
    /// Неудачных проверок подключения подряд.
    failed_checks: u32,
    /// «Выключить»: поднят — память больше не читаем.
    stop: Arc<AtomicBool>,
    options: LiveOptions,
    /// Показатели, прочитанные на этом тике.
    attributes: Option<LiveAttributes>,
    /// Когда последний раз отдавали позицию и показатели.
    last_emit: Option<Duration>,
    /// Что включил пользователь в трейнере (только страница «Трейнер»).
    #[cfg(feature = "trainer-write")]
    trainer: Option<crate::trainer::control::SharedCtl>,
    #[cfg(feature = "trainer-write")]
    trainer_event: Option<crate::trainer::control::TrainerState>,
    #[cfg(feature = "trainer-write")]
    trainer_ran: bool,
    #[cfg(feature = "trainer-write")]
    trainer_last: Option<crate::trainer::control::TrainerState>,
}

impl<S: Source> Monitor<S> {
    pub fn new(source: S) -> Monitor<S> {
        Monitor {
            source,
            status: LiveStatus { game: LiveGame::Connecting, ..LiveStatus::default() },
            conn: None,
            next_connect: Duration::ZERO,
            failed_checks: 0,
            stop: Arc::default(),
            options: LiveOptions::default(),
            attributes: None,
            last_emit: None,
            #[cfg(feature = "trainer-write")]
            trainer: None,
            #[cfg(feature = "trainer-write")]
            trainer_event: None,
            #[cfg(feature = "trainer-write")]
            trainer_ran: false,
            #[cfg(feature = "trainer-write")]
            trainer_last: None,
        }
    }

    /// Подключить управление записью (страница «Трейнер»).
    #[cfg(feature = "trainer-write")]
    pub fn with_trainer(mut self, ctl: crate::trainer::control::SharedCtl) -> Monitor<S> {
        self.trainer = Some(ctl);
        self
    }

    /// Пауза до следующего тика: чаще, пока трейнер что-то удерживает.
    pub fn interval(&self) -> Duration {
        #[cfg(feature = "trainer-write")]
        if self.conn.as_ref().is_some_and(|c| c.run.holding()) {
            return HOLD_TICK;
        }
        TICK
    }

    pub fn with_options(mut self, options: LiveOptions) -> Monitor<S> {
        self.options = options;
        self
    }

    pub fn status(&self) -> LiveStatus {
        self.status
    }

    /// С флагом остановки: он проверяется перед каждым чтением, так что скан обрывается сразу.
    pub fn with_stop(source: S, stop: Arc<AtomicBool>) -> Monitor<S> {
        Monitor { stop, ..Monitor::new(source) }
    }

    /// Один тик. Возвращает то, что надо передать в интерфейс: смену статуса (если была) и позицию.
    pub fn step(&mut self, clock: &dyn Fn() -> Duration) -> Vec<LiveEvent> {
        let before = self.status;
        let player = if self.conn.is_some() {
            self.read(clock)
        } else {
            self.connect(clock);
            None
        };
        let mut out = Vec::new();
        if self.status != before {
            out.push(LiveEvent::Status(self.status));
        }
        // При частом тике (трейнер держит значение) позицию и показатели отдаём не чаще обычного.
        let now = clock();
        let due = self.last_emit.is_none_or(|t| now.saturating_sub(t) >= EMIT_EVERY);
        if due && (player.is_some() || self.attributes.is_some()) {
            self.last_emit = Some(now);
            out.extend(player.map(LiveEvent::Player));
            out.extend(self.attributes.take().map(LiveEvent::Attributes));
        }
        self.attributes = None;
        #[cfg(feature = "trainer-write")]
        {
            if !self.trainer_ran {
                self.trainer_idle();
            }
            self.trainer_ran = false;
            out.extend(self.trainer_event.take().map(LiveEvent::Trainer));
        }
        out
    }

    fn set(&mut self, game: LiveGame, problem: Option<Problem>) {
        self.status.game = game;
        self.status.problem = problem;
    }

    /// Статус без подключения: ни сборки, ни сведений о коде игры.
    fn disconnected(&mut self, game: LiveGame, problem: Option<Problem>) {
        self.status = LiveStatus { game, problem, ..LiveStatus::default() };
    }

    fn connect(&mut self, clock: &dyn Fn() -> Duration) {
        if clock() < self.next_connect {
            return;
        }
        let result = self.source.connect();
        let now = clock();
        let (game, problem, pause) = match result {
            Ok(c) => {
                self.failed_checks = 0;
                // Чтение позиции должно быть описано в профиле сборки (пометка «проверено» доступ не ограничивает).
                if c.profile.feature("position").is_none() {
                    (LiveGame::Error, Some(Problem::NotVerified), REFUSED_RETRY)
                } else {
                    #[cfg(feature = "trainer-write")]
                    if let Some(ctl) = &self.trainer {
                        crate::trainer::control::game_process(ctl, c.link.process_key());
                    }
                    self.status = LiveStatus {
                        game: LiveGame::Searching,
                        build: Some(c.profile.steam_build),
                        foreign_patches: c.foreign_patches,
                        problem: None,
                        adapted: c.profile.adapted,
                    };
                    self.conn = Some(Session {
                        link: c.link,
                        profile: c.profile,
                        reader: None,
                        worlds: Vec::new(),
                        server_retry: false,
                        next_scan: now,
                        scans: 0,
                        bad: 0,
                        next_session_check: now,
                        changes: None,
                        verify_at: None,
                        burst_until: Duration::ZERO,
                        #[cfg(feature = "trainer-write")]
                        run: Default::default(),
                    });
                    return;
                }
            }
            Err(ConnectError::Absent) => {
                self.failed_checks = 0;
                (LiveGame::Absent, None, FIND_RETRY)
            }
            Err(ConnectError::SeveralProcesses) => (LiveGame::Error, Some(Problem::SeveralProcesses), REFUSED_RETRY),
            Err(ConnectError::NoAccess) => (LiveGame::NoAccess, None, REFUSED_RETRY),
            Err(ConnectError::NotVerified) => (LiveGame::Error, Some(Problem::NotVerified), REFUSED_RETRY),
            Err(ConnectError::UnknownBuild) => (LiveGame::UnknownBuild, None, REFUSED_RETRY),
            Err(ConnectError::CheckFailed) => {
                let pause = probe::rescan_pause(self.failed_checks);
                self.failed_checks = self.failed_checks.saturating_add(1);
                (LiveGame::Error, Some(Problem::CheckFailed), pause)
            }
        };
        self.next_connect = now + pause;
        self.disconnected(game, problem);
    }

    fn read(&mut self, clock: &dyn Fn() -> Duration) -> Option<LivePlayer> {
        let now = clock();
        let c = self.conn.as_mut()?;
        if !c.link.is_alive() {
            self.conn = None;
            self.next_connect = now + FIND_RETRY;
            self.disconnected(LiveGame::Absent, None);
            return None;
        }
        // Лог нужен, только пока позиции нет: пока она читается, в него не заглядываем.
        if self.status.game == LiveGame::Ready {
            c.changes = None;
            c.verify_at = None;
        } else if now >= c.next_session_check {
            c.next_session_check = now + SESSION_CHECK;
            let changes = c.link.session_changes();
            // Первое число — точка отсчёта; любое отличие потом — игра куда-то перешла.
            let moved = c.changes.is_some() && changes.is_some() && changes != c.changes;
            c.changes = changes.or(c.changes);
            if moved {
                if c.reader.is_none() {
                    c.scans = 0;
                    c.next_scan = c.next_scan.min(now + SESSION_SCAN_DELAY);
                    c.burst_until = now + SESSION_BURST;
                } else {
                    c.verify_at = Some(now + SESSION_VERIFY);
                }
            }
        }
        if c.verify_at.is_some_and(|at| now >= at) {
            // Переход был, а в этом мире игрока всё нет — возможно, мир уже другой.
            c.verify_at = None;
            c.reader = None;
            c.server_retry = false;
            c.scans = 0;
            c.next_scan = now;
        }
        let mem = Cancellable { inner: &c.link, stop: &self.stop };
        if c.reader.is_none() {
            if now < c.next_scan {
                return None;
            }
            let found = find_client_world(&mem, &c.profile);
            let pause = pause_after(c.scans, c.changes.is_some(), now < c.burst_until);
            c.scans = c.scans.saturating_add(1);
            c.next_scan = clock() + pause;
            match found {
                Ok((world, worlds)) => {
                    c.reader = Some(PositionReader::new(world));
                    c.worlds = worlds;
                    c.bad = 0;
                }
                Err((game, problem)) => {
                    self.set(game, problem);
                    return None;
                }
            }
        }
        let frame = c.reader.as_mut()?.tick(&mem, &c.profile.ecs);
        if self.stop.load(Ordering::SeqCst) {
            return None;
        }
        match frame {
            Frame::Accepted(p) => {
                c.scans = 0;
                c.bad = 0;
                c.verify_at = None;
                let t = clock().as_millis() as u64;
                if self.options.attributes {
                    let client = c.reader.as_ref().map_or(0, |r| r.world());
                    let read = attrs::read_attributes(&mem, &c.profile.ecs, client, &c.worlds);
                    // Трейнер: запись — только здесь, когда позиция принята и свой игрок прочитан.
                    #[cfg(feature = "trainer-write")]
                    if let Some(ctl) = &self.trainer {
                        if !self.stop.load(Ordering::SeqCst) {
                            let own = super::session::own_player_status(&read);
                            let foreign = self.status.foreign_patches;
                            let link = &c.link;
                            // Свежая сверка нашла чужие изменения — окно узнает о них (и сможет спросить согласие).
                            let found = std::cell::Cell::new(false);
                            let mut open = |risk: bool| {
                                let fresh = link.recheck_foreign_patches();
                                if fresh == Some(true) {
                                    found.set(true);
                                }
                                match crate::trainer::control::accept_foreign(risk, fresh) {
                                Some(false) => link.open_writer(),
                                Some(true) => Err("в коде игры чужие изменения (свежая сверка)".to_string()),
                                None => Err("не удалось сверить код игры с файлом".to_string()),
                                }
                            };
                            let ev = c.run.tick(ctl, &mem, &c.profile, client, &c.worlds, own, foreign, &mut open);
                            if found.get() {
                                self.status.foreign_patches = Some(true);
                            }
                            self.trainer_ran = true;
                            if let Some(s) = ev {
                                self.trainer_last = Some(s.clone());
                                self.trainer_event = Some(s);
                            }
                        }
                    }
                    if read == Err(EcsError::NoServerWorld) && !c.server_retry {
                        // Серверного мира могло не быть при скане (он создаётся отдельно) — один повторный скан.
                        c.server_retry = true;
                        c.reader = None;
                        c.next_scan = now;
                    }
                    self.attributes = attributes_event(&c.profile, read, t);
                }
                self.set(LiveGame::Ready, None);
                return Some(LivePlayer { x: p.x, y: p.y, z: p.z, yaw: p.yaw, t });
            }
            Frame::InMenu | Frame::Rejected(Reject::Ecs(EcsError::NotFound | EcsError::BadPointer(_))) => {
                c.bad = 0;
                self.set(LiveGame::InMenu, None);
            }
            Frame::Rejected(Reject::WorldLost) => {
                // Скан — не сразу: пауза растёт, пока не появится хоть один принятый кадр.
                c.reader = None;
                c.server_retry = false;
                c.bad = 0;
                c.verify_at = None;
                let now = clock();
                c.next_scan = now + pause_after(c.scans, c.changes.is_some(), now < c.burst_until);
                c.scans = c.scans.saturating_add(1);
                self.set(LiveGame::InMenu, None);
            }
            Frame::Rejected(_) => {
                c.bad = c.bad.saturating_add(1);
                if c.bad >= BAD_FRAMES {
                    self.set(LiveGame::NoPosition, None);
                }
            }
        }
        None
    }
}

#[cfg(feature = "trainer-write")]
impl<S: Source> Monitor<S> {
    /// Последние шаги перед выходом потока (запись выключена): вернуть «как было». Дескриптор записи
    /// открывается, только если есть что возвращать; нет подключения — ничего не делаем.
    pub fn trainer_finish(&mut self, clock: &dyn Fn() -> Duration) {
        for _ in 0..3 {
            if !self.conn.as_ref().is_some_and(|c| c.run.needs_final()) {
                return;
            }
            self.step(clock);
        }
    }

    /// Тик без принятой позиции (меню, загрузка, игры нет): запись не идёт, дескриптор закрыт.
    fn trainer_idle(&mut self) {
        use crate::trainer::control::{lock, TrainerState};
        let Some(ctl) = &self.trainer else { return };
        let mut g = lock(ctl);
        let refresh = std::mem::take(&mut g.refresh);
        // Разовое не копим до входа в мир: иначе сработает пачкой. Пользователь увидит, что не вышло.
        let dropped_once = std::mem::take(&mut g.once).pop().map(|(id, _)| format!("{id}: не применено — игрок не в мире"));
        // Телепорт тоже не копим: итог — отказ (счётчик растёт, окно его покажет).
        let dropped_tp = g.teleport.take().is_some();
        // Пауза: дескриптор закрыт, rootId забыты, а «что записали / что было до нас» помним —
        // «× k» не умножается повторно, выключенное вернётся на ближайшем тике с записью.
        let last_tp = self.trainer_last.as_ref().map_or((0, None), |s| (s.tp_seq, s.tp_error.clone()));
        let tp = match self.conn.as_mut() {
            Some(c) => {
                c.run.pause(dropped_once.clone());
                c.run.republish(); // окно увидит состояние паузы — после неё Run должен прислать своё заново
                if dropped_tp {
                    c.run.teleport_dropped();
                }
                c.run.teleport_result()
            }
            None if dropped_tp => (last_tp.0.wrapping_add(1), Some(crate::trainer::control::TP_UNAVAILABLE.to_string())),
            None => last_tp,
        };
        let state = TrainerState {
            armed: g.arm,
            writing: false,
            backup: g.backup.clone(),
            holds: g.holds.iter().cloned().collect(),
            values: g.values.clone(),
            reasons: if g.arm { vec!["игрок не в мире или игра не найдена — запись приостановлена".into()] } else { vec![] },
            unverified: vec![],
            notice: dropped_once.or_else(|| self.trainer_last.as_ref().and_then(|s| s.notice.clone())),
            unavailable: self.trainer_last.as_ref().map(|s| s.unavailable.clone()).unwrap_or_default(),
            tp_seq: tp.0,
            tp_error: tp.1,
            risk: g.risk,
            teleport_armed: g.teleport_arm,
        };
        drop(g);
        if refresh || self.trainer_last.as_ref() != Some(&state) {
            self.trainer_last = Some(state.clone());
            self.trainer_event = Some(state);
        }
    }
}

/// Событие показателей. «Рваное» чтение — без события (следующий тик через 250 мс).
fn attributes_event(profile: &Profile, read: Result<attrs::Attributes, EcsError>, t: u64) -> Option<LiveAttributes> {
    let verified = profile.feature("attributes").is_some();
    let empty = |state| LiveAttributes { state, verified, attrs: Vec::new(), network_server: None, network_client: None, t };
    let a = match read {
        Ok(a) => a,
        Err(EcsError::Torn) => return None,
        Err(EcsError::NoServerWorld) => return Some(empty(AttrState::NoServer)),
        Err(_) => return Some(empty(AttrState::Unreadable)),
    };
    let attrs = profile
        .ecs
        .attributes
        .iter()
        .enumerate()
        .map(|(i, ty)| LiveAttr {
            id: ty.id.clone(),
            slots: ty.slots.clone(),
            current: ty.current,
            max: ty.max,
            server: a.server.attrs.get(i).cloned().unwrap_or(AttrRead::Absent),
            client: a.client.as_ref().map(|c| c.attrs.get(i).cloned().unwrap_or(AttrRead::Absent)),
        })
        .collect();
    Some(LiveAttributes {
        state: AttrState::Ok,
        verified,
        attrs,
        network_server: a.server.network,
        network_client: a.client.and_then(|c| c.network),
        t,
    })
}

/// Пауза перед следующим поиском. Долго без результата и лог читается — ищем совсем редко:
/// о входе в мир он подскажет сам. Без лога — не реже раза в минуту, иначе вход не заметить.
/// Сразу после перехода сессии (`burst`) — часто: игра грузит мир.
fn pause_after(scans: u32, log_works: bool, burst: bool) -> Duration {
    if burst {
        BURST_PAUSE
    } else if log_works && scans >= LONG_AFTER {
        LONG_PAUSE
    } else {
        probe::rescan_pause(scans)
    }
}

/// Память, которую перестают читать, как только «Онлайн» выключили.
struct Cancellable<'a> {
    inner: &'a dyn MemRead,
    stop: &'a AtomicBool,
}

impl MemRead for Cancellable<'_> {
    fn read(&self, addr: u64, buf: &mut [u8]) -> Result<(), MemError> {
        if self.stop.load(Ordering::SeqCst) {
            return Err(MemError::Unmapped(addr));
        }
        self.inner.read(addr, buf)
    }
    fn regions(&self) -> Vec<Region> {
        if self.stop.load(Ordering::SeqCst) {
            return Vec::new();
        }
        self.inner.regions()
    }
    fn readable(&self, r: Region) -> Vec<Region> {
        if self.stop.load(Ordering::SeqCst) {
            return Vec::new();
        }
        self.inner.readable(r)
    }
}

/// Скан миров с пределом объёма. Клиентский мир один — берём его. Несколько — только тот, где
/// игрок читается; если таких не один, не выбираем.
fn find_client_world(mem: &dyn MemRead, profile: &Profile) -> Result<(u64, Vec<World>), (LiveGame, Option<Problem>)> {
    let lay = &profile.ecs;
    if probe::check_scan_volume(probe::scan_volume(mem, lay)).is_err() {
        return Err((LiveGame::Error, Some(Problem::ScanTooLarge)));
    }
    let worlds = ecs::scan_worlds(mem, lay, ecs::SCAN_CHUNK).map_err(|e| {
        let problem = if e == EcsError::TooManyWorlds { Problem::SeveralWorlds } else { Problem::ScanFailed };
        (LiveGame::Error, Some(problem))
    })?;
    let clients: Vec<u64> = worlds.iter().filter(|w| w.kind == KIND_CLIENT).map(|w| w.base).collect();
    let chosen = match clients[..] {
        [w] => Ok(w),
        // Миров ещё нет: игра в главном меню или грузится.
        [] => Err((LiveGame::InMenu, None)),
        _ => {
            let mut live = clients
                .into_iter()
                .filter(|&w| matches!(PositionReader::new(w).tick(mem, lay), Frame::Accepted(_)));
            match (live.next(), live.next()) {
                (Some(w), None) => Ok(w),
                (None, _) => Err((LiveGame::InMenu, None)),
                _ => Err((LiveGame::Error, Some(Problem::SeveralWorlds))),
            }
        }
    };
    chosen.map(|w| (w, worlds))
}

/// Сколько проверок подряд «процесса игры нет» (по одной в секунду) считаем выходом из игры. Не загрузка,
/// не смерть, не заставка и не меню: там процесс есть, игрок просто временно не опознан.
pub const GONE_CHECKS: u32 = 3;

/// Счётчик «процесса игры нет N проверок подряд» для автовыключения трейнера и «Онлайн».
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GoneCounter {
    n: u32,
}

impl GoneCounter {
    /// Итог очередной проверки процесса. true — ровно один раз, когда игры нет уже `GONE_CHECKS` проверок
    /// подряд; снова — только после того, как процесс побывал.
    pub fn check(&mut self, running: bool) -> bool {
        if running {
            self.n = 0;
            return false;
        }
        self.n = self.n.saturating_add(1);
        self.n == GONE_CHECKS
    }

    /// Следить не за чем (ни «Онлайн», ни трейнера) — счёт заново.
    pub fn reset(&mut self) {
        self.n = 0;
    }
}

/// Куда отдавать события.
pub type Sink = Arc<dyn Fn(LiveEvent) + Send + Sync>;

#[derive(Default)]
struct Shared {
    /// Номер запуска: события старого потока после остановки не проходят.
    generation: u64,
    status: LiveStatus,
    /// Остановка работающего потока (разбудить и оборвать чтение): пока есть, «Онлайн» включён.
    stop: Option<(Sender<()>, Arc<AtomicBool>)>,
    /// Поток закончил работу (в том числе последний шаг возврата записи).
    done: Option<Arc<Done>>,
}

/// Сигнал «поток закончил»: ставится при выходе из потока (и при падении).
#[derive(Default)]
struct Done {
    flag: Mutex<bool>,
    cv: std::sync::Condvar,
}

impl Done {
    fn set(&self) {
        *lock(&self.flag) = true;
        self.cv.notify_all();
    }
    /// Ждать не дольше `limit`. true — поток закончил.
    fn wait(&self, limit: Duration) -> bool {
        let g = lock(&self.flag);
        let (g, _) = self.cv.wait_timeout_while(g, limit, |done| !*done).unwrap_or_else(|e| e.into_inner());
        *g
    }
}

struct DoneGuard(Arc<Done>);
impl Drop for DoneGuard {
    fn drop(&mut self) {
        self.0.set();
    }
}

/// Сколько stop ждёт последний шаг возврата записи (UI не зависает дольше).
#[cfg(feature = "trainer-write")]
const STOP_WAIT: Duration = Duration::from_millis(500);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Передать события запуска `generation`. false — запуск уже отменён.
/// Отправка идёт под замком, чтобы после остановки не проскочило старое событие.
fn publish(shared: &Mutex<Shared>, generation: u64, events: &[LiveEvent], sink: &Sink) -> bool {
    let mut s = lock(shared);
    if s.generation != generation {
        return false;
    }
    for e in events {
        if let LiveEvent::Status(status) = e {
            s.status = *status;
        }
        sink(e.clone());
    }
    true
}

/// Фоновый поток чтения: не больше одного работающего.
#[derive(Default)]
pub struct LiveService {
    shared: Arc<Mutex<Shared>>,
    /// Что включено в трейнере (команды `trainer_*`); живёт, пока работает программа.
    #[cfg(feature = "trainer-write")]
    pub trainer: crate::trainer::control::SharedCtl,
    /// Не даёт новому потоку начать, пока прежний не закончил (двух сканов сразу не бывает).
    gate: Arc<Mutex<()>>,
}

impl LiveService {
    pub fn status(&self) -> LiveStatus {
        lock(&self.shared).status
    }

    /// Запустить. `make` вызывается уже в потоке чтения (дескриптор процесса между потоками не ходит).
    /// Уже включено — только повторить текущий статус.
    pub fn start<S: Source, F: FnOnce() -> S + Send + 'static>(&self, make: F, sink: Sink) {
        self.start_with(make, sink, LiveOptions::default())
    }

    /// То же с выбором, что читать кроме позиции.
    pub fn start_with<S: Source, F: FnOnce() -> S + Send + 'static>(&self, make: F, sink: Sink, options: LiveOptions) {
        let (tx, rx) = mpsc::channel::<()>();
        let cancel = Arc::new(AtomicBool::new(false));
        let done = Arc::new(Done::default());
        let generation = {
            let mut s = lock(&self.shared);
            if s.stop.is_some() {
                sink(LiveEvent::Status(s.status));
                return;
            }
            s.generation += 1;
            s.stop = Some((tx, cancel.clone()));
            s.done = Some(done.clone());
            s.status = LiveStatus { game: LiveGame::Connecting, ..LiveStatus::default() };
            sink(LiveEvent::Status(s.status));
            s.generation
        };
        let (shared, gate) = (self.shared.clone(), self.gate.clone());
        #[cfg(feature = "trainer-write")]
        let trainer = self.trainer.clone();
        std::thread::spawn(move || {
            let _done = DoneGuard(done);
            let _one = lock(&gate);
            if lock(&shared).generation != generation {
                return;
            }
            let work = std::panic::AssertUnwindSafe(|| {
                let monitor = Monitor::with_stop(make(), cancel).with_options(options);
                #[cfg(feature = "trainer-write")]
                let monitor = if options.attributes { monitor.with_trainer(trainer.clone()) } else { monitor };
                let mut monitor = monitor;
                let started = Instant::now();
                loop {
                    let tick = Instant::now();
                    let events = monitor.step(&|| started.elapsed());
                    if !publish(&shared, generation, &events, &sink) {
                        break;
                    }
                    // Пауза до следующего тика; остановка будит сразу.
                    if rx.recv_timeout(monitor.interval().saturating_sub(tick.elapsed())) != Err(RecvTimeoutError::Timeout) {
                        break;
                    }
                }
                // Остановка: последний шаг при выключенной записи — вернуть «как было» (если есть что).
                #[cfg(feature = "trainer-write")]
                monitor.trainer_finish(&|| started.elapsed());
            });
            if std::panic::catch_unwind(work).is_err() {
                // Поток упал: дескриптор записи закрыт вместе с ним; включённое в трейнере снимаем.
                #[cfg(feature = "trainer-write")]
                {
                    let mut c = crate::trainer::control::lock(&trainer);
                    c.arm = false;
                    c.teleport_arm = false;
                    c.holds.clear();
                }
                let failed = LiveStatus { game: LiveGame::Error, problem: Some(Problem::Internal), ..LiveStatus::default() };
                let mut s = lock(&shared);
                if s.generation == generation {
                    s.stop = None;
                    s.status = failed;
                    sink(LiveEvent::Status(failed));
                }
            }
        });
    }

    pub fn stop(&self, sink: &Sink) {
        // Выключение чтения выключает и запись (бэкап этого сеанса остаётся).
        #[cfg(feature = "trainer-write")]
        let armed = {
            let mut c = crate::trainer::control::lock(&self.trainer);
            let armed = c.arm;
            c.arm = false;
            c.teleport_arm = false;
            c.teleport = None;
            c.holds.clear();
            // Разовое не доживёт до следующего входа в мир.
            c.once.clear();
            armed
        };
        let (running, done) = {
            let mut s = lock(&self.shared);
            let running = s.stop.take();
            let done = s.done.clone();
            if running.is_none() && s.status.game == LiveGame::Off {
                return;
            }
            s.generation += 1;
            s.status = LiveStatus::default();
            sink(LiveEvent::Status(s.status));
            (running, done)
        };
        if let Some((wake, cancel)) = running {
            // Будим поток (он выходит из цикла и делает последний шаг возврата), потом, если он не
            // уложился, обрываем чтение. Замок службы на время ожидания отпущен.
            drop(wake);
            #[cfg(feature = "trainer-write")]
            if armed {
                if let Some(d) = &done {
                    d.wait(STOP_WAIT);
                }
            }
            #[cfg(not(feature = "trainer-write"))]
            let _ = &done;
            cancel.store(true, Ordering::SeqCst);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::ecs::tests::layout;
    use crate::live::ecs::KIND_SERVER;
    use crate::live::mem::{MemError, Region, SnapshotMem};
    use crate::live::profile;
    use crate::live::synth::{raw_pos, Built, Synth, WorldSpec};
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;

    const WB: u64 = 0x10_0000_0000;

    /// Общая «игра», которую тест меняет на ходу.
    #[derive(Clone)]
    struct Fake {
        mem: Rc<RefCell<SnapshotMem>>,
        alive: Rc<Cell<bool>>,
        changes: Rc<Cell<Option<usize>>>,
        /// Сколько раз перечисляли области (то есть начинали скан).
        region_lists: Rc<Cell<u32>>,
        reads: Rc<Cell<u32>>,
        connects: Rc<Cell<u32>>,
        /// Сколько раз спрашивали про переходы сессии (то есть смотрели в лог).
        log_looks: Rc<Cell<u32>>,
        /// Отказы по очереди; кончились — подключение удаётся.
        errors: Rc<RefCell<VecDeque<ConnectError>>>,
        verified: bool,
        /// Поднять этот флаг, как только начали перечислять области (остановка посреди скана).
        stop_on_regions: Option<Arc<std::sync::atomic::AtomicBool>>,
        foreign: Option<bool>,
        /// Сколько раз открывали игру на запись.
        writer_opens: Rc<Cell<u32>>,
    }

    impl MemRead for Fake {
        fn read(&self, addr: u64, buf: &mut [u8]) -> Result<(), MemError> {
            self.reads.set(self.reads.get() + 1);
            self.mem.borrow().read(addr, buf)
        }
        fn regions(&self) -> Vec<Region> {
            self.region_lists.set(self.region_lists.get() + 1);
            if let Some(s) = &self.stop_on_regions {
                s.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            self.mem.borrow().regions()
        }
        fn readable(&self, r: Region) -> Vec<Region> {
            self.mem.borrow().readable(r)
        }
    }
    impl Link for Fake {
        fn is_alive(&self) -> bool {
            self.alive.get()
        }
        fn session_changes(&mut self) -> Option<usize> {
            self.log_looks.set(self.log_looks.get() + 1);
            self.changes.get()
        }
        #[cfg(feature = "trainer-write")]
        fn open_writer(&self) -> Result<Box<dyn crate::trainer::hold::MemWrite>, String> {
            self.writer_opens.set(self.writer_opens.get() + 1);
            Ok(Box::new(FakeWrite(self.mem.clone())))
        }
    }
    #[cfg(feature = "trainer-write")]
    struct FakeWrite(Rc<RefCell<SnapshotMem>>);
    #[cfg(feature = "trainer-write")]
    impl crate::trainer::hold::MemWrite for FakeWrite {
        fn write(&self, addr: u64, bytes: &[u8]) -> Result<(), MemError> {
            self.0.borrow_mut().try_put(addr, bytes).map_err(|_| MemError::Unmapped(addr))
        }
    }
    impl Source for Fake {
        type Link = Fake;
        fn connect(&mut self) -> Result<Connected<Fake>, ConnectError> {
            self.connects.set(self.connects.get() + 1);
            if let Some(e) = self.errors.borrow_mut().pop_front() {
                return Err(e);
            }
            let mut p = profile::all().remove(0);
            for f in &mut p.features {
                f.verified_in_game = false;
            }
            if !self.verified {
                p.features.clear();
            }
            Ok(Connected { link: self.clone(), profile: p, foreign_patches: self.foreign })
        }
    }

    fn fake(mem: SnapshotMem) -> Fake {
        Fake {
            mem: Rc::new(RefCell::new(mem)),
            alive: Rc::new(Cell::new(true)),
            changes: Rc::new(Cell::new(Some(1))),
            region_lists: Default::default(),
            reads: Default::default(),
            connects: Default::default(),
            log_looks: Default::default(),
            errors: Default::default(),
            verified: true,
            stop_on_regions: None,
            foreign: Some(false),
            writer_opens: Default::default(),
        }
    }

    fn world_spec(kind: u8) -> WorldSpec {
        WorldSpec { kind, entities: vec![(3, [3664.0, 120.5, 3556.25], true)], local_player: Some(3) }
    }

    fn one_world() -> (Fake, Built, profile::EcsLayout) {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let b = s.world(WB, ws, 0, &world_spec(KIND_CLIENT));
        (fake(s.mem.clone()), b, s.lay.clone())
    }

    /// Тесты гоняют автомат с ручными часами.
    struct Run {
        m: Monitor<Fake>,
        now: Cell<u64>,
    }
    impl Run {
        fn new(f: &Fake) -> Run {
            Run { m: Monitor::new(f.clone()), now: Cell::new(0) }
        }
        fn step(&mut self) -> Vec<LiveEvent> {
            let now = &self.now;
            let ev = self.m.step(&|| Duration::from_millis(now.get()));
            now.set(now.get() + 250);
            ev
        }
        /// Гнать автомат `secs` секунд, вернуть все события.
        fn run(&mut self, secs: f64) -> Vec<LiveEvent> {
            (0..(secs * 4.0) as u32).flat_map(|_| self.step()).collect()
        }
        fn game(&self) -> LiveGame {
            self.m.status().game
        }
        /// В какие секунды (от текущей) начинались сканы за `secs` секунд.
        fn scan_times(&mut self, f: &Fake, secs: u64) -> Vec<f64> {
            let start = self.now.get();
            let mut out = Vec::new();
            while self.now.get() - start < secs * 1000 {
                let (before, at) = (f.region_lists.get(), self.now.get() - start);
                self.step();
                if f.region_lists.get() > before {
                    out.push(at as f64 / 1000.0);
                }
            }
            out
        }
    }

    fn players(ev: &[LiveEvent]) -> Vec<LivePlayer> {
        ev.iter().filter_map(|e| if let LiveEvent::Player(p) = e { Some(*p) } else { None }).collect()
    }
    fn games(ev: &[LiveEvent]) -> Vec<LiveGame> {
        ev.iter().filter_map(|e| if let LiveEvent::Status(s) = e { Some(s.game) } else { None }).collect()
    }
    fn gaps(t: &[f64]) -> Vec<f64> {
        t.windows(2).map(|w| w[1] - w[0]).collect()
    }

    #[test]
    fn connects_scans_and_reports_position() {
        let (f, _, _) = one_world();
        let mut r = Run::new(&f);
        assert_eq!(r.game(), LiveGame::Connecting);
        // Первый тик — только подключение: интерфейс успевает показать «ищу игрока».
        let ev = r.step();
        assert_eq!(games(&ev), [LiveGame::Searching]);
        assert_eq!(f.region_lists.get(), 0);
        assert_eq!(r.m.status().build, Some(26430625));
        assert_eq!(r.m.status().foreign_patches, Some(false));
        let ev = r.step();
        assert_eq!(games(&ev), [LiveGame::Ready]);
        assert!(matches!(ev[0], LiveEvent::Status(_)), "статус — раньше позиции");
        let p = players(&ev);
        assert_eq!(p.len(), 1);
        assert!((p[0].x - 3664.0).abs() < 1e-6 && (p[0].y - 120.5).abs() < 1e-6 && (p[0].z - 3556.25).abs() < 1e-6);
        assert!((p[0].yaw - std::f64::consts::FRAC_PI_2).abs() < 1e-5);
        assert_eq!(p[0].t, 250);
        // Дальше — по позиции на тик, статус не повторяется, скан не повторяется.
        let scans = f.region_lists.get();
        let ev = r.run(60.0);
        assert_eq!((players(&ev).len(), games(&ev).len()), (240, 0));
        assert_eq!(f.region_lists.get(), scans);
        assert_eq!(f.connects.get(), 1);
    }

    #[test]
    fn game_not_running_is_polled() {
        let (f, _, _) = one_world();
        f.errors.borrow_mut().extend([ConnectError::Absent; 3]);
        let mut r = Run::new(&f);
        assert_eq!(games(&r.step()), [LiveGame::Absent]);
        r.run(2.5);
        assert_eq!(f.connects.get(), 1, "раньше 3 с не повторяем");
        r.run(0.5);
        assert_eq!(f.connects.get(), 2);
        let ev = r.run(8.0);
        assert!(!players(&ev).is_empty());
        assert_eq!(f.connects.get(), 4);
    }

    #[test]
    fn refusals_have_own_states_and_rare_retry() {
        for (e, game, problem) in [
            (ConnectError::UnknownBuild, LiveGame::UnknownBuild, None),
            (ConnectError::NoAccess, LiveGame::NoAccess, None),
            (ConnectError::SeveralProcesses, LiveGame::Error, Some(Problem::SeveralProcesses)),
            (ConnectError::CheckFailed, LiveGame::Error, Some(Problem::CheckFailed)),
        ] {
            let (f, _, _) = one_world();
            f.errors.borrow_mut().extend(vec![e; 100]);
            let mut r = Run::new(&f);
            r.step();
            assert_eq!((r.game(), r.m.status().problem, r.m.status().build), (game, problem, None), "{e:?}");
            let ev = r.run(60.0);
            assert!(ev.is_empty(), "{e:?}: один и тот же статус не повторяется");
            assert!(f.connects.get() <= 6, "{e:?}: {} попыток за минуту", f.connects.get());
            assert!(f.connects.get() >= 2, "{e:?}: повторяем");
            assert_eq!(f.reads.get(), 0);
        }
    }

    #[test]
    fn position_missing_in_profile_is_not_read() {
        let (mut f, _, _) = one_world();
        f.verified = false;
        let mut r = Run::new(&f);
        let ev = r.run(30.0);
        assert_eq!(r.game(), LiveGame::Error);
        assert_eq!(r.m.status().problem, Some(Problem::NotVerified));
        assert!(players(&ev).is_empty());
        assert_eq!((f.reads.get(), f.region_lists.get()), (0, 0));
    }

    #[test]
    fn menu_is_shown_without_rescans() {
        let (f, b, lay) = one_world();
        let mut r = Run::new(&f);
        r.run(1.0);
        assert_eq!(r.game(), LiveGame::Ready);
        let scans = f.region_lists.get();
        let id_at = b.lpd + lay.local_player_entity_id;
        let vals = {
            use crate::live::mem::MemRead;
            f.mem.borrow().read_u64(b.entity_map + lay.hash_map.values).unwrap()
        };
        let saved: Vec<u8> = f.mem.borrow().read_vec(vals, 64 * 8).unwrap();
        // Так было в живой игре: BadPointer, потом NotFound; плюс «id вне мира».
        for case in 0..3 {
            match case {
                0 => (0..64).for_each(|i| f.mem.borrow_mut().put_u64(vals + i * 8, 0)),
                1 => f.mem.borrow_mut().put_u32(id_at, 9),
                _ => f.mem.borrow_mut().put_u32(id_at, 0),
            }
            let ev = r.run(0.25);
            assert_eq!(games(&ev), [LiveGame::InMenu], "случай {case}");
            let ev = r.run(40.0);
            assert!(ev.is_empty(), "случай {case}: {ev:?}");
            f.mem.borrow_mut().put(vals, &saved);
            f.mem.borrow_mut().put_u32(id_at, 3);
            let ev = r.run(0.25);
            assert_eq!(games(&ev), [LiveGame::Ready]);
            assert_eq!(players(&ev).len(), 1);
        }
        assert_eq!(f.region_lists.get(), scans, "в меню не сканируем");
    }

    #[test]
    fn lost_world_rescans_with_growing_pause() {
        let (f, b, lay) = one_world();
        let mut r = Run::new(&f);
        r.run(1.0);
        f.mem.borrow_mut().put_u64(b.w + lay.self_pointers[2].0, 0);
        let ev = r.step();
        assert_eq!(games(&ev), [LiveGame::InMenu]);
        assert!(players(&ev).is_empty());
        let t = r.scan_times(&f, 450);
        assert!(t[0] >= 4.5 && t[0] <= 5.5, "первый новый скан — через 5 с: {t:?}");
        assert_eq!(&gaps(&t)[..3], [15.0, 60.0, 300.0], "{t:?}");
        assert_eq!(r.game(), LiveGame::InMenu, "повторные поиски не мигают «ищу»");
        // Мир вернулся — найден и читается.
        f.mem.borrow_mut().put_u64(b.w + lay.self_pointers[2].0, b.w + lay.self_pointers[2].1);
        let ev = r.run(301.0);
        assert!(!players(&ev).is_empty());
        assert_eq!(r.game(), LiveGame::Ready);
    }

    #[test]
    fn world_that_flaps_without_frames_does_not_scan_nonstop() {
        // Мир находится сканом, но пропадает раньше первого принятого кадра.
        let (f, b, lay) = one_world();
        f.mem.borrow_mut().put_u32(b.lpd + lay.local_player_entity_id, 0);
        let mut r = Run::new(&f);
        r.run(1.0);
        assert_eq!(r.game(), LiveGame::InMenu);
        f.mem.borrow_mut().put_u8(b.w + lay.kind, KIND_SERVER);
        r.step();
        let t = r.scan_times(&f, 30);
        assert!(t[0] >= 3.0, "{t:?}");
    }

    #[test]
    fn no_world_yet_is_menu_and_session_change_speeds_up() {
        let mut empty = SnapshotMem::new();
        empty.add_region(WB, 0x1000);
        let f = fake(empty);
        let mut r = Run::new(&f);
        r.step();
        let t = r.scan_times(&f, 100);
        assert_eq!(&gaps(&t)[..3], [5.0, 15.0, 60.0], "{t:?}");
        assert_eq!(r.game(), LiveGame::InMenu);
        // Сразу после очередного скана пауза — 60 с. Новый переход сессии сокращает её.
        let (full, _, _) = one_world();
        *f.mem.borrow_mut() = full.mem.borrow().clone();
        f.changes.set(Some(2));
        let t = r.scan_times(&f, 10);
        assert!(!t.is_empty() && t[0] <= 4.5 && t[0] >= 2.5, "{t:?}");
        assert_eq!(r.game(), LiveGame::Ready);
    }

    /// Долгая загрузка мира: после перехода сессии ищем часто, а не 5, 15, 60 с.
    #[test]
    fn long_world_load_after_session_change_is_found_quickly() {
        let mut empty = SnapshotMem::new();
        empty.add_region(WB, 0x1000);
        let f = fake(empty);
        let mut r = Run::new(&f);
        r.step();
        r.run(100.0);
        f.changes.set(Some(2));
        let t = r.scan_times(&f, 30);
        assert!(gaps(&t).iter().all(|g| *g <= 2.5), "{t:?}");
        // Мир появился через 30 с после перехода — найден за пару секунд.
        let (full, _, _) = one_world();
        *f.mem.borrow_mut() = full.mem.borrow().clone();
        r.run(3.0);
        assert_eq!(r.game(), LiveGame::Ready);
        // Вне этого окна — прежние паузы.
        assert_eq!(pause_after(0, true, false), Duration::from_secs(5));
        assert_eq!(pause_after(5, true, false), LONG_PAUSE);
        assert_eq!(pause_after(5, true, true), BURST_PAUSE);
    }

    #[test]
    fn log_is_not_read_while_position_works() {
        let (f, _, _) = one_world();
        let mut r = Run::new(&f);
        r.run(1.0);
        let looks = f.log_looks.get();
        r.run(60.0);
        assert_eq!(f.log_looks.get(), looks);
    }

    /// Смена мира: игра сделала новый клиентский мир, а старый остался целым и «в меню».
    #[test]
    fn ghost_world_is_left_after_session_change() {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        let old = s.world(WB, ws, 0, &world_spec(KIND_CLIENT));
        let new = s.world(0x20_0000_0000, ws, 0, &world_spec(KIND_CLIENT));
        let lay = s.lay.clone();
        let sp = (new.w + lay.self_pointers[0].0, new.w + lay.self_pointers[0].1);
        s.mem.put_u64(sp.0, 0); // второго мира пока нет
        let f = fake(s.mem.clone());
        let mut r = Run::new(&f);
        r.run(1.0);
        assert_eq!(r.game(), LiveGame::Ready);
        f.mem.borrow_mut().put_u32(old.lpd + lay.local_player_entity_id, 0); // старый мир — «в меню»
        r.run(2.0);
        f.mem.borrow_mut().put_u64(sp.0, sp.1);
        let scans = f.region_lists.get();
        r.run(60.0);
        assert_eq!(f.region_lists.get(), scans, "без перехода сессии не сканируем");
        f.changes.set(Some(2));
        let ev = r.run(25.0);
        assert!(players(&ev).is_empty());
        assert_eq!(f.region_lists.get(), scans, "обычной загрузке даём время");
        let ev = r.run(15.0);
        assert!(!players(&ev).is_empty(), "новый мир найден: из двух выбран тот, где есть игрок");
        assert_eq!(r.game(), LiveGame::Ready);
        // Один переход — одна проверка.
        let scans = f.region_lists.get();
        r.run(120.0);
        assert_eq!(f.region_lists.get(), scans);
    }

    #[test]
    fn position_back_in_time_cancels_the_check_scan() {
        let (f, b, lay) = one_world();
        let mut r = Run::new(&f);
        r.run(1.0);
        f.mem.borrow_mut().put_u32(b.lpd + lay.local_player_entity_id, 0);
        r.run(2.0);
        f.changes.set(Some(2));
        r.run(10.0);
        let scans = f.region_lists.get();
        f.mem.borrow_mut().put_u32(b.lpd + lay.local_player_entity_id, 3); // загрузилось
        r.run(60.0);
        assert_eq!((r.game(), f.region_lists.get()), (LiveGame::Ready, scans));
    }

    #[test]
    fn long_empty_search_slows_down_when_log_works() {
        let mut empty = SnapshotMem::new();
        empty.add_region(WB, 0x1000);
        let f = fake(empty.clone());
        let mut r = Run::new(&f);
        r.step();
        let t = r.scan_times(&f, 1000);
        assert_eq!(&gaps(&t)[..5], [5.0, 15.0, 60.0, 300.0, 300.0], "{t:?}");
        // Без лога подсказки о входе в мир нет — реже раза в минуту не ищем.
        let f = fake(empty);
        f.changes.set(None);
        let mut r = Run::new(&f);
        r.step();
        let t = r.scan_times(&f, 400);
        assert_eq!(&gaps(&t)[..5], [5.0, 15.0, 60.0, 60.0, 60.0], "{t:?}");
    }

    #[test]
    fn cancelled_monitor_reads_nothing_more_while_scanning() {
        let (mut f, _, _) = one_world();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        f.stop_on_regions = Some(stop.clone());
        let mut m = Monitor::with_stop(f.clone(), stop.clone());
        m.step(&|| Duration::ZERO);
        let ev = m.step(&|| Duration::from_millis(250));
        assert!(stop.load(std::sync::atomic::Ordering::SeqCst));
        assert!(players(&ev).is_empty());
        assert_eq!(f.reads.get(), 0, "после остановки память не читается");
    }

    #[test]
    fn absent_game_forgets_failed_checks() {
        let (f, _, _) = one_world();
        f.errors.borrow_mut().extend([ConnectError::CheckFailed; 3]);
        f.errors.borrow_mut().extend([ConnectError::Absent, ConnectError::CheckFailed]);
        let mut r = Run::new(&f);
        r.run(5.0 + 15.0 + 60.0 + 3.0 + 0.25); // три отказа, «игры нет», снова отказ
        assert_eq!(f.connects.get(), 5);
        r.run(5.0);
        assert_eq!(f.connects.get(), 6, "после перезапуска игры пауза снова короткая");
    }

    #[test]
    fn player_json_for_frontend() {
        let p = LivePlayer { x: 1.5, y: 2.0, z: 3.0, yaw: 0.5, t: 7 };
        assert_eq!(serde_json::to_string(&p).unwrap(), r#"{"x":1.5,"y":2.0,"z":3.0,"yaw":0.5,"t":7}"#);
    }

    #[test]
    fn two_client_worlds_are_not_guessed() {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        s.world(WB, ws, 0, &world_spec(KIND_CLIENT));
        s.world(0x20_0000_0000, ws, 0, &world_spec(KIND_CLIENT));
        let f = fake(s.mem.clone());
        let mut r = Run::new(&f);
        let ev = r.run(2.0);
        assert_eq!((r.game(), r.m.status().problem), (LiveGame::Error, Some(Problem::SeveralWorlds)));
        assert!(players(&ev).is_empty());
    }

    #[test]
    fn server_world_alone_gives_no_position() {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        s.world(WB, ws, 0, &world_spec(KIND_SERVER));
        let f = fake(s.mem.clone());
        let mut r = Run::new(&f);
        let ev = r.run(2.0);
        assert_eq!(r.game(), LiveGame::InMenu);
        assert!(players(&ev).is_empty());
    }

    #[test]
    fn too_much_memory_is_refused_unread() {
        let mut m = SnapshotMem::new();
        m.add_region(WB, probe::SCAN_LIMIT + 0x10_0000);
        let f = fake(m);
        let mut r = Run::new(&f);
        r.run(2.0);
        assert_eq!((r.game(), r.m.status().problem), (LiveGame::Error, Some(Problem::ScanTooLarge)));
        assert_eq!(f.reads.get(), 0);
    }

    #[test]
    fn bad_frames_become_no_position_only_after_two_seconds() {
        let (f, b, _) = one_world();
        let tr = b.records[0].2;
        let mut r = Run::new(&f);
        r.run(1.0);
        f.mem.borrow_mut().put(tr, &raw_pos(99999.0).to_le_bytes());
        for i in 0..7 {
            let ev = r.step();
            assert!(ev.is_empty(), "кадр {i}: {ev:?}");
        }
        let ev = r.step();
        assert_eq!(games(&ev), [LiveGame::NoPosition]);
        assert!(r.run(10.0).is_empty());
        f.mem.borrow_mut().put(tr, &raw_pos(3665.0).to_le_bytes());
        let ev = r.step();
        assert_eq!(games(&ev), [LiveGame::Ready]);
        // Редкие отклонённые кадры вперемешку с принятыми статус не меняют.
        for _ in 0..20 {
            f.mem.borrow_mut().put(tr, &raw_pos(99999.0).to_le_bytes());
            assert!(r.run(1.0).is_empty());
            f.mem.borrow_mut().put(tr, &raw_pos(3665.0).to_le_bytes());
            assert!(games(&r.step()).is_empty());
        }
    }

    #[test]
    fn closed_game_resets_and_reconnects() {
        let (f, _, _) = one_world();
        f.changes.set(None);
        let mut r = Run::new(&f);
        r.run(1.0);
        f.alive.set(false);
        let reads = f.reads.get();
        let ev = r.step();
        assert_eq!(games(&ev), [LiveGame::Absent]);
        assert_eq!(r.m.status(), LiveStatus { game: LiveGame::Absent, ..LiveStatus::default() });
        assert_eq!(f.reads.get(), reads, "из закрытой игры не читаем");
        f.alive.set(true);
        let ev = r.run(5.0);
        assert!(!players(&ev).is_empty());
        assert_eq!(f.connects.get(), 2);
    }

    #[test]
    fn foreign_patches_are_only_a_warning() {
        let (mut f, _, _) = one_world();
        f.foreign = Some(true);
        let mut r = Run::new(&f);
        let ev = r.run(1.0);
        assert!(!players(&ev).is_empty());
        assert_eq!(r.m.status().foreign_patches, Some(true));
    }

    #[test]
    fn status_json_for_frontend() {
        let s = LiveStatus { game: LiveGame::UnknownBuild, build: None, foreign_patches: Some(true), problem: Some(Problem::ScanTooLarge), adapted: false };
        assert_eq!(
            serde_json::to_string(&s).unwrap(),
            r#"{"game":"unknown-build","build":null,"foreignPatches":true,"problem":"scan-too-large","adapted":false}"#
        );
        assert_eq!(serde_json::to_string(&LiveGame::InMenu).unwrap(), r#""in-menu""#);
        assert_eq!(serde_json::to_string(&LiveGame::NoPosition).unwrap(), r#""no-position""#);
    }

    // ---- Показатели (этап 3) ----

    fn attrs_of(ev: &[LiveEvent]) -> Vec<LiveAttributes> {
        ev.iter().filter_map(|e| if let LiveEvent::Attributes(a) = e { Some(a.clone()) } else { None }).collect()
    }

    /// Хост: клиентский и серверный мир, свой игрок id 3, у него в сервере — ОЗ.
    fn host_world() -> Fake {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        s.world(WB, ws, 0, &world_spec(KIND_CLIENT));
        let sv = s.world(0x20_0000_0000, ws, 0, &WorldSpec { kind: KIND_SERVER, ..world_spec(KIND_SERVER) });
        let mut h = vec![0u8; 40];
        h[4] = 8; // storageOffset
        h[6] = 1; // активен
        h[8..12].copy_from_slice(&95i32.to_le_bytes());
        h[36..40].copy_from_slice(&120i32.to_le_bytes());
        s.attach(sv.w, &sv.records[0], "health", &h);
        fake(s.mem.clone())
    }

    fn run_with(f: &Fake, attributes: bool) -> Run {
        Run { m: Monitor::new(f.clone()).with_options(LiveOptions { attributes }), now: Cell::new(0) }
    }

    #[test]
    fn attributes_only_when_asked() {
        let f = host_world();
        let ev = Run::new(&f).run(2.0);
        assert!(attrs_of(&ev).is_empty(), "для карты показатели не читаем");

        let mut r = run_with(&f, true);
        let ev = r.run(2.0);
        let a = attrs_of(&ev);
        assert_eq!(a.len(), players(&ev).len(), "показатели — на каждый принятый кадр позиции");
        let last = a.last().unwrap();
        assert_eq!(last.state, AttrState::Ok);
        let h = last.attrs.iter().find(|x| x.id == "health").unwrap();
        assert_eq!((h.current, h.max, h.slots.len()), (0, 7, 8));
        let AttrRead::Ok(v) = &h.server else { panic!("{:?}", h.server) };
        assert_eq!((v.slots[0], v.slots[7]), (95, 120));
        // В клиентском мире атрибутов нет (server_only) — так и показываем.
        assert_eq!(h.client, Some(AttrRead::Absent));
        assert_eq!(last.attrs.iter().find(|x| x.id == "mana").unwrap().server, AttrRead::Absent);
    }

    #[test]
    fn no_server_world_is_reported_with_one_extra_scan() {
        let (f, _, _) = one_world();
        let mut r = run_with(&f, true);
        let ev = r.run(30.0);
        let a = attrs_of(&ev);
        assert!(!a.is_empty() && a.iter().all(|x| x.state == AttrState::NoServer && x.attrs.is_empty()));
        // Скан перечисляет области дважды (объём и сам скан); без показателей скан один.
        let (plain, _, _) = one_world();
        Run::new(&plain).run(30.0);
        assert_eq!(f.region_lists.get(), 2 * plain.region_lists.get(), "один повторный скан ради серверного мира, не больше");
        assert!(players(&ev).len() > 100, "позиция при этом читается");
        assert_eq!(r.game(), LiveGame::Ready);
    }

    #[test]
    fn attributes_json_for_frontend() {
        let a = LiveAttributes { state: AttrState::NoServer, verified: false, attrs: vec![], network_server: None, network_client: None, t: 5 };
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            r#"{"state":"no-server","verified":false,"attrs":[],"networkServer":null,"networkClient":null,"t":5}"#
        );
    }

    // ---- Запись трейнера (этап 4) ----

    /// Хост с выносливостью своего игрока 50/220; адрес слота «текущее».
    #[cfg(feature = "trainer-write")]
    fn stamina_world() -> (Fake, u64) {
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        s.world(WB, ws, 0, &world_spec(KIND_CLIENT));
        let sv = s.world(0x20_0000_0000, ws, 0, &world_spec(KIND_SERVER));
        let mut b = vec![0u8; 40];
        b[0..4].copy_from_slice(&7u32.to_le_bytes());
        b[4] = 8;
        b[6] = 1;
        b[8..12].copy_from_slice(&50i32.to_le_bytes());
        b[16..20].copy_from_slice(&220i32.to_le_bytes());
        s.attach(sv.w, &sv.records[0], "stamina", &b);
        let lay = s.lay.clone();
        let st = lay.attributes.iter().find(|a| a.id == "stamina").unwrap();
        let t = ecs::type_index(&s.mem, &lay, sv.w, st.ty.hash).unwrap();
        let rec = ecs::read_record(&s.mem, &lay, sv.records[0].1).unwrap();
        let at = ecs::component_addr(&s.mem, &lay, &rec, t, 40).unwrap().unwrap() + 8;
        (fake(s.mem.clone()), at)
    }

    #[cfg(feature = "trainer-write")]
    fn trainer_of(ev: &[LiveEvent]) -> Vec<crate::trainer::control::TrainerState> {
        ev.iter().filter_map(|e| if let LiveEvent::Trainer(s) = e { Some(s.clone()) } else { None }).collect()
    }

    #[cfg(feature = "trainer-write")]
    #[test]
    fn trainer_holds_stamina_through_monitor() {
        use crate::trainer::control::{lock, SharedCtl};
        let (f, at) = stamina_world();
        let ctl = SharedCtl::default();
        let mut r = Run { m: Monitor::new(f.clone()).with_options(LiveOptions { attributes: true }).with_trainer(ctl.clone()), now: Cell::new(0) };
        let cur = || f.mem.borrow().read_u32(at).unwrap() as i32;
        let ev = r.run(2.0);
        assert_eq!((f.writer_opens.get(), cur()), (0, 50), "без включения записи игра на запись не открывается");
        assert!(trainer_of(&ev).iter().all(|s| !s.armed));
        assert_eq!(r.m.interval(), TICK);
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("stamina".into());
        }
        let ev = r.run(1.0);
        assert_eq!((f.writer_opens.get(), cur()), (1, 220));
        assert!(trainer_of(&ev).last().unwrap().writing);
        assert_eq!(r.m.interval(), HOLD_TICK, "пока держим — 10 раз в секунду");
        // Игра «потратила» выносливость — следующий тик дописывает до максимума.
        f.mem.borrow_mut().put(at, &13i32.to_le_bytes());
        r.step();
        assert_eq!(cur(), 220);
        // Выключили — дескриптор закрыт, больше не пишем.
        lock(&ctl).arm = false;
        r.step();
        f.mem.borrow_mut().put(at, &13i32.to_le_bytes());
        r.run(2.0);
        assert_eq!(cur(), 13);
        assert_eq!(r.m.interval(), TICK);
    }

    #[cfg(feature = "trainer-write")]
    #[test]
    fn map_never_opens_game_for_writing() {
        use crate::trainer::control::{lock, SharedCtl};
        let (f, at) = stamina_world();
        let ctl = SharedCtl::default();
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("stamina".into());
        }
        // «Онлайн» на карте: без показателей и без управления записью.
        let ev = Run::new(&f).run(3.0);
        assert!(trainer_of(&ev).is_empty());
        assert_eq!((f.writer_opens.get(), f.mem.borrow().read_u32(at).unwrap()), (0, 50));
    }

    #[cfg(feature = "trainer-write")]
    #[test]
    fn service_stop_disarms() {
        let svc = LiveService::default();
        {
            let mut c = crate::trainer::control::lock(&svc.trainer);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("stamina".into());
        }
        let (out, _seen) = sink();
        svc.stop(&out);
        let c = crate::trainer::control::lock(&svc.trainer);
        assert!(!c.arm && c.holds.is_empty());
        assert_eq!(c.backup.as_deref(), Some("b"), "бэкап сеанса остаётся");
    }

    /// Хост с планером (`glide`, «держать 0») у своего игрока: слот 2 = 0.64; адрес слота.
    #[cfg(feature = "trainer-write")]
    fn glide_world() -> (Fake, u64) {
        use crate::trainer::slot::tests::attr;
        let mut s = Synth::new(layout());
        let ws = s.lay.world_size;
        s.world(WB, ws, 0, &world_spec(KIND_CLIENT));
        let sv = s.world(0x20_0000_0000, ws, 0, &world_spec(KIND_SERVER));
        let lay = s.lay.clone();
        let h = lay.slot_holds.iter().find(|h| h.id == "glide").unwrap().clone();
        s.attach(sv.w, &sv.records[0], "glide", &attr(&h, 3, &[1.0, 1.0, 0.64, 1.0, 1.0]));
        let t = ecs::type_index(&s.mem, &lay, sv.w, h.ty.hash).unwrap();
        let rec = ecs::read_record(&s.mem, &lay, sv.records[0].1).unwrap();
        let at = ecs::component_addr(&s.mem, &lay, &rec, t, h.ty.size).unwrap().unwrap() + 16;
        (fake(s.mem.clone()), at)
    }

    #[cfg(feature = "trainer-write")]
    fn trainer_run(f: &Fake, ctl: &crate::trainer::control::SharedCtl) -> Run {
        Run { m: Monitor::new(f.clone()).with_options(LiveOptions { attributes: true }).with_trainer(ctl.clone()), now: Cell::new(0) }
    }

    /// Тик без кадра (меню) не теряет «что записали / что было до нас»: выключенное потом возвращается;
    /// разовое при этом не копится, а отклоняется с пометкой.
    #[cfg(feature = "trainer-write")]
    #[test]
    fn idle_keeps_slot_memory_and_drops_once() {
        use crate::trainer::control::{lock, SharedCtl};
        let (f, at) = glide_world();
        let ctl = SharedCtl::default();
        let mut r = trainer_run(&f, &ctl);
        let glide = || f32::from_bits(f.mem.borrow().read_u32(at).unwrap());
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("glide".into());
        }
        r.run(1.0);
        assert_eq!(glide(), 0.0);
        // Меню: разовое просили — не применено, очередь пуста, пометка есть; память слотов цела.
        lock(&ctl).once.push(("addXp".into(), 5.0));
        r.m.trainer_idle();
        assert!(lock(&ctl).once.is_empty());
        let st = trainer_of(&[LiveEvent::Trainer(r.m.trainer_event.take().unwrap())]).remove(0);
        assert!(st.notice.as_deref().is_some_and(|n| n.contains("не применено") && n.contains("игрок не в мире")), "{st:?}");
        assert!(r.m.conn.as_ref().unwrap().run.has_pending(), "память слотов не сброшена");
        // Пока в меню, запись выключили; вернулись в мир — «как было» вернулось.
        lock(&ctl).arm = false;
        r.m.trainer_idle();
        assert_eq!(glide(), 0.0, "в меню в игру не пишем");
        r.run(1.0);
        assert_eq!(glide(), 0.64);
    }

    /// Остановка: последний шаг при выключенной записи возвращает «как было»; нечего возвращать —
    /// игра на запись заново не открывается.
    #[cfg(feature = "trainer-write")]
    #[test]
    fn finish_step_restores_and_does_not_reopen_when_nothing_to_restore() {
        use crate::trainer::control::{lock, SharedCtl};
        let (f, at) = glide_world();
        let ctl = SharedCtl::default();
        let mut r = trainer_run(&f, &ctl);
        let glide = || f32::from_bits(f.mem.borrow().read_u32(at).unwrap());
        {
            let mut c = lock(&ctl);
            c.arm = true;
            c.backup = Some("b".into());
            c.holds.insert("glide".into());
        }
        r.run(1.0);
        assert_eq!((glide(), f.writer_opens.get()), (0.0, 1));
        lock(&ctl).arm = false; // так делает stop
        let now = &r.now;
        r.m.trainer_finish(&|| Duration::from_millis(now.get()));
        assert_eq!(glide(), 0.64);
        assert!(!r.m.conn.as_ref().unwrap().run.needs_final());
        r.m.trainer_finish(&|| Duration::from_millis(now.get()));
        assert_eq!(f.writer_opens.get(), 1, "второй раз ничего не открываем");
    }

    /// Остановка при включённой записи не ждёт зря: поток выходит сразу после последнего шага.
    #[cfg(feature = "trainer-write")]
    #[test]
    fn service_stop_when_armed_is_prompt_and_thread_finishes() {
        let svc = LiveService::default();
        let (out, seen) = sink();
        let (_tries, make) = idle(false);
        svc.start_with(make, out.clone(), LiveOptions { attributes: true });
        wait_for(&seen, LiveGame::Absent);
        {
            let mut c = crate::trainer::control::lock(&svc.trainer);
            c.arm = true;
            c.once.push(("addXp".into(), 1.0));
        }
        let done = lock(&svc.shared).done.clone().unwrap();
        let t = Instant::now();
        svc.stop(&out);
        assert!(t.elapsed() < Duration::from_millis(400), "{:?}", t.elapsed());
        assert!(done.wait(Duration::from_secs(2)), "поток закончил");
        let c = crate::trainer::control::lock(&svc.trainer);
        assert!(!c.arm && c.once.is_empty(), "разовое не доживает до следующего входа в мир");
    }

    // ---- Поток ----

    /// Источник для потока: «игры нет», считает попытки; по желанию падает.
    struct Idle {
        panic: bool,
        tries: Arc<std::sync::atomic::AtomicU32>,
    }
    struct NoLink;
    impl MemRead for NoLink {
        fn read(&self, addr: u64, _: &mut [u8]) -> Result<(), MemError> {
            Err(MemError::Unmapped(addr))
        }
        fn regions(&self) -> Vec<Region> {
            Vec::new()
        }
    }
    impl Link for NoLink {
        fn is_alive(&self) -> bool {
            true
        }
        fn session_changes(&mut self) -> Option<usize> {
            None
        }
    }
    impl Source for Idle {
        type Link = NoLink;
        fn connect(&mut self) -> Result<Connected<NoLink>, ConnectError> {
            self.tries.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if self.panic {
                panic!("проверка: поток чтения упал");
            }
            Err(ConnectError::Absent)
        }
    }

    type Seen = Arc<Mutex<Vec<LiveEvent>>>;
    fn sink() -> (Sink, Seen) {
        let seen: Seen = Default::default();
        let s = seen.clone();
        (Arc::new(move |e| s.lock().unwrap().push(e)), seen)
    }
    fn wait_for(seen: &Seen, game: LiveGame) {
        let end = Instant::now() + Duration::from_secs(5);
        while !games(&seen.lock().unwrap()).contains(&game) {
            assert!(Instant::now() < end, "не дождались {game:?}: {:?}", seen.lock().unwrap());
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn idle(panic: bool) -> (Arc<std::sync::atomic::AtomicU32>, impl FnOnce() -> Idle + Send + 'static) {
        let tries = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let t = tries.clone();
        (tries, move || Idle { panic, tries: t })
    }

    #[test]
    fn game_gone_needs_several_checks_in_a_row_and_fires_once() {
        let mut g = GoneCounter::default();
        // Один-два пропуска подряд — не выход (процесс мог мигнуть при перезапуске, сбое опроса).
        assert!(!g.check(false) && !g.check(false));
        assert!(!g.check(true), "процесс снова виден — счёт заново");
        assert!(!g.check(false) && !g.check(false));
        assert!(g.check(false), "третий пропуск подряд");
        assert!(!g.check(false) && !g.check(false), "сообщаем один раз");
        assert!(!g.check(true));
        assert!(!g.check(false) && !g.check(false) && g.check(false), "после возвращения игры — снова");
        g.check(false);
        g.reset();
        assert!(!g.check(false) && !g.check(false) && g.check(false), "reset обнуляет");
        assert_eq!(GONE_CHECKS, 3);
    }

    #[test]
    fn service_start_stop() {
        use std::sync::atomic::Ordering::SeqCst;
        let svc = LiveService::default();
        assert_eq!(svc.status().game, LiveGame::Off);
        let (out, seen) = sink();
        let (tries, make) = idle(false);
        svc.start(make, out.clone());
        wait_for(&seen, LiveGame::Absent);
        assert_eq!(games(&seen.lock().unwrap()), [LiveGame::Connecting, LiveGame::Absent]);
        assert_eq!(svc.status().game, LiveGame::Absent);
        // Повторный запуск второй поток не создаёт, а только повторяет текущий статус.
        let (tries2, make2) = idle(false);
        svc.start(make2, out.clone());
        assert_eq!(games(&seen.lock().unwrap()).last(), Some(&LiveGame::Absent));
        svc.stop(&out);
        assert_eq!(svc.status().game, LiveGame::Off);
        assert_eq!(games(&seen.lock().unwrap()).last(), Some(&LiveGame::Off));
        let n = seen.lock().unwrap().len();
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(seen.lock().unwrap().len(), n, "после остановки событий нет");
        assert_eq!((tries.load(SeqCst), tries2.load(SeqCst)), (1, 0));
        // И снова включается.
        let (tries3, make3) = idle(false);
        let (out2, seen2) = sink();
        svc.start(make3, out2.clone());
        wait_for(&seen2, LiveGame::Absent);
        assert_eq!(tries3.load(SeqCst), 1);
        svc.stop(&out2);
        // Выключение выключенного ничего не шлёт.
        let n = seen2.lock().unwrap().len();
        svc.stop(&out2);
        assert_eq!(seen2.lock().unwrap().len(), n);
    }

    #[test]
    fn service_survives_a_crashed_reader() {
        let svc = LiveService::default();
        let (out, seen) = sink();
        svc.start(idle(true).1, out.clone());
        wait_for(&seen, LiveGame::Error);
        assert_eq!(svc.status().problem, Some(Problem::Internal));
        // Можно включить снова.
        let (out2, seen2) = sink();
        svc.start(idle(false).1, out2.clone());
        wait_for(&seen2, LiveGame::Absent);
        svc.stop(&out2);
    }
}
