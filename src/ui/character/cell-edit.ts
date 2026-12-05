import type { ItemEntry } from '../../core/save/character-view';
import type { CellDrag } from './cell-drag';
import { hasItem } from './item-view';

/** Правка ячеек инвентаря: клик открывает окно (предмет или выбор), нажатие начинает перенос,
 *  правая кнопка — контекстное меню ячейки (только инвентарь, рюкзак и быстрый доступ; у экипировки нет). */
export type CellEdit = { open: (key: string) => void; drag: CellDrag; label: string; menu?: (key: string, x: number, y: number) => void };

/** Ячейку можно править: пустая или с известным предметом (неизвестные только показываем). */
export const cellEditable = (e: ItemEntry | null): boolean => !hasItem(e) || !e.unknown;

/** Обработчик правой кнопки для ячейки key (или undefined, если меню нет). */
export function cellMenuHandler(edit: CellEdit | undefined, on: boolean | undefined, key: string) {
  const menu = on ? edit?.menu : undefined;
  return menu ? (e: { preventDefault: () => void; clientX: number; clientY: number }) => { e.preventDefault(); menu(key, e.clientX, e.clientY); } : undefined;
}
