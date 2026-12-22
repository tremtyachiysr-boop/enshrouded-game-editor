// Выделение нескольких ячеек (только инвентарь и сундуки), как в Windows:
// щелчок — одна ячейка (и открывает окно предмета, как раньше), Ctrl+щелчок — добавить или убрать ячейку,
// Shift+щелчок — ряд от последней выбранной до этой (Ctrl+Shift — ряд добавляется к выбранному).
// Выбираются только ячейки с предметом, который можно править; пустые и неизвестные — нет.
import { useCallback, useEffect, useMemo, useState } from 'react';

export type Selection = {
  /** Выбранные ячейки по порядку сетки. */
  keys: string[];
  /** Ячейка, от которой считается ряд Shift+щелчка (последняя нажатая без Shift). */
  anchor: string | null;
  /** Выделение набрано с Ctrl или Shift: ячейки помечаются рамкой и галочкой. Обычный щелчок снимает пометку. */
  multi: boolean;
};

export const NO_SELECTION: Selection = { keys: [], anchor: null, multi: false };

export type Mods = { ctrl: boolean; shift: boolean };

/** Новое выделение после щелчка по key. order — все ячейки сетки по порядку, selectable — можно ли выбрать ячейку. */
export function clickSelect(sel: Selection, key: string, mods: Mods, order: readonly string[], selectable: (k: string) => boolean): Selection {
  const sorted = (keys: Iterable<string>) => { const s = new Set(keys); return order.filter((k) => s.has(k)); };
  if (mods.shift) {
    const from = sel.anchor && order.includes(sel.anchor) ? sel.anchor : key;
    const a = order.indexOf(from), b = order.indexOf(key);
    if (b < 0) return sel;
    const range = order.slice(Math.min(a, b), Math.max(a, b) + 1).filter(selectable);
    return { keys: sorted(mods.ctrl ? [...sel.keys, ...range] : range), anchor: from, multi: true };
  }
  if (mods.ctrl) {
    if (!selectable(key)) return sel;
    const has = sel.keys.includes(key);
    return { keys: sorted(has ? sel.keys.filter((k) => k !== key) : [...sel.keys, key]), anchor: key, multi: true };
  }
  return { keys: selectable(key) ? [key] : [], anchor: key, multi: false };
}

export type CellSelect = {
  /** Выбранные ячейки (только те, что ещё можно выбрать). */
  keys: string[];
  /** Ячейка помечена как выбранная. */
  marked: (key: string) => boolean;
  /** Щелчок по ячейке. true — щелчок с Ctrl или Shift (окно предмета не открывать). */
  click: (key: string, mods: Mods) => boolean;
  clear: () => void;
};

/** Выделение ячеек сетки. resetKey меняется — выделение снимается (другой сундук, другой сейв). */
export function useCellSelection(order: readonly string[], selectable: (k: string) => boolean, resetKey: string): CellSelect {
  const [sel, setSel] = useState<Selection>(NO_SELECTION);
  useEffect(() => setSel(NO_SELECTION), [resetKey]);
  const orderKey = order.join(',');
  // ячейка опустела (удаление, перенос, отмена) — из выделения выпадает
  const keys = sel.keys.filter((k) => order.includes(k) && selectable(k));
  const marks = useMemo(() => new Set(sel.multi ? keys : []), [sel.multi, keys.join(','), orderKey]); // eslint-disable-line react-hooks/exhaustive-deps
  const click = (key: string, mods: Mods) => {
    setSel((s) => clickSelect({ ...s, keys: s.keys.filter((k) => order.includes(k) && selectable(k)) }, key, mods, order, selectable));
    return mods.ctrl || mods.shift;
  };
  const clear = useCallback(() => setSel(NO_SELECTION), []);
  return { keys, marked: (k) => marks.has(k), click, clear };
}
