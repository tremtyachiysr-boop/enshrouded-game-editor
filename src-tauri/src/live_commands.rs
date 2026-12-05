// Команды «Онлайн»: тонкая прослойка между Tauri и `live::service`. Только чтение игры.
// `(async)` — команды идут не в главном потоке: они ждут замок, под которым отправляются события.
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, State};

use ens_live::live::service::{LiveEvent, LiveOptions, LiveService, LiveStatus, Sink};

const STATUS_EVENT: &str = "live://status";
const PLAYER_EVENT: &str = "live://player";
const ATTRIBUTES_EVENT: &str = "live://attributes";
/// Игра закрыта (процесса нет ≈3 с подряд): трейнер выключен сам; «Онлайн» на карте пусть выключит себя интерфейс.
const EXIT_EVENT: &str = "live://game-exit";
#[cfg(feature = "trainer-write")]
const TRAINER_EVENT: &str = "trainer://state";

/// Событие `live://game-exit`: что было включено, когда игра исчезла.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct GameExit {
    /// Запись трейнера была включена — теперь выключена.
    trainer: bool,
    /// Чтение игры («Онлайн» / страница «Трейнер») было включено; служба продолжает ждать игру.
    online: bool,
}

/// Один раз за запуск программы: поток, который раз в секунду смотрит, есть ли процесс игры (только пока
/// включены «Онлайн» или трейнер). Нет ≈3 проверок подряд — запись выключается, все удержания сняты, окно
/// получает событие. Загрузка, смерть, заставки, телепорт и меню процесс не убирают — это не выход.
fn ensure_game_watch(app: AppHandle) {
    static WATCH: std::sync::Once = std::sync::Once::new();
    WATCH.call_once(|| {
        std::thread::spawn(move || {
            use ens_live::live::service::{GoneCounter, LiveGame};
            let mut gone = GoneCounter::default();
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let service = app.state::<LiveService>();
                let online = service.status().game != LiveGame::Off;
                #[cfg(feature = "trainer-write")]
                let armed = ens_live::trainer::control::lock(&service.trainer).arm;
                #[cfg(not(feature = "trainer-write"))]
                let armed = false;
                if !online && !armed {
                    gone.reset();
                    continue;
                }
                if !gone.check(crate::game::is_running()) {
                    continue;
                }
                #[cfg(feature = "trainer-write")]
                let trainer = ens_live::trainer::control::disarm_for_exit(&service.trainer);
                #[cfg(not(feature = "trainer-write"))]
                let trainer = false;
                let _ = app.emit(EXIT_EVENT, GameExit { trainer, online });
            }
        });
    });
}

fn sink(app: AppHandle) -> Sink {
    Arc::new(move |e| {
        // Окно могло уже закрыться — тогда слушать некому.
        let _ = match e {
            LiveEvent::Status(s) => app.emit(STATUS_EVENT, s),
            LiveEvent::Player(p) => app.emit(PLAYER_EVENT, p),
            LiveEvent::Attributes(a) => app.emit(ATTRIBUTES_EVENT, a),
            #[cfg(feature = "trainer-write")]
            LiveEvent::Trainer(s) => app.emit(TRAINER_EVENT, s),
        };
    })
}

#[tauri::command(async)]
pub fn live_status(service: State<'_, LiveService>) -> LiveStatus {
    service.status()
}

#[tauri::command(async)]
#[cfg_attr(not(windows), allow(unused_variables))]
/// `attributes` — ещё и показатели своего игрока (страница «Трейнер»); без него — только позиция.
pub fn live_start(app: AppHandle, service: State<'_, LiveService>, attributes: Option<bool>) -> Result<(), String> {
    #[cfg(windows)]
    {
        use ens_live::live::game_link::{WindowsGame, GAME_EXE};
        let options = LiveOptions { attributes: attributes.unwrap_or(false) };
        ensure_game_watch(app.clone());
        service.start_with(|| WindowsGame::new(GAME_EXE), sink(app), options);
        Ok(())
    }
    #[cfg(not(windows))]
    Err("«Онлайн» работает только в Windows".into())
}

#[tauri::command(async)]
pub fn live_stop(app: AppHandle, service: State<'_, LiveService>) {
    service.stop(&sink(app));
}

/// В отдельном потоке: главный не должен ждать замок службы.
pub fn stop_on_reload(app: AppHandle) {
    std::thread::spawn(move || app.state::<LiveService>().stop(&sink(app.clone())));
}
