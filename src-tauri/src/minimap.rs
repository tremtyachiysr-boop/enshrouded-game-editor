// Миникарта поверх окон (замысел — разработка/миникарта/замысел.md).
// Круглое окно без рамки, поверх всех окон, без панели задач, фокус у игры не забирает.
// Показ и скрытие — сочетанием клавиш, только пока на карте включён «Онлайн». Мышь всегда проходит сквозь
// окно в игру: у миникарты нет своих действий, все настройки — в программе (решение пользователя 31.12).
// Сочетания — системная регистрация (RegisterHotKey через tauri-plugin-global-shortcut), без перехвата клавиатуры.
//
// Окно после создания двигаем, показываем и прячем прямо через Win32 (SW_SHOWNOACTIVATE, SWP_NOACTIVATE):
// у tao показ окна идёт через SW_SHOW, а он делает окно активным — игра потеряла бы фокус.
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

pub const LABEL: &str = "minimap";
/// Показана ли миникарта (всем окнам).
const STATE_EVENT: &str = "minimap://state";

/// Пределы размера и отступа (логические пиксели, как в настройках).
pub const SIZE_MIN: u32 = 120;
pub const SIZE_MAX: u32 = 600;
pub const OFFSET_MAX: i32 = 4000;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Настройки окна миникарты из «Карты» (шестерёнка). Вид (прозрачность, масштаб) — дело самой страницы.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    /// Сочетание показа и скрытия, например `Ctrl+Shift+KeyM`.
    pub toggle: String,
    /// Диаметр, логические пиксели.
    pub size: u32,
    /// Угол экрана и отступ от него (логические пиксели).
    pub corner: Corner,
    pub dx: i32,
    pub dy: i32,
}

/// Место окна на мониторе, физические пиксели.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub side: i32,
}

/// Монитор: левый верхний угол и размер (физические пиксели), масштаб Windows.
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: f64,
}

/// Где стоит окно: угол монитора + отступ; окно целиком на мониторе, даже при большом отступе.
pub fn place(cfg: &Config, s: &Screen) -> Placement {
    let px = |v: f64| (v * s.scale).round() as i32;
    let side = px(cfg.size.clamp(SIZE_MIN, SIZE_MAX) as f64).min(s.w).min(s.h).max(1);
    let dx = px(cfg.dx.clamp(0, OFFSET_MAX) as f64);
    let dy = px(cfg.dy.clamp(0, OFFSET_MAX) as f64);
    let (left, top) = match cfg.corner {
        Corner::TopLeft => (true, true),
        Corner::TopRight => (false, true),
        Corner::BottomLeft => (true, false),
        Corner::BottomRight => (false, false),
    };
    let x = if left { s.x + dx } else { s.x + s.w - side - dx };
    let y = if top { s.y + dy } else { s.y + s.h - side - dy };
    Placement { x: x.clamp(s.x, s.x + s.w - side), y: y.clamp(s.y, s.y + s.h - side), side }
}

/// Почему сочетание не годится: `bad` — не разобрать, `busy` — занято другой программой.
#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
pub struct KeysCheck {
    pub toggle: Option<&'static str>,
}

/// Разобрать сочетание; ошибка разбора — без обращения к системе.
pub fn parse_keys(cfg: &Config) -> (Option<Shortcut>, KeysCheck) {
    let toggle = cfg.toggle.parse::<Shortcut>().ok();
    let check = KeysCheck { toggle: toggle.is_none().then_some("bad") };
    (toggle, check)
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct State {
    pub shown: bool,
}

struct Inner {
    /// «Онлайн» на карте включён: только тогда сочетания зарегистрированы и миникарта показывается.
    online: bool,
    shown: bool,
    cfg: Option<Config>,
    toggle: Option<Shortcut>,
    /// Сочетания сейчас зарегистрированы в системе.
    registered: Vec<Shortcut>,
}

/// Состояние миникарты. Замок `data` держим только на чтение и запись полей: сочетание клавиш приходит
/// в главном потоке, а регистрация сочетаний, показ окна и монитор ждут главный поток — под замком это
/// была бы взаимная блокировка. Команды из «Карты» идут по одной (`ops`), обработчик сочетания `ops` не берёт.
pub struct Minimap {
    data: Mutex<Inner>,
    ops: Mutex<()>,
}

impl Default for Minimap {
    fn default() -> Self {
        Minimap {
            data: Mutex::new(Inner { online: false, shown: false, cfg: None, toggle: None, registered: Vec::new() }),
            ops: Mutex::new(()),
        }
    }
}

fn data(m: &Minimap) -> std::sync::MutexGuard<'_, Inner> {
    m.data.lock().unwrap_or_else(|e| e.into_inner())
}

/// Что сделать с окном: снимок состояния, взятый под замком.
#[derive(Clone, Debug)]
struct Snapshot {
    shown: bool,
    cfg: Option<Config>,
}

fn snapshot(inner: &Inner) -> Snapshot {
    Snapshot { shown: inner.shown, cfg: inner.cfg.clone() }
}

fn emit_state<R: Runtime>(app: &AppHandle<R>, s: &Snapshot) {
    let _ = app.emit(STATE_EVENT, State { shown: s.shown });
}

/// Снять прежнее сочетание и зарегистрировать новое (пока «Онлайн» включён) или только проверить,
/// что система его даёт. Без замка `data`.
fn reregister<R: Runtime>(app: &AppHandle<R>, old: Vec<Shortcut>, key: Option<Shortcut>, online: bool, check: &mut KeysCheck) -> Vec<Shortcut> {
    for sc in old {
        let _ = app.global_shortcut().unregister(sc);
    }
    let mut now = Vec::new();
    if let Some(sc) = key {
        match app.global_shortcut().register(sc) {
            Ok(()) if online => now.push(sc),
            Ok(()) => {
                let _ = app.global_shortcut().unregister(sc);
            }
            Err(_) => check.toggle = Some("busy"),
        }
    }
    now
}

/// Настройки из «Карты»: сочетание, размер и место. Возвращает, годится ли сочетание.
#[tauri::command(async)]
pub fn minimap_config<R: Runtime>(app: AppHandle<R>, cfg: Config) -> KeysCheck {
    let state = app.state::<Minimap>();
    let _ops = state.ops.lock().unwrap_or_else(|e| e.into_inner());
    let (toggle, mut check) = parse_keys(&cfg);
    let (old, online, keys_changed, snap) = {
        let mut inner = data(&state);
        let keys_changed = inner.cfg.as_ref().map(|c| &c.toggle) != Some(&cfg.toggle);
        inner.toggle = toggle;
        inner.cfg = Some(cfg);
        let old = if keys_changed { std::mem::take(&mut inner.registered) } else { Vec::new() };
        (old, inner.online, keys_changed, snapshot(&inner))
    };
    if keys_changed {
        let now = reregister(&app, old, toggle, online, &mut check);
        data(&state).registered = now;
    }
    if let Some(w) = app.get_webview_window(LABEL) {
        win::apply(&app, &w, &snap);
    }
    check
}

/// «Онлайн» на карте включили или выключили: сочетание работает только при нём; выключили — миникарта прячется.
#[tauri::command(async)]
pub fn minimap_online<R: Runtime>(app: AppHandle<R>, on: bool) -> KeysCheck {
    let state = app.state::<Minimap>();
    let _ops = state.ops.lock().unwrap_or_else(|e| e.into_inner());
    let (old, keys, mut check, snap) = {
        let mut inner = data(&state);
        let check = inner.cfg.as_ref().map(|c| parse_keys(c).1).unwrap_or_default();
        if inner.online == on {
            return check;
        }
        inner.online = on;
        if !on {
            inner.shown = false;
        }
        (std::mem::take(&mut inner.registered), inner.toggle, check, snapshot(&inner))
    };
    let now = reregister(&app, old, if on { keys } else { None }, on, &mut check);
    data(&state).registered = now;
    if !on {
        if let Some(w) = app.get_webview_window(LABEL) {
            win::apply(&app, &w, &snap);
        }
    }
    emit_state(&app, &snap);
    check
}

#[tauri::command(async)]
pub fn minimap_state(state: tauri::State<'_, Minimap>) -> State {
    let inner = data(&state);
    State { shown: inner.shown }
}

/// Нажато зарегистрированное сочетание (главный поток).
pub fn on_shortcut<R: Runtime>(app: &AppHandle<R>, sc: &Shortcut, st: ShortcutState) {
    if st != ShortcutState::Pressed {
        return;
    }
    let state = app.state::<Minimap>();
    let snap = {
        let mut inner = data(&state);
        if !inner.online || inner.cfg.is_none() {
            return;
        }
        if inner.toggle.as_ref() != Some(sc) {
            return;
        }
        inner.shown = !inner.shown;
        snapshot(&inner)
    };
    emit_state(app, &snap);
    match app.get_webview_window(LABEL) {
        Some(w) => win::apply(app, &w, &snap),
        // Окна ещё нет: создаём в своём потоке (создание окна ждёт главный поток, а мы сейчас в нём).
        None if snap.shown => {
            let app = app.clone();
            std::thread::spawn(move || {
                if let Some(w) = create(&app, snap.cfg.as_ref()) {
                    // за время создания могли нажать ещё раз — показываем то, что сейчас
                    let now = snapshot(&data(&app.state::<Minimap>()));
                    win::apply(&app, &w, &now);
                }
            });
        }
        None => {}
    }
}

/// Окно создаётся при первом показе и дальше только прячется (страница загружена — показ сразу).
fn create<R: Runtime>(app: &AppHandle<R>, cfg: Option<&Config>) -> Option<tauri::WebviewWindow<R>> {
    let size = cfg.map(|c| c.size.clamp(SIZE_MIN, SIZE_MAX)).unwrap_or(260) as f64;
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html?minimap=1".into()))
        .title("Enshrouded Game Editor — minimap")
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .focusable(false)
        .visible(false)
        .inner_size(size, size)
        .build()
        .ok()
}

/// Главное окно закрыто — миникарта тоже (иначе спрятанное окно держало бы программу открытой).
pub fn close<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
}

fn screen<R: Runtime>(app: &AppHandle<R>) -> Option<Screen> {
    let m = app.primary_monitor().ok().flatten()?;
    let (p, s) = (m.position(), m.size());
    Some(Screen { x: p.x, y: p.y, w: s.width as i32, h: s.height as i32, scale: m.scale_factor() })
}

#[cfg(windows)]
mod win {
    use super::{place, screen, Snapshot};
    use tauri::{AppHandle, Runtime, WebviewWindow};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, IsWindowVisible, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST, SWP_NOACTIVATE,
        SWP_NOOWNERZORDER, SW_HIDE, SW_SHOWNOACTIVATE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };

    /// Привести окно к состоянию: место и размер, сквозная мышь (всегда), показ или скрытие — без активации.
    pub fn apply<R: Runtime>(app: &AppHandle<R>, w: &WebviewWindow<R>, s: &Snapshot) {
        let Ok(h) = w.hwnd() else { return };
        let hwnd = h.0 as HWND;
        if !s.shown {
            // SAFETY: hwnd — живое окно этого процесса (получено у Tauri).
            unsafe { ShowWindow(hwnd, SW_HIDE) };
            return;
        }
        let place = s.cfg.as_ref().zip(screen(app)).map(|(cfg, scr)| place(cfg, &scr));
        // SAFETY: hwnd — живое окно этого процесса (получено у Tauri); функции только меняют стиль, место и показ.
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let want = ex | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_LAYERED;
            if want != ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, want as isize);
            }
            if let Some(p) = place {
                SetWindowPos(hwnd, HWND_TOPMOST, p.x, p.y, p.side, p.side, SWP_NOACTIVATE | SWP_NOOWNERZORDER);
            }
            if IsWindowVisible(hwnd) == 0 {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
        }
    }
}

#[cfg(not(windows))]
mod win {
    use super::Snapshot;
    use tauri::{AppHandle, Runtime, WebviewWindow};
    pub fn apply<R: Runtime>(_app: &AppHandle<R>, w: &WebviewWindow<R>, s: &Snapshot) {
        let _ = if s.shown { w.show() } else { w.hide() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(corner: Corner, size: u32, dx: i32, dy: i32) -> Config {
        Config { toggle: "Ctrl+Shift+KeyM".into(), size, corner, dx, dy }
    }
    const FHD: Screen = Screen { x: 0, y: 0, w: 1920, h: 1080, scale: 1.0 };

    #[test]
    fn corners_and_offsets() {
        assert_eq!(place(&cfg(Corner::TopLeft, 240, 20, 30), &FHD), Placement { x: 20, y: 30, side: 240 });
        assert_eq!(place(&cfg(Corner::TopRight, 240, 20, 30), &FHD), Placement { x: 1920 - 240 - 20, y: 30, side: 240 });
        assert_eq!(place(&cfg(Corner::BottomLeft, 240, 20, 30), &FHD), Placement { x: 20, y: 1080 - 240 - 30, side: 240 });
        assert_eq!(place(&cfg(Corner::BottomRight, 240, 0, 0), &FHD), Placement { x: 1680, y: 840, side: 240 });
    }

    #[test]
    fn scale_and_second_monitor() {
        // монитор справа от основного, масштаб 150 %: размер и отступ — в физических пикселях
        let s = Screen { x: 1920, y: -200, w: 2560, h: 1440, scale: 1.5 };
        assert_eq!(place(&cfg(Corner::TopRight, 200, 10, 10), &s), Placement { x: 1920 + 2560 - 300 - 15, y: -200 + 15, side: 300 });
    }

    #[test]
    fn stays_on_screen() {
        // огромный отступ и размер — окно всё равно целиком на мониторе
        let p = place(&cfg(Corner::BottomRight, 5000, 9000, -50), &FHD);
        assert_eq!(p.side, (SIZE_MAX as i32).min(1080));
        assert!(p.x >= 0 && p.x + p.side <= 1920 && p.y >= 0 && p.y + p.side <= 1080, "{p:?}");
        assert_eq!(place(&cfg(Corner::TopLeft, 10, 0, 0), &FHD).side, SIZE_MIN as i32);
    }

    #[test]
    fn keys_parsed_and_checked() {
        let (a, c) = parse_keys(&cfg(Corner::TopLeft, 240, 0, 0));
        assert!(a.is_some());
        assert_eq!(c, KeysCheck::default());
        let mut bad = cfg(Corner::TopLeft, 240, 0, 0);
        bad.toggle = "Ctrl+Nope".into();
        let (a, c) = parse_keys(&bad);
        assert!(a.is_none());
        assert_eq!(c.toggle, Some("bad"));
        // старые настройки с сочетанием блокировки читаются: лишнее поле не мешает
        let old: Config = serde_json::from_str(r#"{"toggle":"F8","lock":"F9","size":260,"corner":"top-right","dx":40,"dy":40}"#).unwrap();
        assert_eq!(old.toggle, "F8");
    }
}
