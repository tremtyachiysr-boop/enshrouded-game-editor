//! Своя рамка окна (заголовок рисует страница, `decorations: false`). Перетаскивание, разворот без захода
//! под панель задач и изменение размера за края делает сам Tauri; здесь — только то, чего у окна без рамки нет:
//! меню Snap Layouts (Windows 11) при наведении на кнопку «развернуть».
//!
//! Windows показывает это меню, когда окно под курсором отвечает на `WM_NCHITTEST` кодом `HTMAXBUTTON`.
//! Под курсором — WebView (другой процесс), поэтому поверх кнопки кладём невидимое дочернее окно:
//! оно отвечает `HTMAXBUTTON`, само обрабатывает нажатие (развернуть / восстановить) и сообщает странице
//! о наведении событием `frame-max` (`none` / `hover` / `down`) — страница подсвечивает кнопку.
//! Место кнопки сообщает страница командой `frame_max_button` (в физических пикселях, от правого края).

/// Событие для страницы: состояние кнопки «развернуть» под курсором.
#[cfg(windows)]
const EVENT: &str = "frame-max";

/// Страница сообщает место кнопки «развернуть»: отступ её правого края от правого края окна,
/// отступ сверху, ширина и высота — в физических пикселях. Нулевая ширина или высота — убрать накладку.
#[tauri::command]
pub fn frame_max_button(window: tauri::Window, right: i32, top: i32, width: i32, height: i32) {
    #[cfg(windows)]
    win::set_button(&window, win::Geometry { right, top, width, height });
    #[cfg(not(windows))]
    let _ = (window, right, top, width, height);
}

/// При запуске: создать накладку для главного окна (вызывается из главного потока).
pub fn attach(window: &tauri::WebviewWindow) {
    #[cfg(windows)]
    win::attach(window);
    #[cfg(not(windows))]
    let _ = window;
}

/// События окна: при смене размера накладка едет за кнопкой (кнопка привязана к правому краю).
pub fn on_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    #[cfg(windows)]
    if window.label() == "main" && matches!(event, tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. }) {
        if let Ok(h) = window.hwnd() {
            win::place(h.0 as _);
        }
    }
    #[cfg(not(windows))]
    let _ = (window, event);
}

#[cfg(windows)]
mod win {
    use super::EVENT;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::sync::{Mutex, OnceLock};
    use tauri::{AppHandle, Emitter, Manager};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, GetClientRect, GetParent, GetSystemMetrics, GetWindowRect, IsZoomed, PostMessageW,
        SetWindowPos, ShowWindow, HTMAXBUTTON, HTTOP, HWND_TOP, SC_MAXIMIZE, SC_RESTORE,
        SM_CYFRAME, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP,
        WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_SYSCOMMAND, WS_CHILD, WS_CLIPSIBLINGS,
    };

    // Объявлено здесь: в подключённом наборе возможностей windows-sys этих объявлений нет.
    #[repr(C)]
    struct WndClassW {
        style: u32,
        wnd_proc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
        cls_extra: i32,
        wnd_extra: i32,
        instance: *mut c_void,
        icon: *mut c_void,
        cursor: *mut c_void,
        background: *mut c_void,
        menu_name: *const u16,
        class_name: *const u16,
    }
    #[repr(C)]
    struct TrackMouseEventW {
        size: u32,
        flags: u32,
        hwnd: HWND,
        hover_time: u32,
    }
    const TME_LEAVE: u32 = 0x0002;
    const TME_NONCLIENT: u32 = 0x0010;
    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(class: *const WndClassW) -> u16;
        fn TrackMouseEvent(event: *mut TrackMouseEventW) -> i32;
        fn ReleaseCapture() -> i32;
    }

    /// Место кнопки «развернуть» относительно правого верхнего угла клиентской области (физические пиксели).
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub struct Geometry {
        pub right: i32,
        pub top: i32,
        pub width: i32,
        pub height: i32,
    }

    static APP: OnceLock<AppHandle> = OnceLock::new();
    static OVERLAY: AtomicIsize = AtomicIsize::new(0);
    static GEOMETRY: Mutex<Option<Geometry>> = Mutex::new(None);
    static HOVER: AtomicBool = AtomicBool::new(false);
    static PRESSED: AtomicBool = AtomicBool::new(false);

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn emit(state: &str) {
        if let Some(app) = APP.get() {
            let _ = app.emit_to("main", EVENT, state);
        }
    }

    pub fn attach(window: &tauri::WebviewWindow) {
        let Ok(parent) = window.hwnd() else { return };
        if OVERLAY.load(Ordering::Relaxed) != 0 {
            return;
        }
        let _ = APP.set(window.app_handle().clone());
        let class_name = wide("EnshroudedGameEditorMaxButton");
        let class = WndClassW {
            style: 0,
            wnd_proc: Some(wnd_proc),
            cls_extra: 0,
            wnd_extra: 0,
            instance: std::ptr::null_mut(),
            icon: std::ptr::null_mut(),
            cursor: std::ptr::null_mut(),
            background: std::ptr::null_mut(),
            menu_name: std::ptr::null(),
            class_name: class_name.as_ptr(),
        };
        // SAFETY: структура и строка живы на время вызовов; окно-родитель — живое главное окно, поток — его же.
        let overlay = unsafe {
            RegisterClassW(&class);
            // Окно без фона и без своей отрисовки: кнопку под ним видно, а мышь ловит оно.
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                std::ptr::null(),
                WS_CHILD | WS_CLIPSIBLINGS,
                0,
                0,
                0,
                0,
                parent.0 as _,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        if overlay.is_null() {
            return; // без накладки всё работает, нет только меню Snap Layouts (кнопку обслуживает страница)
        }
        OVERLAY.store(overlay as isize, Ordering::Relaxed);
        place(parent.0 as _);
    }

    pub fn set_button(window: &tauri::Window, geometry: Geometry) {
        let valid = geometry.width > 0 && geometry.height > 0 && geometry.right >= 0 && geometry.top >= 0;
        *GEOMETRY.lock().unwrap() = valid.then_some(geometry);
        if let Ok(h) = window.hwnd() {
            place(h.0 as _);
        }
    }

    /// Поставить накладку на кнопку (или спрятать, если место неизвестно).
    pub fn place(parent: HWND) {
        let overlay = OVERLAY.load(Ordering::Relaxed) as HWND;
        if overlay.is_null() {
            return;
        }
        let geometry = *GEOMETRY.lock().unwrap();
        // SAFETY: дескрипторы своих живых окон; при уже уничтоженном окне вызовы просто вернут ошибку.
        unsafe {
            let mut client: RECT = std::mem::zeroed();
            match geometry {
                Some(g) if GetClientRect(parent, &mut client) != 0 && client.right - g.right - g.width >= 0 => {
                    SetWindowPos(overlay, HWND_TOP, client.right - g.right - g.width, g.top, g.width, g.height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                }
                _ => {
                    ShowWindow(overlay, SW_HIDE);
                }
            }
        }
    }

    /// Верхняя кромка обычного (не развёрнутого) окна над кнопкой — как у остального заголовка: изменение размера.
    unsafe fn on_top_edge(overlay: HWND, parent: HWND, lparam: LPARAM) -> bool {
        if IsZoomed(parent) != 0 {
            return false;
        }
        let (mut window, mut frame): (RECT, RECT) = (std::mem::zeroed(), std::mem::zeroed());
        if GetWindowRect(overlay, &mut window) == 0 || GetWindowRect(parent, &mut frame) == 0 {
            return false;
        }
        let cursor = POINT { x: (lparam & 0xFFFF) as i16 as i32, y: ((lparam >> 16) & 0xFFFF) as i16 as i32 };
        // у окна без рамки клиентская область начинается на 1 пиксель ниже верха окна
        window.top - frame.top <= 1 && cursor.y < frame.top + GetSystemMetrics(SM_CYFRAME)
    }

    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let parent = GetParent(hwnd);
        match msg {
            WM_NCHITTEST => (if on_top_edge(hwnd, parent, lparam) { HTTOP } else { HTMAXBUTTON }) as LRESULT,
            WM_NCMOUSEMOVE if wparam == HTMAXBUTTON as WPARAM => {
                if !HOVER.swap(true, Ordering::Relaxed) {
                    let mut track = TrackMouseEventW { size: std::mem::size_of::<TrackMouseEventW>() as u32, flags: TME_LEAVE | TME_NONCLIENT, hwnd, hover_time: 0 };
                    TrackMouseEvent(&mut track);
                    emit(if PRESSED.load(Ordering::Relaxed) { "down" } else { "hover" });
                }
                0
            }
            WM_NCMOUSEMOVE => {
                // верхняя кромка: кнопка не подсвечена
                if HOVER.swap(false, Ordering::Relaxed) {
                    PRESSED.store(false, Ordering::Relaxed);
                    emit("none");
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_NCMOUSELEAVE => {
                HOVER.store(false, Ordering::Relaxed);
                PRESSED.store(false, Ordering::Relaxed);
                emit("none");
                0
            }
            // Нажатие обрабатываем сами: стандартная обработка рисует поверх старую системную кнопку.
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if wparam == HTMAXBUTTON as WPARAM => {
                PRESSED.store(true, Ordering::Relaxed);
                emit("down");
                0
            }
            WM_NCLBUTTONUP if wparam == HTMAXBUTTON as WPARAM => {
                if PRESSED.swap(false, Ordering::Relaxed) {
                    emit("hover");
                    let command = if IsZoomed(parent) != 0 { SC_RESTORE } else { SC_MAXIMIZE };
                    PostMessageW(parent, WM_SYSCOMMAND, command as WPARAM, 0);
                }
                0
            }
            // Верхняя кромка: размер меняет главное окно.
            WM_NCLBUTTONDOWN if wparam == HTTOP as WPARAM => {
                ReleaseCapture();
                PostMessageW(parent, WM_NCLBUTTONDOWN, wparam, lparam);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
