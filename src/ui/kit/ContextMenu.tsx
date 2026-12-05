import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from 'react';
import { createPortal } from 'react-dom';

const EDGE = 8;

export type MenuItem = { label: string; onSelect: () => void; disabled?: boolean; danger?: boolean };

/**
 * Контекстное меню у точки (x, y): рисуется в document.body, по краям окна сдвигается внутрь.
 * Закрывается выбором пункта, кликом мимо, Esc, прокруткой, сменой размера окна и потерей фокуса окна.
 */
export function ContextMenu({ x, y, items, onClose, label }: {
  x: number; y: number; items: MenuItem[]; onClose: () => void; label?: string;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number }>({ left: x, top: y });
  const close = useRef(onClose);
  close.current = onClose;

  useLayoutEffect(() => {
    const r = ref.current?.getBoundingClientRect();
    const w = r?.width ?? 0, h = r?.height ?? 0;
    setPos({
      left: Math.max(EDGE, Math.min(x, window.innerWidth - w - EDGE)),
      top: Math.max(EDGE, Math.min(y, window.innerHeight - h - EDGE)),
    });
    ref.current?.querySelector<HTMLElement>('button:not(:disabled)')?.focus();
  }, [x, y]);

  useEffect(() => {
    const shut = () => close.current();
    const down = (e: PointerEvent) => { if (!ref.current?.contains(e.target as Node)) shut(); };
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); shut(); } };
    // правый клик в другом месте: старое меню закрывается, новое откроет обработчик ячейки
    const ctx = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) shut(); };
    document.addEventListener('pointerdown', down, true);
    document.addEventListener('contextmenu', ctx, true);
    document.addEventListener('keydown', key, true);
    window.addEventListener('scroll', shut, true);
    window.addEventListener('wheel', shut, true);
    window.addEventListener('resize', shut);
    window.addEventListener('blur', shut);
    return () => {
      document.removeEventListener('pointerdown', down, true);
      document.removeEventListener('contextmenu', ctx, true);
      document.removeEventListener('keydown', key, true);
      window.removeEventListener('scroll', shut, true);
      window.removeEventListener('wheel', shut, true);
      window.removeEventListener('resize', shut);
      window.removeEventListener('blur', shut);
    };
  }, []);

  // стрелки вверх/вниз — по доступным пунктам
  const onKeyDown = (e: ReactKeyboardEvent) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const list = [...(ref.current?.querySelectorAll<HTMLElement>('button:not(:disabled)') ?? [])];
    if (!list.length) return;
    const i = list.indexOf(document.activeElement as HTMLElement);
    const next = e.key === 'ArrowDown' ? (i + 1) % list.length : (i - 1 + list.length) % list.length;
    list[next]!.focus();
  };

  return createPortal(
    <div
      ref={ref} role="menu" aria-label={label} className="kit-menu" style={{ left: pos.left, top: pos.top }}
      onKeyDown={onKeyDown} onContextMenu={(e) => e.preventDefault()}
    >
      {items.map((it) => (
        <button
          key={it.label} type="button" role="menuitem" disabled={it.disabled}
          className={`kit-menu__item${it.danger ? ' kit-menu__item--danger' : ''}`}
          onClick={() => { onClose(); it.onSelect(); }}
        >
          {it.label}
        </button>
      ))}
    </div>,
    document.body,
  );
}
