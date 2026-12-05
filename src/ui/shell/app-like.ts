// Окно программы ведёт себя как программа, а не как браузер (просьба пользователя 29.11):
// - правый клик: меню WebView (Назад, Обновить, Печать, «Проверить»…) не показываем нигде, и в полях
//   ввода тоже (решение пользователя 29.11): копировать/вставлять — Ctrl+C / Ctrl+V;
// - браузерные клавиши (обновить, печать, сохранить страницу, поиск, исходник, назад/вперёд) заглушены;
// - инструменты разработчика (F12, Ctrl+Shift+I/J/C) — только в отладочной сборке.
// Ctrl+Z / Ctrl+Y и прочие клавиши программы не трогаем.

/** Клавиша браузера, которую программа не должна пропускать. */
export function isBrowserKey(e: Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'>, dev: boolean): boolean {
  const ctrl = e.ctrlKey || e.metaKey;
  const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  const code = e.code;
  if (['F5', 'F3', 'F7', 'BrowserBack', 'BrowserForward', 'BrowserRefresh', 'BrowserSearch', 'BrowserHome'].includes(e.key)) return true;
  if (e.altKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'Home')) return true;
  // Ctrl + буква: по коду клавиши, чтобы работало и в русской раскладке.
  const letter = code.startsWith('Key') ? code.slice(3).toLowerCase() : k;
  if (ctrl && !e.altKey && ['r', 'p', 's', 'f', 'g', 'u', 'h', 'j', 'o', 'n', 't', 'w'].includes(letter) && !(e.shiftKey && ['i', 'j', 'c'].includes(letter))) return true;
  if (!dev && (e.key === 'F12' || (ctrl && e.shiftKey && ['i', 'j', 'c'].includes(letter)))) return true;
  return false;
}

/** Включить поведение «как в программе». Возвращает отключение. */
export function installAppLike(win: Window, dev: boolean): () => void {
  const onMenu = (e: MouseEvent) => e.preventDefault();
  const onKey = (e: KeyboardEvent) => {
    if (isBrowserKey(e, dev)) e.preventDefault();
  };
  win.addEventListener('contextmenu', onMenu, true);
  win.addEventListener('keydown', onKey, true);
  return () => {
    win.removeEventListener('contextmenu', onMenu, true);
    win.removeEventListener('keydown', onKey, true);
  };
}
