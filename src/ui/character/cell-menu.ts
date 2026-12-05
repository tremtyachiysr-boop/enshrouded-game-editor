// Меню правой кнопки у ячейки предметов: одно для инвентаря персонажа и сундуков мира.
// Что можно сделать, решает хранилище вызывающего (can*), действия — его же (on*).
import type { Catalog } from '../../core/data/catalog';
import type { ItemEntry } from '../../core/save/character-view';
import { t, type Lang } from '../../i18n';
import type { MenuItem } from '../kit';
import { hasItem } from './item-view';

export type CellMenuOps = {
  onAdd: () => void;
  onAddMany: () => void;
  /** Вставка из буфера в пустую ячейку; canPaste — буфер есть и хранилище примет запись. */
  canPaste: boolean;
  onPaste: () => void;
  onCopy: (entry: ItemEntry) => void;
  /** Копия полной стопкой в первую свободную ячейку того же контейнера; места нет — пункт неактивен. */
  canDuplicate: boolean;
  onDuplicate: () => void;
  onMaxStack: (stack: number) => void;
  onRemove: () => void;
};

/** Внутренний буфер «Копировать»: своя копия записи (гнездо — отдельный массив). */
export const copyEntry = (e: ItemEntry): ItemEntry => ({ ...e, gem: e.gem && new Uint8Array(e.gem) });

/** Пункты меню для ячейки с записью `entry` (null — пустая). */
export function cellMenuItems(entry: ItemEntry | null, cat: Catalog, lang: Lang, ops: CellMenuOps): MenuItem[] {
  if (!hasItem(entry)) {
    return [
      { label: t('inv.menu.add', lang), onSelect: ops.onAdd },
      { label: t('inv.menu.addMany', lang), onSelect: ops.onAddMany },
      { label: t('inv.menu.paste', lang), disabled: !ops.canPaste, onSelect: ops.onPaste },
    ];
  }
  const stack = cat.items.get(entry.itemId)?.maxStack ?? 1;
  return [
    { label: t('inv.menu.copy', lang), onSelect: () => ops.onCopy(copyEntry(entry)) },
    // на занятую ячейку вставка пока не делается (поведение не решено)
    { label: t('inv.menu.paste', lang), disabled: true, onSelect: () => {} },
    { label: t('inv.menu.duplicate', lang), disabled: !ops.canDuplicate, onSelect: ops.onDuplicate },
    { label: t('inv.menu.maxStack', lang), disabled: stack <= 1 || entry.count >= stack, onSelect: () => ops.onMaxStack(stack) },
    { label: t('inv.menu.remove', lang), danger: true, onSelect: ops.onRemove },
  ];
}
