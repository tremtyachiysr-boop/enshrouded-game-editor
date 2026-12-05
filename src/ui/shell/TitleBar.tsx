// Своя рамка окна: заголовок вместо стандартного заголовка Windows (решение пользователя 02.12).
// Слева ромб и название, справа — свернуть / развернуть (восстановить) / закрыть в золотых рамках.
// Вокруг окна — своя векторная рамка с уголками (WindowFrame); развёрнутое окно — без неё, на весь экран.
// Перетаскивание и двойной щелчок — через data-tauri-drag-region (Tauri сам зовёт start_dragging / toggle maximize).
// Закрытие — обычный запрос close(): срабатывает защита несохранённых правок (close-guard.ts).
// Кнопку «развернуть» в Windows накрывает невидимая накладка из Rust (src-tauri/src/frame.rs): она даёт меню
// Snap Layouts, сама обрабатывает нажатие и сообщает о наведении событием `frame-max`. Вне Tauri кнопки ничего не делают.
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { loadLang, t } from '../../i18n';
import './titlebar.css';
import appIcon from './app-icon-64.png';

const APP_NAME = 'Enshrouded Game Editor';
const inTauri = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
type MaxState = 'none' | 'hover' | 'down';

const currentWindow = async () => (await import('@tauri-apps/api/window')).getCurrentWindow();
type AppWindow = Awaited<ReturnType<typeof currentWindow>>;

export function TitleBar() {
  const [lang, setLang] = useState(loadLang);
  const [maximized, setMaximized] = useState(false);
  const [maxState, setMaxState] = useState<MaxState>('none');
  const [active, setActive] = useState(true);
  const maxRef = useRef<HTMLButtonElement>(null);

  // Значок «развернуть / восстановить» следит за состоянием окна.
  useEffect(() => {
    if (!inTauri()) return;
    let gone = false;
    let off: (() => void) | null = null;
    void currentWindow().then(async (win) => {
      const sync = async () => {
        const m = await win.isMaximized();
        if (gone) return;
        setMaximized(m);
        // рамка окна и уголки (titlebar.css) у развёрнутого окна не рисуются
        document.documentElement.toggleAttribute('data-maximized', m);
      };
      void sync();
      const un = await win.onResized(() => void sync());
      if (gone) un(); else off = un;
    });
    return () => { gone = true; off?.(); };
  }, []);

  // Наведение и нажатие на кнопке «развернуть» приходят от накладки (мышь до страницы там не доходит).
  useEffect(() => {
    if (!inTauri()) return;
    let gone = false;
    let off: (() => void) | null = null;
    void import('@tauri-apps/api/event').then(async ({ listen }) => {
      const un = await listen<MaxState>('frame-max', (e) => setMaxState(e.payload));
      if (gone) un(); else off = un;
    });
    return () => { gone = true; off?.(); };
  }, []);

  // Место кнопки «развернуть» — накладке: отступ от правого края и размер в физических пикселях.
  // Сообщаем и при смене размера, и после смены «развёрнуто / обычное»: рамка окна (data-maximized)
  // меняется позже события resize, и без повторного отчёта накладка оставалась на старом месте —
  // поверх кнопки «закрыть» (нажатие разворачивало окно вместо закрытия).
  const reportRef = useRef<() => void>(() => {});
  useEffect(() => {
    if (!inTauri()) return;
    let last = '';
    const report = () => {
      const el = maxRef.current;
      if (!el) return;
      const r = el.getBoundingClientRect();
      const k = window.devicePixelRatio || 1;
      const args = {
        right: Math.round((document.documentElement.clientWidth - r.right) * k), top: Math.round(r.top * k),
        width: Math.round(r.width * k), height: Math.round(r.height * k),
      };
      const key = JSON.stringify(args);
      if (key === last) return;
      last = key;
      void import('@tauri-apps/api/core').then(({ invoke }) => invoke('frame_max_button', args)).catch(() => { last = ''; });
    };
    reportRef.current = report;
    report();
    window.addEventListener('resize', report);
    return () => { reportRef.current = () => {}; window.removeEventListener('resize', report); };
  }, []);
  useLayoutEffect(() => { reportRef.current(); }, [maximized]);

  // Неактивное окно — заголовок приглушён, как у обычных окон.
  useEffect(() => {
    const onFocus = () => setActive(true);
    const onBlur = () => setActive(false);
    window.addEventListener('focus', onFocus);
    window.addEventListener('blur', onBlur);
    return () => { window.removeEventListener('focus', onFocus); window.removeEventListener('blur', onBlur); };
  }, []);

  const act = (fn: (win: AppWindow) => Promise<void>) => () => {
    if (inTauri()) void currentWindow().then(fn).catch(() => { /* окно уже закрывается */ });
  };
  const button = (kind: 'min' | 'max' | 'close', label: string, onClick: () => void, icon: ReactNode, extra = '') => (
    <button type="button" tabIndex={-1} className={`titlebar__btn titlebar__btn--${kind}${extra}`} title={label} aria-label={label}
      onClick={onClick} data-testid={`titlebar-${kind}`} ref={kind === 'max' ? maxRef : undefined}>
      <svg viewBox="0 0 10 10" width="10" height="10" aria-hidden="true">{icon}</svg>
    </button>
  );

  return (
    <div className={`titlebar${active ? '' : ' is-inactive'}`} data-testid="titlebar">
      <div className="titlebar__drag" data-tauri-drag-region>
        <img className="titlebar__mark" src={appIcon} alt="" aria-hidden="true" draggable={false} />
        <span className="titlebar__title">{APP_NAME}</span>
      </div>
      {/* язык выбирают в строке состояния — подсказки берут его заново при наведении */}
      <div className="titlebar__controls" onPointerEnter={() => setLang(loadLang())}>
        {button('min', t('titlebar.minimize', lang), act((w) => w.minimize()), <path d="M0 5.5h10" />)}
        {button('max', t(maximized ? 'titlebar.restore' : 'titlebar.maximize', lang), act((w) => w.toggleMaximize()),
          maximized
            ? <path d="M2.5 2.5v-2h7v7h-2M.5 2.5h7v7h-7z" />
            : <path d="M.5.5h9v9h-9z" />,
          maxState === 'none' ? '' : ` is-${maxState}`)}
        {button('close', t('titlebar.close', lang), act((w) => w.close()), <path d="M0 0l10 10M10 0L0 10" />)}
      </div>
    </div>
  );
}

/** Окно целиком: заголовок сверху, под ним — программа. */
export function WindowFrame({ children }: { children: ReactNode }) {
  return (
    <div className="window">
      {/* уголки рамки окна — поверх содержимого, мышь не ловят */}
      <i className="window__corner window__corner--tl" aria-hidden="true" />
      <i className="window__corner window__corner--tr" aria-hidden="true" />
      <i className="window__corner window__corner--bl" aria-hidden="true" />
      <i className="window__corner window__corner--br" aria-hidden="true" />
      <TitleBar />
      <div className="window-body">{children}</div>
    </div>
  );
}
