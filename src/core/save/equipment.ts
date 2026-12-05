// Ячейки экипировки (кукла 0–15) и что в них можно надеть. Ключ ячейки — `equipment:<ячейка>`
// (как `main:3` у инвентаря), поле slot записи — ячейка куклы (см. CharacterData._equipDoll).
// Строгий фильтр: тип слота предмета (ItemDef.slot из выгрузки игры) должен совпадать с ячейкой.
import type { Catalog } from '../data/catalog';
import type { ItemDef } from '../data/types';
import type { ItemEntry } from './character-view';
import { backpackCapacity, entryAt, keyOf, type InventoryModel } from './inventory-cells';

/** Тип слота предмета для каждой ячейки куклы. 0–4 — внешний вид (та же броня), 5–9 — броня, 10–11 — кольца. */
export const DOLL_SLOT_TYPE: readonly string[] = [
  'Armour_Head', 'Armour_UpperBody', 'Armour_Arms', 'Armour_LowerBody', 'Armour_Feet',
  'Armour_Head', 'Armour_UpperBody', 'Armour_Arms', 'Armour_LowerBody', 'Armour_Feet',
  'Armour_Ring', 'Armour_Ring', 'Shield', 'HookShot', 'Glider', 'Backpack',
];
export const RING_SLOTS = [10, 11] as const;
export const BACKPACK_SLOT = 15;

/** Ключи всех 16 ячеек экипировки. */
export const EQUIP_KEYS: readonly string[] = DOLL_SLOT_TYPE.map((_, s) => keyOf('equipment', s));

/** Ячейка куклы по ключу `equipment:N`; для других ключей — undefined. */
export function dollSlotOf(key: string): number | undefined {
  const m = /^equipment:(\d+)$/.exec(key);
  const s = m ? Number(m[1]) : NaN;
  return s >= 0 && s < DOLL_SLOT_TYPE.length ? s : undefined;
}

/** Подходит ли предмет ячейке куклы по типу слота (шлем — в голову, кольцо — в кольцо…). */
export const fitsDollSlot = (def: Pick<ItemDef, 'slot'> | undefined, slot: number): boolean =>
  !!def?.slot && def.slot === DOLL_SLOT_TYPE[slot];

/** Ячейки, которые изменились между моделями (по itemId и наличию; правка полей тоже считается). */
function changedSlots(a: ItemEntry[], b: ItemEntry[]): Set<number> {
  const out = new Set<number>();
  for (let s = 0; s < DOLL_SLOT_TYPE.length; s++) {
    const x = a.find((e) => e.slot === s && e.count > 0), y = b.find((e) => e.slot === s && e.count > 0);
    if (x !== y) out.add(s);
  }
  return out;
}

/**
 * Можно ли перейти от `before` к `after` по правилам экипировки. Проверяются только изменившиеся ячейки,
 * чтобы странности исходного сейва не блокировали остальную правку:
 * - предмет подходит ячейке по типу слота;
 * - в двух кольцах не одно и то же кольцо (бонус в игре не складывается);
 * - рюкзак: в новом должно хватать ячеек под всё, что лежит в рюкзаке; снять можно только пустой.
 */
export function equipmentChangeAllowed(before: InventoryModel, after: InventoryModel, cat: Catalog): boolean {
  if (before.equipment === after.equipment) return true;
  const changed = changedSlots(before.equipment, after.equipment);
  for (const s of changed) {
    const e = entryAt(after, keyOf('equipment', s));
    if (!e) continue;
    if (e.unknown || e.count !== 1 || !fitsDollSlot(cat.items.get(e.itemId), s)) return false;
  }
  if (RING_SLOTS.some((s) => changed.has(s))) {
    const [r1, r2] = RING_SLOTS.map((s) => entryAt(after, keyOf('equipment', s)));
    if (r1 && r2 && r1.itemId === r2.itemId) return false;
  }
  if (changed.has(BACKPACK_SLOT)) {
    const bp = entryAt(after, keyOf('equipment', BACKPACK_SLOT));
    const need = extraNeed(after);
    const cap = bp ? backpackCapacity(cat, bp.itemId) ?? 0 : 0;
    if (need > cap) return false;
  }
  return true;
}

/** Сколько ячеек рюкзака занято (до последнего предмета включительно). */
const extraNeed = (model: InventoryModel): number => Math.max(0, ...model.extra.filter((e) => e.count > 0).map((e) => e.slot + 1));

/** Рюкзак удалён или заменён на меньший: вещи в ячейках рюкзака сверх вместимости надетого удаляются
 *  (рюкзака нет — удаляется всё содержимое). Вместимость надетого неизвестна — без изменений. */
export function fitBackpack<M extends InventoryModel>(model: M, cat: Catalog): M {
  const bp = entryAt(model, keyOf('equipment', BACKPACK_SLOT));
  const cap = bp ? backpackCapacity(cat, bp.itemId) : 0;
  if (cap === undefined) return model;
  const keep = model.extra.filter((e) => e.slot < cap);
  return keep.length === model.extra.length ? model : { ...model, extra: keep };
}

/** Фильтр окна выбора для ячейки: только подходящие по слоту; для кольца — не то, что уже в другом кольце.
 *  Рюкзак — любой: при замене на меньший то, что не влезло, удаляется (fitBackpack). */
export function pickFilterFor(model: InventoryModel, slot: number, _cat: Catalog): (def: ItemDef) => boolean {
  const other = (RING_SLOTS as readonly number[]).includes(slot)
    ? entryAt(model, keyOf('equipment', slot === RING_SLOTS[0] ? RING_SLOTS[1] : RING_SLOTS[0]))?.itemId
    : undefined;
  return (def) => fitsDollSlot(def, slot) && def.id !== other;
}
