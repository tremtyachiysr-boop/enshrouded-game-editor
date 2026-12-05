import { useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';

const GAP = 10;
const EDGE = 8;

/**
 * Подсказка: управляется снаружи (open) либо наведением/фокусом. text — строка или готовая разметка.
 * Пузырь рисуется в document.body с fixed-позицией, чтобы его не обрезали рамки и прокрутка колонок;
 * по краям окна сдвигается внутрь, если сверху не помещается — показывается снизу.
 */
export function Tooltip({ text, children, open, bubbleClassName }: { text: ReactNode; children: ReactNode; open?: boolean; bubbleClassName?: string }) {
  const [hover, setHover] = useState(false);
  const shown = open ?? hover;
  const anchor = useRef<HTMLSpanElement>(null);
  const bubble = useRef<HTMLSpanElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number; below: boolean; arrow: number } | null>(null);

  useLayoutEffect(() => {
    if (!shown) { setPos(null); return; }
    const a = anchor.current?.getBoundingClientRect();
    const b = bubble.current?.getBoundingClientRect();
    if (!a || !b) return;
    const vw = window.innerWidth;
    const center = a.left + a.width / 2;
    const left = Math.min(Math.max(center - b.width / 2, EDGE), Math.max(EDGE, vw - b.width - EDGE));
    const below = a.top - GAP - b.height < EDGE;
    const wanted = below ? a.bottom + GAP : a.top - GAP - b.height;
    // высокая подсказка не должна вылезать за нижний край окна
    const top = Math.max(EDGE, Math.min(wanted, window.innerHeight - b.height - EDGE));
    setPos({ left, top, below, arrow: Math.min(Math.max(center - left, 10), b.width - 10) });
  }, [shown, text]);

  const bubbleEl = shown ? (
    <span
      ref={bubble}
      role="tooltip"
      className={`kit-tooltip__bubble${pos?.below ? ' kit-tooltip__bubble--below' : ''}${bubbleClassName ? ` ${bubbleClassName}` : ''}`}
      style={pos
        ? { left: pos.left, top: pos.top, ['--arrow-x' as string]: `${pos.arrow}px` }
        : { left: 0, top: 0, visibility: 'hidden' }}
    >{text}</span>
  ) : null;

  return (
    <span
      ref={anchor}
      className="kit-tooltip"
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => setHover(false)}
      // нажатие (открывает окно предмета и т. п.) — подсказку прячем
      onPointerDown={() => setHover(false)}
      // фокус — только с клавиатуры (Tab): после закрытия окна фокус возвращается на ячейку, и подсказка «залипала»
      onFocus={(e) => { if ((e.target as HTMLElement).matches?.(':focus-visible')) setHover(true); }}
      onBlur={() => setHover(false)}
    >
      {children}
      {bubbleEl && createPortal(bubbleEl, document.body)}
    </span>
  );
}
