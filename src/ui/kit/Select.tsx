import { useCallback, useEffect, useId, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { popupStyle, usePopup } from './popup';

export type SelectOption<V> = {
  value: V;
  label: ReactNode;
  /** Недоступный пункт: виден, но не выбирается; `note` — пояснение рядом с названием. */
  disabled?: boolean;
  note?: string;
  /** Цвет названия (редкость). */
  color?: string;
};

/**
 * Выпадающий список набора (вместо системного выпадающего списка: решение пользователя 30.12 — системных элементов
 * в окнах нет). Кнопка в рамке поля и список нашего вида под ней (сверху — если снизу не помещается),
 * длинный список прокручивается. Закрывается выбором и как всякая выпадающая панель набора (popup.ts:
 * щелчок мимо, прокрутка снаружи, Esc — окно вокруг остаётся открытым). Подпись — отдельный элемент, не `<label>`: щелчок по пункту
 * не должен снова открывать список.
 */
export function Select<V extends string | number>({ label, value, options, onChange, testId, className, disabled }: {
  label: string;
  value: V;
  options: SelectOption<V>[];
  onChange: (v: V) => void;
  testId?: string;
  className?: string;
  disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const labelId = useId();
  const current = options.find((o) => o.value === value);
  const close = useCallback(() => setOpen(false), []);
  const pos = usePopup(open, close, root, button, list);

  // выбранный пункт — в видимой части длинного списка
  useEffect(() => {
    if (!open || !pos) return;
    list.current?.querySelector<HTMLElement>('[aria-selected="true"]')?.scrollIntoView?.({ block: 'nearest' });
  }, [open, pos]);

  const style = (color?: string): CSSProperties | undefined => (color ? { color } : undefined);
  return (
    <div ref={root} className={`kit-field kit-select${className ? ` ${className}` : ''}`}>
      <span id={labelId} className="kit-label">{label}</span>
      <button
        ref={button} type="button" className="kit-input kit-select__button" data-testid={testId} disabled={disabled}
        data-open={open ? 'true' : undefined} aria-haspopup="listbox" aria-expanded={open} aria-labelledby={labelId}
        style={style(current?.color)} onClick={() => setOpen((v) => !v)}
      >
        <span className="kit-select__value">{current?.label}</span>
      </button>
      {open && createPortal(
        <ul ref={list} className="kit-select__list" role="listbox" aria-labelledby={labelId}
          style={popupStyle(pos)}>
          {options.map((o) => (
            <li
              key={String(o.value)} role="option" aria-selected={o.value === value} aria-disabled={o.disabled || undefined}
              className="kit-select__item" style={style(o.color)}
              onClick={() => { if (o.disabled) return; setOpen(false); if (o.value !== value) onChange(o.value); }}
            >
              <span>{o.label}</span>
              {o.note && <span className="kit-select__note">{o.note}</span>}
            </li>
          ))}
        </ul>,
        document.body,
      )}
    </div>
  );
}
