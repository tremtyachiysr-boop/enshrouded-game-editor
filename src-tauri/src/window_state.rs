//! Позиция, размер и «развёрнуто ли» главного окна: запоминаются при закрытии,
//! восстанавливаются при запуске. Файл — `window-state.json` в папке данных программы
//! (`%LOCALAPPDATA%\local.enshrouded.editor\`). Если сохранённое место не видно ни на одном
//! мониторе (сменилась конфигурация экранов), окно открывается как обычно — по центру основного.
//!
//! Окно в `tauri.conf.json` создаётся скрытым (`visible: false`), здесь ставится на место, а показывает его
//! страница (`window_reveal`), когда ей есть что показать: редактор или окно первого запуска, если данные
//! игры ещё надо прочитать. Так при запуске не видно ни прыжка на сохранённое место, ни окна загрузки.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{Manager, PhysicalPosition, PhysicalSize, Runtime, WebviewWindow, Window, WindowEvent};

const FILE_NAME: &str = "window-state.json";
/// Верхняя полоса окна (рамка Windows ~8 px + заголовок), часть которой должна быть на мониторе,
/// чтобы за окно можно было схватиться мышью: не меньше `MIN_VISIBLE_W × MIN_VISIBLE_H`.
const TITLE_BAND: i64 = 48;
const MIN_VISIBLE_W: i64 = 120;
const MIN_VISIBLE_H: i64 = 16;

/// Обычное (не развёрнутое) место окна в физических пикселях + флаг «развёрнуто».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowState {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

/// Прямоугольник монитора в физических пикселях.
#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Последнее известное состояние окна (обновляется по событиям перемещения и размера).
#[derive(Default)]
pub struct Tracker(Mutex<Option<WindowState>>);

/// Можно ли поставить окно на сохранённое место: верхняя полоса окна (заголовок)
/// хотя бы частью `MIN_VISIBLE_W × MIN_VISIBLE_H` лежит на одном из мониторов.
pub fn is_visible(state: &WindowState, monitors: &[Rect]) -> bool {
    if state.width == 0 || state.height == 0 {
        return false;
    }
    let (left, top) = (state.x as i64, state.y as i64);
    let right = left + state.width as i64;
    let bar_bottom = top + TITLE_BAND.min(state.height as i64);
    monitors.iter().any(|m| {
        let (ml, mt) = (m.x as i64, m.y as i64);
        let (mr, mb) = (ml + m.width as i64, mt + m.height as i64);
        let w = right.min(mr) - left.max(ml);
        let h = bar_bottom.min(mb) - top.max(mt);
        w >= MIN_VISIBLE_W.min(state.width as i64) && h >= MIN_VISIBLE_H.min(state.height as i64)
    })
}

pub fn parse(text: &str) -> Option<WindowState> {
    serde_json::from_str(text).ok()
}

pub fn load(path: &Path) -> Option<WindowState> {
    parse(&std::fs::read_to_string(path).ok()?)
}

/// Запись через временный файл: оборванная запись не портит прежнее состояние.
pub fn save(path: &Path, state: &WindowState) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.partial");
    std::fs::write(&tmp, serde_json::to_vec_pretty(state).map_err(std::io::Error::other)?)?;
    std::fs::rename(&tmp, path)
}

fn state_path<R: Runtime, M: Manager<R>>(app: &M) -> Option<PathBuf> {
    app.path().app_local_data_dir().ok().map(|d| d.join(FILE_NAME))
}

/// Окно уже показано (показываем один раз).
static SHOWN: AtomicBool = AtomicBool::new(false);
/// Развернуть ли окно при показе (из сохранённого состояния).
static MAXIMIZE: AtomicBool = AtomicBool::new(false);
/// Если страница так и не попросила показать окно (ошибка до первого кадра) — показать само через это время.
const REVEAL_FALLBACK: std::time::Duration = std::time::Duration::from_secs(30);

/// При запуске: поставить скрытое окно на сохранённое место (если оно видно). Показывает `reveal`.
pub fn restore<R: Runtime>(window: &WebviewWindow<R>) {
    if let Some(state) = state_path(window).and_then(|p| load(&p)) {
        let monitors: Vec<Rect> = window
            .available_monitors()
            .unwrap_or_default()
            .iter()
            .map(|m| Rect { x: m.position().x, y: m.position().y, width: m.size().width, height: m.size().height })
            .collect();
        if is_visible(&state, &monitors) {
            let _ = window.set_position(PhysicalPosition::new(state.x, state.y));
            let _ = window.set_size(PhysicalSize::new(state.width, state.height));
            *window.state::<Tracker>().0.lock().unwrap() = Some(state);
            MAXIMIZE.store(state.maximized, Ordering::Relaxed);
        }
    }
    let fallback = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(REVEAL_FALLBACK);
        reveal(&fallback);
    });
}

/// Показать окно (один раз): развернуть, если было развёрнуто, и дать фокус.
pub fn reveal<R: Runtime>(window: &WebviewWindow<R>) {
    if SHOWN.swap(true, Ordering::SeqCst) {
        return;
    }
    if MAXIMIZE.load(Ordering::Relaxed) {
        let _ = window.maximize();
    }
    let _ = window.show();
    let _ = window.set_focus();
}

/// Страница готова к показу (первый кадр редактора или окна первого запуска).
#[tauri::command]
pub fn window_reveal(window: WebviewWindow) {
    reveal(&window);
}

/// События окна: запоминаем обычное место (не в развёрнутом и не в свёрнутом виде),
/// при запросе закрытия пишем файл. Пишем и если закрытие потом отменят («несохранённые правки») — не страшно.
pub fn on_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    if window.label() != "main" {
        return;
    }
    match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => remember(window),
        WindowEvent::CloseRequested { .. } => {
            remember(window);
            let state = *window.state::<Tracker>().0.lock().unwrap();
            if let (Some(state), Some(path)) = (state, state_path(window)) {
                let _ = save(&path, &state);
            }
        }
        _ => {}
    }
}

/// (свёрнуто, развёрнуто). На Windows — прямо у системы: флаги tao во время события
/// перемещения при развороте ещё старые, и обычное место затиралось координатами экрана (проверено в exe).
#[cfg(windows)]
fn min_max<R: Runtime>(window: &Window<R>) -> (bool, bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsZoomed};
    match window.hwnd() {
        // SAFETY: дескриптор живого окна, функции только читают его состояние.
        Ok(h) => unsafe { (IsIconic(h.0 as _) != 0, IsZoomed(h.0 as _) != 0) },
        Err(_) => (true, false), // окна уже нет — ничего не запоминаем
    }
}

#[cfg(not(windows))]
fn min_max<R: Runtime>(window: &Window<R>) -> (bool, bool) {
    (window.is_minimized().unwrap_or(false), window.is_maximized().unwrap_or(false))
}

fn remember<R: Runtime>(window: &Window<R>) {
    let (minimized, maximized) = min_max(window);
    // Свёрнутое окно: место и флаг «развёрнуто» остаются прежними.
    if minimized {
        return;
    }
    let tracker = window.state::<Tracker>();
    let mut slot = tracker.0.lock().unwrap();
    if maximized {
        // Развёрнутое: координаты — экрана, обычное место не трогаем.
        if let Some(s) = slot.as_mut() {
            s.maximized = true;
        }
        return;
    }
    let (Ok(pos), Ok(size)) = (window.outer_position(), window.inner_size()) else { return };
    if size.width == 0 || size.height == 0 {
        return;
    }
    *slot = Some(WindowState { x: pos.x, y: pos.y, width: size.width, height: size.height, maximized: false });
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_HD: Rect = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    const RIGHT: Rect = Rect { x: 1920, y: 0, width: 2560, height: 1440 };

    fn st(x: i32, y: i32) -> WindowState {
        WindowState { x, y, width: 1400, height: 900, maximized: false }
    }

    #[test]
    fn visible_on_single_monitor() {
        assert!(is_visible(&st(100, 50), &[FULL_HD]));
        // Окно -8,-8 (так Windows ставит развёрнутое) — видно.
        assert!(is_visible(&st(-8, -8), &[FULL_HD]));
    }

    #[test]
    fn visible_partly_offscreen_while_title_bar_reachable() {
        // Правая часть за краем, но 200 пикселей заголовка на экране.
        assert!(is_visible(&st(1720, 100), &[FULL_HD]));
    }

    #[test]
    fn hidden_when_monitor_gone() {
        // Окно стояло на правом мониторе, его отключили.
        let s = st(2200, 100);
        assert!(is_visible(&s, &[FULL_HD, RIGHT]));
        assert!(!is_visible(&s, &[FULL_HD]));
    }

    #[test]
    fn hidden_when_title_bar_above_screen_or_sliver_only() {
        // Заголовок выше экрана — схватиться не за что.
        assert!(!is_visible(&st(100, -500), &[FULL_HD]));
        // На экране меньше 120 пикселей ширины.
        assert!(!is_visible(&st(1850, 100), &[FULL_HD]));
        assert!(!is_visible(&st(-1350, 100), &[FULL_HD]));
        assert!(!is_visible(&st(100, 1070), &[FULL_HD]));
    }

    #[test]
    fn hidden_without_monitors_or_with_empty_size() {
        assert!(!is_visible(&st(0, 0), &[]));
        assert!(!is_visible(&WindowState { width: 0, ..st(0, 0) }, &[FULL_HD]));
    }

    #[test]
    fn monitor_left_of_primary_negative_coords() {
        let left = Rect { x: -1920, y: 0, width: 1920, height: 1080 };
        assert!(is_visible(&st(-1700, 200), &[left, FULL_HD]));
        assert!(!is_visible(&st(-1700, 200), &[FULL_HD]));
    }

    #[test]
    fn save_then_load_roundtrip_and_bad_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join(FILE_NAME);
        assert_eq!(load(&path), None);
        let s = WindowState { x: -10, y: 20, width: 1500, height: 950, maximized: true };
        save(&path, &s).unwrap();
        assert_eq!(load(&path), Some(s));
        assert!(!path.with_extension("json.partial").exists());
        std::fs::write(&path, "{не json").unwrap();
        assert_eq!(load(&path), None);
        assert_eq!(parse(r#"{"x":1,"y":2,"width":3}"#), None);
    }
}
