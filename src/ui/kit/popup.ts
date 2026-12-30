import { useEffect, useLayoutEffect, useState, type RefObject } from 'react';

const GAP = 4, EDGE = 8, MAX = 320;

export type PopupPos = { left: number; top: number; width: number; maxHeight: number };

/**
 * Общая часть выпадающих деталей набора (Select, ChipSelect): панель рисуется в document.body с fixed-позицией
 * под кнопкой (сверху — если снизу не помещается), чтобы рамка окна её не сдвигала и не обрезала.
 * Пока панель открыта, она следует за кнопкой, если та сдвинулась. Закрывается щелчком мимо, прокруткой снаружи,
 * Esc (гасится здесь: окно вокруг остаётся открытым), сменой размера и потерей фокуса окна.
 */
export function usePopup(
  open: boolean, close: () => void,
  root: RefObject<HTMLElement | null>, button: RefObject<HTMLElement | null>, panel: RefObject<HTMLElement | null>,
): PopupPos | null {
  const [pos, setPos] = useState<PopupPos | null>(null);

  useLayoutEffect(() => {
    if (!open) { setPos(null); return; }
    const place = () => {
      const b = button.current, p = panel.current;
      if (!b || !p) return;
      const r = b.getBoundingClientRect(), vh = window.innerHeight;
      const below = vh - r.bottom - GAP - EDGE, above = r.top - GAP - EDGE;
      const h = Math.min(p.scrollHeight, MAX);
      const down = h <= below || below >= above;
      const maxHeight = Math.max(120, Math.min(MAX, down ? below : above));
      const next = { left: r.left, width: r.width, maxHeight, top: down ? r.bottom + GAP : r.top - GAP - Math.min(h, maxHeight) };
      setPos((cur) => (cur && cur.left === next.left && cur.top === next.top && cur.width === next.width && cur.maxHeight === next.maxHeight ? cur : next));
    };
    place();
    // кнопка может сдвинуться, пока список открыт (окно вокруг поменяло высоту, сменилось содержимое списка):
    // место проверяется каждый кадр, и список остаётся прижат к своей кнопке
    let frame = requestAnimationFrame(function follow() { place(); frame = requestAnimationFrame(follow); });
    return () => cancelAnimationFrame(frame);
  }, [open, button, panel]);

  useEffect(() => {
    if (!open) return;
    const inside = (t: EventTarget | null) => t instanceof Node && (!!root.current?.contains(t) || !!panel.current?.contains(t));
    const down = (e: PointerEvent) => { if (!inside(e.target)) close(); };
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(); } };
    const scroll = (e: Event) => { if (!(e.target instanceof Node && panel.current?.contains(e.target))) close(); };
    document.addEventListener('pointerdown', down, true);
    document.addEventListener('keydown', key, true);
    document.addEventListener('scroll', scroll, true);
    window.addEventListener('resize', close);
    window.addEventListener('blur', close);
    return () => {
      document.removeEventListener('pointerdown', down, true);
      document.removeEventListener('keydown', key, true);
      document.removeEventListener('scroll', scroll, true);
      window.removeEventListener('resize', close);
      window.removeEventListener('blur', close);
    };
  }, [open, close, root, panel]);

  return pos;
}

/** Стиль панели: до расчёта места — невидима (размер уже есть, место ещё нет). */
export const popupStyle = (pos: PopupPos | null) =>
  pos ? { left: pos.left, top: pos.top, minWidth: pos.width, maxHeight: pos.maxHeight } : { visibility: 'hidden' as const };
