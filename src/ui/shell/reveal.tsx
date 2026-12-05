// Окно программы создаётся скрытым (src-tauri/src/window_state.rs) и показывается, когда странице есть что
// показать: так при запуске с готовыми данными игры не мелькает окно загрузки — сразу открывается редактор.
import { useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';

/** Показать окно после ближайшего кадра (повторный вызов ничего не делает). */
export function revealWindow(): void {
  if (!('__TAURI_INTERNALS__' in window)) return;
  requestAnimationFrame(() => requestAnimationFrame(() => void invoke('window_reveal').catch(() => {})));
}

/** Показывает окно, когда отрисован тот, внутри кого он стоит. */
export function RevealOnMount(): null {
  useEffect(revealWindow, []);
  return null;
}
