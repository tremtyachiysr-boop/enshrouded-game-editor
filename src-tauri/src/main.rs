#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod frame;
mod game;
// Данные, картинки и карта редактора — из установленной игры (кэш первого запуска), а не из exe.
mod game_data;
use ens_live::{live, steam};
mod live_commands;
mod loadouts;
// Миникарта поверх окон: своё окно, сочетания клавиш.
mod minimap;
mod saves;
mod support;
mod trainer_commands;
mod window_state;
mod world_commands;

use tauri::Manager;

/// Обработчик команд окна (общий список и списки признаков сборки).
type Handler = Box<dyn Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync>;

/// Второй экземпляр программы запрещён (решение пользователя 29.11): два окна — две записи сейва
/// и два трейнера на одну игру. Именованный мьютекс живёт до выхода процесса.
#[cfg(windows)]
fn already_running() -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let name = wide(r"Local\enshrouded-save-editor-single-instance");
    // SAFETY: имя — строка с нулём в конце; дескриптор намеренно не закрываем (держим до выхода).
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if handle.is_null() || unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
        return false;
    }
    let (text, title) = (wide("Программа уже запущена.
The program is already running."), wide("Enshrouded Game Editor"));
    // SAFETY: строки с нулём в конце, окна-владельца нет.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONINFORMATION) };
    true
}

#[cfg(not(windows))]
fn already_running() -> bool {
    false
}

fn main() {
    if already_running() {
        return;
    }
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| minimap::on_shortcut(app, shortcut, event.state))
                .build(),
        )
        .manage(minimap::Minimap::default())
        .manage(window_state::Tracker::default())
        // Окно создаётся скрытым: ставим на прежнее место (позиция, размер, «развёрнуто»); показывает страница.
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                window_state::restore(&window);
                // Своя рамка: накладка на кнопку «развернуть» (меню Snap Layouts в Windows 11).
                frame::attach(&window);
            }
            // Файлы поддержки версии игры — до первого подключения трейнера (несколько маленьких файлов).
            support::reload(app.handle());
            Ok(())
        })
        .manage(live::service::LiveService::default())
        // Страница загружается заново — прежний переключатель «Онлайн» забыт: чтение игры останавливаем.
        .on_page_load(|webview, payload| {
            // Только главное окно: загрузка миникарты чтение игры не трогает.
            if payload.event() == tauri::webview::PageLoadEvent::Started && webview.label() == "main" {
                live_commands::stop_on_reload(webview.app_handle().clone());
            }
        })
        // Закрытие окна: трейнер возвращает изменённое «как было» и только потом процесс выходит.
        .on_window_event(|window, event| {
            window_state::on_event(window, event);
            frame::on_event(window, event);
            // Только Destroyed: CloseRequested может отменить окно «несохранённые правки», трейнер тогда должен работать дальше.
            if matches!(event, tauri::WindowEvent::Destroyed) && window.label() == "main" {
                minimap::close(window.app_handle());
                // Окно закрывается — слушать события некому; stop ждёт возврата записи не дольше 500 мс.
                let sink: live::service::Sink = std::sync::Arc::new(|_| {});
                window.app_handle().state::<live::service::LiveService>().stop(&sink);
            }
        });
    let base: Handler = Box::new(tauri::generate_handler![
            window_state::window_reveal,
            saves::list_saves,
            saves::list_worlds,
            saves::save_open,
            saves::save_summary,
            saves::save_write,
            saves::save_write_pair,
            saves::save_write_slot,
            saves::list_backups,
            saves::restore_backup,
            saves::pair_pending,
            saves::pair_restore,
            saves::pair_dismiss,
            saves::open_folder,
            saves::open_donate,
            loadouts::loadouts_load,
            loadouts::loadouts_save,
            loadouts::loadout_import,
            loadouts::loadout_export,
            world_commands::world_chests,
            game::game_running,
            game::save_check,
            game::game_build,
            live_commands::live_status,
            live_commands::live_start,
            live_commands::live_stop,
            trainer_commands::trainer_arm,
            trainer_commands::trainer_hold,
            trainer_commands::trainer_once,
            trainer_commands::trainer_refresh,
            trainer_commands::trainer_teleport,
            trainer_commands::trainer_teleport_check,
            frame::frame_max_button,
            minimap::minimap_config,
            minimap::minimap_online,
            minimap::minimap_state,
            support::support_status,
            support::support_add,
            support::support_save_verified,
        ]);
    let builder = builder.register_asynchronous_uri_scheme_protocol("gamedata", game_data::protocol);
    let data: Handler = Box::new(tauri::generate_handler![
        game_data::game_data_status,
        game_data::game_data_set_dir,
        game_data::game_data_open,
        game_data::game_data_close,
        game_data::game_data_commit,
        game_data::game_data_use,
        game_data::game_data_forget,
        game_data::game_data_put_image,
        game_data::game_data_tiles_todo,
        game_data::game_data_put_tile,
        game_data::game_data_log,
    ]);
    // Команды данных из игры — по приставке имени, остальное — общий список.
    let builder = builder.invoke_handler(move |invoke| {
        if invoke.message.command().starts_with("game_data_") {
            return data(invoke);
        }
        base(invoke)
    });
    builder.run(tauri::generate_context!()).expect("не удалось запустить приложение");
}
