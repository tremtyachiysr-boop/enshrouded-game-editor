// Перетаскивание предметов между ячейками (pointer events, без зависимостей). HTML5 drag&drop не годится:
// в Tauri на Windows окно по умолчанию перехватывает перетаскивание (dragDropEnabled), и событий drop нет.
// Нажатие на ячейку с предметом запоминается; сдвиг дальше порога включает режим переноса: за курсором
// идёт «призрак» иконки, ячейка под ним подсвечивается. Отпускание над ячейкой вызывает onMove(from, to).
// Обычный клик (без сдвига) проходит как раньше.
import { useCallback, useEffect, useRef, useState, type PointerEvent as ReactPointerEvent, type ReactNode } from 'react';

const THRESHOLD = 5;
const INVENTORY_CELL = /^(main|extra|equipment):\d+$/;

export type CellDrag = {
  /** Ключ ячейки-источника, пока идёт перенос. */
  dragging: string | null;
  start: (key: string, e: ReactPointerEvent<HTMLElement>) => void;
  /** «Призрак» под курсором: вставить в разметку один раз. */
  ghost: ReactNode;
};

/** Ячейка инвентаря или экипировки под точкой экрана (или null). */
function cellAt(x: number, y: number): HTMLElement | null {
  const el = typeof document.elementFromPoint === 'function' ? document.elementFromPoint(x, y) : null;
  const cell = el?.closest<HTMLElement>('[data-cell]') ?? null;
  return cell && INVENTORY_CELL.test(cell.dataset.cell ?? '') ? cell : null;
}

/** canDrop(from, to) — примет ли ячейка to предмет из from (для экипировки зависит от предмета: слот, кольца, рюкзак). */
export function useCellDrag(onMove: (from: string, to: string) => void, canDrag: (key: string) => boolean, canDrop: (from: string, to: string) => boolean): CellDrag {
  const [dragging, setDragging] = useState<string | null>(null);
  const [pos, setPos] = useState<{ x: number; y: number; src: string | null } | null>(null);
  const cb = useRef({ onMove, canDrag, canDrop });
  cb.current = { onMove, canDrag, canDrop };
  const cleanup = useRef<(() => void) | null>(null);
  useEffect(() => () => cleanup.current?.(), []);

  const start = useCallback((key: string, e: ReactPointerEvent<HTMLElement>) => {
    if (e.button !== 0 || !cb.current.canDrag(key)) return;
    cleanup.current?.();
    const x0 = e.clientX, y0 = e.clientY;
    const icon = (e.currentTarget.querySelector('.item-slot__icon') as HTMLImageElement | null)?.src ?? null;
    let active = false;
    let hover: HTMLElement | null = null;
    const mark = (el: HTMLElement | null) => {
      if (hover === el) return;
      hover?.removeAttribute('data-drop');
      hover = el;
      if (el) el.dataset.drop = el.dataset.cell === key || !cb.current.canDrop(key, el.dataset.cell!) ? 'no' : 'ok';
    };
    const move = (ev: PointerEvent) => {
      if (!active) {
        if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < THRESHOLD) return;
        active = true;
        setDragging(key);
      }
      setPos({ x: ev.clientX, y: ev.clientY, src: icon });
      mark(cellAt(ev.clientX, ev.clientY));
    };
    const stop = () => {
      document.removeEventListener('pointermove', move);
      document.removeEventListener('pointerup', up);
      document.removeEventListener('pointercancel', cancel);
      mark(null);
      setDragging(null);
      setPos(null);
      cleanup.current = null;
    };
    const up = (ev: PointerEvent) => {
      const target = active ? cellAt(ev.clientX, ev.clientY)?.dataset.cell : undefined;
      stop();
      if (!active) return;
      // после переноса браузер шлёт click — гасим, чтобы не открылось окно предмета
      const swallow = (c: MouseEvent) => { c.stopPropagation(); c.preventDefault(); };
      window.addEventListener('click', swallow, { capture: true, once: true });
      setTimeout(() => window.removeEventListener('click', swallow, true), 0);
      if (target && target !== key && cb.current.canDrop(key, target)) cb.current.onMove(key, target);
    };
    const cancel = () => stop();
    document.addEventListener('pointermove', move);
    document.addEventListener('pointerup', up);
    document.addEventListener('pointercancel', cancel);
    cleanup.current = stop;
  }, []);

  const ghost = pos && (
    <div className="drag-ghost" aria-hidden style={{ left: pos.x, top: pos.y }}>
      {pos.src && <img src={pos.src} alt="" draggable={false} />}
    </div>
  );
  return { dragging, start, ghost };
}
