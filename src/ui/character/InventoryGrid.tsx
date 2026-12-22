// Инвентарь — одна сетка, как в игре: 24 ячейки основного контейнера вне быстрого доступа,
// а надетый рюкзак (слот экипировки 15) добавляет к ней свои ячейки (контейнер extra).
import type { Catalog } from '../../core/data/catalog';
import type { CharacterData } from '../../core/save/character-view';
import { entryAt, inventoryLayout } from '../../core/save/inventory-cells';
import { t, type Lang } from '../../i18n';
import type { ReactNode } from 'react';
import type { CellEdit } from './cell-edit';
import type { CellSelect } from './cell-select';
import { SlotGrid } from './SlotGrid';
import { backpackCapacity } from './item-view';

export function InventoryGrid({ character, cat, lang, size, edit, select, bar }: {
  character: Pick<CharacterData, 'equipment' | 'main' | 'extra' | '_noBag'>; cat: Catalog; lang: Lang; size?: number; edit?: CellEdit;
  /** Выделение нескольких ячеек и строка действий над ним. */
  select?: CellSelect; bar?: ReactNode;
}) {
  // Ячеек рюкзака — по вместимости надетого рюкзака (backpack-capacities из выгрузки игры), не меньше занятых в сейве
  const { bag } = inventoryLayout(character, (id) => cat.items.get(id)?.slot, (id) => backpackCapacity(cat, id));
  // Рюкзак надет, а в сейве его контейнера ещё нет (персонаж не надевал рюкзак в игре) — ячеек рюкзака нет, объясняем.
  const noBag = !!character._noBag && character.equipment.some((e) => e.count > 0 && cat.items.get(e.itemId)?.slot === 'Backpack');
  return (
    <>
    <SlotGrid
      title={t('inventory.title', lang)} keys={bag} entryOf={(k) => entryAt(character, k)} cat={cat} lang={lang} size={size}
      edit={edit} select={select} bar={bar} testId="bag" fromOf={(k) => (k.startsWith('extra:') ? 'backpack' : undefined)}
    />
    {noBag && <p className="inv__note" role="note" data-testid="no-bag">{t('inventory.noBag', lang)}</p>}
    </>
  );
}
