// Состояние сессии из лога игры (строки `[Session] finished transition … (current='…')!`) и решения защиты:
// «можно ли читать позицию» и «можно ли писать». Чистые функции: входы → можно/нельзя и причины.
// Решение пользователя (29.11.2026): режим сессии и число игроков НЕ влияют на решения — состояние
// только определяется и показывается. Остаются технические проверки; любое «не знаю» = запрет.
use std::time::SystemTime;

use super::ecs::EcsError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionState {
    Lobby,
    HostOffline,
    HostOnline,
    ClientOnline,
    Unknown,
}

impl SessionState {
    pub fn from_name(s: &str) -> SessionState {
        match s {
            "Lobby" => SessionState::Lobby,
            "Host_Offline" => SessionState::HostOffline,
            "Host_Online" => SessionState::HostOnline,
            "Client_Online" => SessionState::ClientOnline,
            _ => SessionState::Unknown,
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            SessionState::Lobby => "Lobby",
            SessionState::HostOffline => "Host_Offline",
            SessionState::HostOnline => "Host_Online",
            SessionState::ClientOnline => "Client_Online",
            SessionState::Unknown => "unknown",
        }
    }
}

/// Время строки `[I 00:03:11,919] …` в миллисекундах от старта процесса.
fn line_time_ms(line: &str) -> Option<u64> {
    let rest = line.strip_prefix('[')?;
    let (_, rest) = rest.split_once(' ')?;
    let (t, _) = rest.split_once(']')?;
    let (hms, ms) = t.split_once(',')?;
    let mut it = hms.split(':');
    let h: u64 = it.next()?.parse().ok()?;
    let m: u64 = it.next()?.parse().ok()?;
    let s: u64 = it.next()?.parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some(((h * 60 + m) * 60 + s) * 1000 + ms.parse::<u64>().ok()?)
}

/// Откат времени строки больше этого — новый запуск; меньше — потоки игры записали строки
/// не по порядку.
const NEW_RUN_ROLLBACK_MS: u64 = 2000;

/// Последнее состояние сессии в тексте лога. Берётся только последний запуск процесса
/// (время строк отсчитывается от старта; если оно пошло назад — начался новый запуск).
/// Переход начат, но не закончен — Unknown. Чужие строки (в том числе с ником) не разбираются.
pub fn last_state(log: &str) -> SessionState {
    let mut state = SessionState::Unknown;
    let mut prev_ms = 0u64;
    for line in log.lines() {
        if let Some(ms) = line_time_ms(line) {
            if ms + NEW_RUN_ROLLBACK_MS < prev_ms {
                state = SessionState::Unknown; // новый запуск
                prev_ms = ms;
            }
            prev_ms = prev_ms.max(ms);
        }
        let Some(at) = line.find("] [Session] ") else { continue };
        let msg = &line[at + "] [Session] ".len()..];
        if msg.starts_with("started transition") {
            state = SessionState::Unknown;
        } else if msg.starts_with("finished transition") {
            state = msg
                .split_once("(current='")
                .and_then(|(_, r)| r.split_once("')"))
                .map(|(name, _)| SessionState::from_name(name))
                .unwrap_or(SessionState::Unknown);
        }
    }
    state
}

/// Переходы сессии последнего запуска для отчёта пробы. Строка лога целиком не отдаётся: только время,
/// «начат/закончен» и имена состояний, причём имя берётся лишь если это одно слово из латиницы и `_`
/// (или `<invalid>`) — чужой текст (ник) в отчёт не попадает.
pub fn transitions(log: &str) -> Vec<String> {
    transitions_timed(log).into_iter().map(|x| x.1).collect()
}

/// То же с временем строки (мс от старта процесса) — чтобы видеть отставание лога.
pub fn transitions_timed(log: &str) -> Vec<(u64, String)> {
    fn safe(s: &str) -> &str {
        let word = !s.is_empty() && s.len() <= 32 && s.bytes().all(|c| c.is_ascii_alphabetic() || c == b'_');
        if word || s == "<invalid>" {
            s
        } else {
            "?"
        }
    }
    fn quoted<'a>(s: &'a str, before: &str) -> &'a str {
        s.split_once(before).and_then(|(_, r)| r.split_once('\'')).map(|(v, _)| safe(v)).unwrap_or("?")
    }
    let mut out = Vec::new();
    let mut prev_ms = 0u64;
    for line in log.lines() {
        let Some(ms) = line_time_ms(line) else { continue };
        if ms + NEW_RUN_ROLLBACK_MS < prev_ms {
            out.clear(); // новый запуск
            prev_ms = ms;
        }
        prev_ms = prev_ms.max(ms);
        let Some(at) = line.find("] [Session] ") else { continue };
        let msg = &line[at + "] [Session] ".len()..];
        let verb = match msg.split_once(" transition ") {
            Some(("started", _)) => "started",
            Some(("finished", _)) => "finished",
            _ => continue,
        };
        out.push((ms, format!(
            "{:02}:{:02}:{:02},{:03} {verb} {} -> {} (current={})",
            ms / 3_600_000,
            ms / 60_000 % 60,
            ms / 1000 % 60,
            ms % 1000,
            quoted(msg, "from '"),
            quoted(msg, " to '"),
            quoted(msg, "(current='"),
        )));
    }
    out
}

/// Состояние с учётом свежести лога: файл старше старта процесса (или времени не знаем) — Unknown.
pub fn state_for_process(log: &str, log_modified: Option<SystemTime>, process_started: Option<SystemTime>) -> SessionState {
    match (log_modified, process_started) {
        (Some(m), Some(p)) if m >= p => last_state(log),
        _ => SessionState::Unknown,
    }
}

/// Есть ли свой игрок в серверном мире (нужен для записи).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnPlayer {
    /// Найден по LocalPlayerData клиентского мира, в серверном мире есть его сущность с PlayerState.
    Found,
    /// Серверного мира нет (вы присоединились к чужому миру) — запись технически недоступна.
    NoServerWorld,
    /// Серверный мир есть, но своего игрока в нём определить не удалось.
    NotIdentified,
    /// Ещё не проверяли / ошибка чтения.
    Unknown,
}

/// Итог поиска своего игрока (`player::own_server_player`) → вход решения о записи.
/// Нет серверного мира — так и называется; любая другая ошибка (несколько миров, чужая сессия,
/// рваное чтение, нет PlayerState) — «не удалось определить», то есть отказ.
pub fn own_player_status<T>(r: &Result<T, EcsError>) -> OwnPlayer {
    match r {
        Ok(_) => OwnPlayer::Found,
        Err(EcsError::NoServerWorld) => OwnPlayer::NoServerWorld,
        Err(_) => OwnPlayer::NotIdentified,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    UnknownBuild,
    BuildNotChecked,
    ForeignPatches,
    PatchesNotChecked,
    FeatureNotVerified,
    FeatureUnknown,
    NoBackup,
    BackupUnknown,
    NoServerWorld,
    OwnPlayerNotIdentified,
    OwnPlayerUnknown,
}

impl Reason {
    pub fn text(&self) -> &'static str {
        match self {
            Reason::UnknownBuild => "данные не для этой версии игры",
            Reason::BuildNotChecked => "версия игры не проверена",
            Reason::ForeignPatches => "в коде игры чужие изменения (другой трейнер?)",
            Reason::PatchesNotChecked => "код игры не сверен с файлом",
            Reason::FeatureNotVerified => "функция не проверена в игре",
            Reason::FeatureUnknown => "функции нет в профиле",
            Reason::NoBackup => "нет резервной копии сейвов",
            Reason::BackupUnknown => "резервная копия не проверена",
            Reason::NoServerWorld => "нет серверного мира (вы в чужом мире) — запись недоступна",
            Reason::OwnPlayerNotIdentified => "не удалось определить своего игрока в серверном мире",
            Reason::OwnPlayerUnknown => "свой игрок ещё не найден",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub allowed: bool,
    /// Почему нельзя (пусто, если можно).
    pub reasons: Vec<Reason>,
    /// Предупреждения, которые не запрещают.
    pub warnings: Vec<Reason>,
}

impl Decision {
    fn from(reasons: Vec<Reason>, warnings: Vec<Reason>) -> Decision {
        Decision { allowed: reasons.is_empty(), reasons, warnings }
    }
}

/// Входы решения. `None` — «не знаю».
#[derive(Clone, Debug)]
pub struct Inputs {
    /// SHA-256 exe совпал с профилем.
    pub build_known: Option<bool>,
    /// В `.text` памяти есть отличия от файла вне наших точек.
    pub foreign_patches: Option<bool>,
    /// У функции `verifiedInGame` (None — функции нет в профиле).
    pub feature_verified: Option<bool>,
    /// Бэкап сейвов сделан и проверен в этом сеансе.
    pub backup_done: Option<bool>,
    pub own_player: OwnPlayer,
    /// Только для показа: на решения не влияет.
    pub session: SessionState,
    /// Только для показа: на решения не влияет.
    pub players_in_server: Option<u32>,
}

fn build_reason(b: Option<bool>) -> Option<Reason> {
    match b {
        Some(true) => None,
        Some(false) => Some(Reason::UnknownBuild),
        None => Some(Reason::BuildNotChecked),
    }
}

/// Чтение позиции для карты: нужна только известная сборка. Чужие патчи — предупреждение.
pub fn decide_read(i: &Inputs) -> Decision {
    let reasons = build_reason(i.build_known).into_iter().collect();
    let warnings = match i.foreign_patches {
        Some(false) => vec![],
        Some(true) => vec![Reason::ForeignPatches],
        None => vec![Reason::PatchesNotChecked],
    };
    Decision::from(reasons, warnings)
}

/// Запись (этапы 4+): известная сборка, нет чужих патчей, функция проверена в игре,
/// бэкап сделан, найден компонент своего игрока в серверном мире. Иначе — запрет с причинами.
pub fn decide_write(i: &Inputs) -> Decision {
    let mut r = Vec::new();
    r.extend(build_reason(i.build_known));
    match i.foreign_patches {
        Some(false) => {}
        Some(true) => r.push(Reason::ForeignPatches),
        None => r.push(Reason::PatchesNotChecked),
    }
    match i.feature_verified {
        Some(true) => {}
        Some(false) => r.push(Reason::FeatureNotVerified),
        None => r.push(Reason::FeatureUnknown),
    }
    match i.backup_done {
        Some(true) => {}
        Some(false) => r.push(Reason::NoBackup),
        None => r.push(Reason::BackupUnknown),
    }
    match i.own_player {
        OwnPlayer::Found => {}
        OwnPlayer::NoServerWorld => r.push(Reason::NoServerWorld),
        OwnPlayer::NotIdentified => r.push(Reason::OwnPlayerNotIdentified),
        OwnPlayer::Unknown => r.push(Reason::OwnPlayerUnknown),
    }
    Decision::from(r, Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn tr(t: &str, from: &str, to: &str) -> String {
        format!(
            "[I {t}] [Session] started transition from '{from}' to '{to}' (current='<invalid>')!\n\
             [I {t}] [Session] 'JoinPlayers' (up)!\n\
             [I {t}] [Session] finished transition from '{from}' to '{to}' (current='{to}')!\n"
        )
    }

    #[test]
    fn states_from_log() {
        assert_eq!(last_state(""), SessionState::Unknown);
        assert_eq!(last_state(&tr("00:00:10,738", "Lobby", "Host_Offline")), SessionState::HostOffline);
        assert_eq!(last_state(&tr("00:00:10,738", "Lobby", "Host_Online")), SessionState::HostOnline);
        assert_eq!(last_state(&tr("00:00:10,738", "Lobby", "Client_Online")), SessionState::ClientOnline);
        assert_eq!(last_state(&tr("00:00:10,738", "Host_Offline", "Lobby")), SessionState::Lobby);
        assert_eq!(last_state(&tr("00:00:10,738", "Lobby", "Something_New")), SessionState::Unknown);
    }

    #[test]
    fn last_transition_wins() {
        let log = tr("00:00:10,738", "Lobby", "Host_Offline") + &tr("00:03:11,924", "Host_Offline", "Lobby")
            + &tr("00:05:00,001", "Lobby", "Host_Online");
        assert_eq!(last_state(&log), SessionState::HostOnline);
    }

    #[test]
    fn unfinished_transition_is_unknown() {
        let log = tr("00:00:10,738", "Lobby", "Host_Offline")
            + "[I 00:03:11,919] [Session] started transition from 'Host_Offline' to 'Lobby' (current='<invalid>')!\n";
        assert_eq!(last_state(&log), SessionState::Unknown);
    }

    #[test]
    fn transitions_of_last_run_without_foreign_text() {
        let log = tr("01:20:00,000", "Lobby", "Host_Online")
            + &tr("00:00:10,738", "Lobby", "Host_Offline")
            + "[I 00:01:00,000] [Session] Send allocator peak: 12 SomeNick\n"
            + "[I 00:03:11,919] [Session] started transition from 'Host_Offline' to 'Иван Петров' (current='<invalid>')!\n";
        let t = transitions(&log);
        assert_eq!(
            t,
            vec![
                "00:00:10,738 started Lobby -> Host_Offline (current=<invalid>)".to_string(),
                "00:00:10,738 finished Lobby -> Host_Offline (current=Host_Offline)".to_string(),
                "00:03:11,919 started Host_Offline -> ? (current=<invalid>)".to_string(),
            ]
        );
        assert!(!t.join("").contains("Nick"));
    }

    /// Потоки игры пишут строки с мелкой перестановкой времени — это не новый запуск.
    #[test]
    fn small_time_reorder_is_not_a_new_run() {
        let log = tr("00:00:10,738", "Lobby", "Host_Offline") + "[I 00:00:10,735] [core] late line\n";
        assert_eq!(last_state(&log), SessionState::HostOffline);
        assert_eq!(transitions(&log).len(), 2);
        let log = tr("00:00:10,738", "Lobby", "Host_Offline") + "[I 00:00:01,000] [core] new run\n";
        assert_eq!(last_state(&log), SessionState::Unknown);
        assert!(transitions(&log).is_empty());
    }

    #[test]
    fn only_after_process_start() {
        // Хвост прошлого запуска, затем новый запуск (время пошло с нуля) без переходов.
        let log = tr("01:20:00,000", "Lobby", "Host_Offline") + "[I 00:00:00,001] [core] new run\n";
        assert_eq!(last_state(&log), SessionState::Unknown);
        let log2 = tr("01:20:00,000", "Lobby", "Host_Offline") + &tr("00:00:09,000", "Lobby", "Client_Online");
        assert_eq!(last_state(&log2), SessionState::ClientOnline);
    }

    #[test]
    fn ignores_other_lines() {
        let log = tr("00:00:10,738", "Lobby", "Host_Offline")
            + "[I 00:00:11,000] [session] Sending new communication allowed mask 00000001 to player 0(0)\n\
               [I 00:00:12,000] [chat] finished transition (current='Lobby')\n\
               garbage line without time\n";
        assert_eq!(last_state(&log), SessionState::HostOffline);
    }

    #[test]
    fn stale_log_is_unknown() {
        let log = tr("00:00:10,738", "Lobby", "Host_Offline");
        let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let later = t0 + Duration::from_secs(60);
        assert_eq!(state_for_process(&log, Some(later), Some(t0)), SessionState::HostOffline);
        assert_eq!(state_for_process(&log, Some(t0), Some(later)), SessionState::Unknown);
        assert_eq!(state_for_process(&log, None, Some(t0)), SessionState::Unknown);
        assert_eq!(state_for_process(&log, Some(t0), None), SessionState::Unknown);
    }

    fn all_ok() -> Inputs {
        Inputs {
            build_known: Some(true),
            foreign_patches: Some(false),
            feature_verified: Some(true),
            backup_done: Some(true),
            own_player: OwnPlayer::Found,
            session: SessionState::HostOffline,
            players_in_server: Some(1),
        }
    }

    const SESSIONS: [SessionState; 5] = [
        SessionState::Lobby,
        SessionState::HostOffline,
        SessionState::HostOnline,
        SessionState::ClientOnline,
        SessionState::Unknown,
    ];

    #[test]
    fn write_table() {
        type Mut = fn(&mut Inputs);
        let cases: &[(&str, Mut, &[Reason])] = &[
            ("всё да", |_| {}, &[]),
            ("сборка неизвестна", |i| i.build_known = Some(false), &[Reason::UnknownBuild]),
            ("сборка не проверена", |i| i.build_known = None, &[Reason::BuildNotChecked]),
            ("чужие патчи", |i| i.foreign_patches = Some(true), &[Reason::ForeignPatches]),
            ("патчи не сверены", |i| i.foreign_patches = None, &[Reason::PatchesNotChecked]),
            ("функция не проверена", |i| i.feature_verified = Some(false), &[Reason::FeatureNotVerified]),
            ("функции нет", |i| i.feature_verified = None, &[Reason::FeatureUnknown]),
            ("нет бэкапа", |i| i.backup_done = Some(false), &[Reason::NoBackup]),
            ("бэкап не проверен", |i| i.backup_done = None, &[Reason::BackupUnknown]),
            ("нет серверного мира", |i| i.own_player = OwnPlayer::NoServerWorld, &[Reason::NoServerWorld]),
            ("свой не определён", |i| i.own_player = OwnPlayer::NotIdentified, &[Reason::OwnPlayerNotIdentified]),
            ("свой не искали", |i| i.own_player = OwnPlayer::Unknown, &[Reason::OwnPlayerUnknown]),
            (
                "всё не знаю",
                |i| {
                    i.build_known = None;
                    i.foreign_patches = None;
                    i.feature_verified = None;
                    i.backup_done = None;
                    i.own_player = OwnPlayer::Unknown;
                },
                &[
                    Reason::BuildNotChecked,
                    Reason::PatchesNotChecked,
                    Reason::FeatureUnknown,
                    Reason::BackupUnknown,
                    Reason::OwnPlayerUnknown,
                ],
            ),
        ];
        for (name, f, want) in cases {
            let mut i = all_ok();
            f(&mut i);
            let d = decide_write(&i);
            assert_eq!(d.reasons, want.to_vec(), "{name}");
            assert_eq!(d.allowed, want.is_empty(), "{name}");
        }
    }

    #[test]
    fn session_and_player_count_do_not_change_decisions() {
        for s in SESSIONS {
            for players in [None, Some(0), Some(1), Some(2), Some(16)] {
                let mut i = all_ok();
                i.session = s;
                i.players_in_server = players;
                assert!(decide_write(&i).allowed, "{s:?} {players:?}");
                assert!(decide_read(&i).allowed, "{s:?} {players:?}");
                i.build_known = None;
                assert!(!decide_write(&i).allowed);
                assert!(!decide_read(&i).allowed);
            }
        }
    }

    #[test]
    fn read_table() {
        let mut i = all_ok();
        // Для чтения остальное не нужно.
        i.feature_verified = None;
        i.backup_done = None;
        i.own_player = OwnPlayer::NoServerWorld;
        let d = decide_read(&i);
        assert!(d.allowed && d.reasons.is_empty() && d.warnings.is_empty());
        i.foreign_patches = Some(true);
        assert_eq!(decide_read(&i), Decision { allowed: true, reasons: vec![], warnings: vec![Reason::ForeignPatches] });
        i.foreign_patches = None;
        assert_eq!(decide_read(&i).warnings, vec![Reason::PatchesNotChecked]);
        i.build_known = Some(false);
        assert_eq!(decide_read(&i).reasons, vec![Reason::UnknownBuild]);
        i.build_known = None;
        assert_eq!(decide_read(&i).reasons, vec![Reason::BuildNotChecked]);
        assert!(!decide_read(&i).allowed);
    }

    #[test]
    fn own_player_mapping() {
        assert_eq!(own_player_status(&Ok::<u32, EcsError>(2)), OwnPlayer::Found);
        assert_eq!(own_player_status::<u32>(&Err(EcsError::NoServerWorld)), OwnPlayer::NoServerWorld);
        for e in [EcsError::Ambiguous, EcsError::Mismatch, EcsError::Torn, EcsError::NotFound, EcsError::BadWorld] {
            assert_eq!(own_player_status::<u32>(&Err(e)), OwnPlayer::NotIdentified, "{e:?}");
        }
    }

    #[test]
    fn reason_texts_do_not_blame_coop() {
        for r in [Reason::NoServerWorld, Reason::OwnPlayerNotIdentified] {
            assert!(!r.text().contains("кооп"));
        }
    }
}
