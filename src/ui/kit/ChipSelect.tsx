import { useCallback, useId, useRef, useState, type MouseEvent as ReactMouseEvent, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { popupStyle, usePopup } from './popup';

export type ChipOption = { value: number; label: ReactNode; text: string; color?: string };

/**
 * Выпадающий список с переключателями (решение пользователя 30.12: «ярлики переключатели все в выпающем находятся»,
 * «все списком, один под одним»). Кнопка — как у Select, на ней включённые пункты через запятую или `allLabel`, если
 * ничего не включено (ничего = все). В раскрытом списке пункты один под другим; щелчок включает и выключает пункт
 * (галочка), список остаётся открытым; правый щелчок оставляет только этот пункт. Закрывается щелчком мимо, Esc, прокруткой снаружи (popup.ts).
 */
export function ChipSelect({ label, allLabel, options, value, onChange, testId, className }: {
  label: string;
  /** Надпись на кнопке, когда ничего не включено. */
  allLabel: string;
  options: ChipOption[];
  value: readonly number[];
  onChange: (next: number[]) => void;
  testId?: string;
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const labelId = useId();
  const close = useCallback(() => setOpen(false), []);
  const pos = usePopup(open, close, root, button, panel);

  const on = options.filter((o) => value.includes(o.value));
  const summary = on.length ? on.map((o) => o.text).join(', ') : allLabel;
  const toggle = (v: number) => onChange(value.includes(v) ? value.filter((x) => x !== v) : [...value, v].sort((a, b) => a - b));
  const only = (e: ReactMouseEvent, v: number) => { e.preventDefault(); onChange([v]); };

  return (
    <div ref={root} className={`kit-field kit-select${className ? ` ${className}` : ''}`}>
      <span id={labelId} className="kit-label">{label}</span>
      <button
        ref={button} type="button" className="kit-input kit-select__button" data-testid={testId}
        data-open={open ? 'true' : undefined} aria-haspopup="true" aria-expanded={open} aria-labelledby={labelId}
        style={on.length === 1 && on[0]!.color ? { color: on[0]!.color } : undefined} onClick={() => setOpen((v) => !v)}
      >
        <span className="kit-select__value" title={summary}>{summary}</span>
      </button>
      {open && createPortal(
        <div ref={panel} className="kit-select__list kit-chip-select" role="group" aria-labelledby={labelId} style={popupStyle(pos)}>
          {options.map((o) => (
            <button
              key={o.value} type="button" className="kit-select__item kit-chip-select__item" data-value={o.value}
              style={o.color ? { color: o.color } : undefined}
              aria-pressed={value.includes(o.value)} onClick={() => toggle(o.value)} onContextMenu={(e) => only(e, o.value)}
            >
              <span>{o.label}</span>
            </button>
          ))}
        </div>,
        document.body,
      )}
    </div>
  );
}
