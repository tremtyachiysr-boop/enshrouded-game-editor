import { useEffect, useId, useRef, type ReactNode } from 'react';
import { t, type Lang } from '../../i18n';

const FOCUSABLE = 'button:not(:disabled), input:not(:disabled), [href], select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])';

/** Модальное окно: Esc и клик по фону закрывают; Tab не покидает окно; danger — красная рамка. */
export function Modal({ open, onClose, title, children, danger = false, wide = false, lang = 'ru' }: {
  open: boolean;
  onClose: () => void;
  title: string;
  children: ReactNode;
  danger?: boolean;
  /** Широкое окно (выбор предмета, правка предмета). */
  wide?: boolean;
  lang?: Lang;
}) {
  const titleId = useId();
  const dialogRef = useRef<HTMLDivElement>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  // Фокус внутрь при открытии, возврат на прежний элемент при закрытии
  useEffect(() => {
    if (!open) return;
    const prev = document.activeElement as HTMLElement | null;
    const safe = dialogRef.current?.querySelector<HTMLElement>('[data-autofocus]');
    (safe ?? dialogRef.current)?.focus();
    return () => { prev?.focus?.(); };
  }, [open]);

  // Esc и ловушка Tab
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') { onCloseRef.current(); return; }
      if (e.key !== 'Tab') return;
      const dlg = dialogRef.current;
      if (!dlg) return;
      const items = Array.from(dlg.querySelectorAll<HTMLElement>(FOCUSABLE));
      if (items.length === 0) { e.preventDefault(); dlg.focus(); return; }
      const first = items[0];
      const last = items[items.length - 1];
      const active = document.activeElement;
      if (e.shiftKey && (active === first || active === dlg || !dlg.contains(active))) {
        e.preventDefault(); last.focus();
      } else if (!e.shiftKey && (active === last || !dlg.contains(active))) {
        e.preventDefault(); first.focus();
      }
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, [open]);

  if (!open) return null;
  return (
    <div className="kit-modal__backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div ref={dialogRef} tabIndex={-1} role="dialog" aria-modal="true" aria-labelledby={titleId} className={`kit-modal ${danger ? 'kit-modal--danger' : ''}${wide ? ' kit-modal--wide' : ''}`}>
        <header className="kit-modal__head">
          {danger && <span className="kit-modal__icon" aria-hidden="true">⚠</span>}
          <h2 id={titleId} className="kit-modal__title">{title}</h2>
          <button type="button" className="kit-modal__close" aria-label={t('kit.close', lang)} onClick={onClose}>
            <svg viewBox="0 0 10 10" width="10" height="10" aria-hidden="true"><path d="M0 0l10 10M10 0L0 10" /></svg>
          </button>
        </header>
        <div className="kit-modal__body">{children}</div>
      </div>
    </div>
  );
}
