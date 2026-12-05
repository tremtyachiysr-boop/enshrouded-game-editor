// Закрытие окна с несохранёнными правками: в браузере — beforeunload, в Tauri — onCloseRequested.
// В Tauri после подтверждения окно закрывается через destroy() (право core:window:allow-destroy в capabilities).
const inTauri = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

/** Ставит защиту; ask вызывается, когда в Tauri закрытие остановлено и нужно спросить пользователя. Возвращает снятие. */
export function installCloseGuard(isDirty: () => boolean, ask: () => void): () => void {
  if (inTauri()) {
    let off: (() => void) | null = null;
    let gone = false;
    void import('@tauri-apps/api/window').then(async ({ getCurrentWindow }) => {
      const un = await getCurrentWindow().onCloseRequested((e) => {
        if (isDirty()) { e.preventDefault(); ask(); }
      });
      if (gone) un(); else off = un;
    });
    return () => { gone = true; off?.(); };
  }
  const onUnload = (e: BeforeUnloadEvent) => {
    if (!isDirty()) return;
    e.preventDefault();
    e.returnValue = '';
  };
  window.addEventListener('beforeunload', onUnload);
  return () => window.removeEventListener('beforeunload', onUnload);
}

/** Закрыть окно без повторного вопроса (после подтверждения). В браузере закрывать нечего — защита просто снимается. */
export async function closeWindowNow(): Promise<void> {
  if (!inTauri()) return;
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  await getCurrentWindow().destroy();
}
