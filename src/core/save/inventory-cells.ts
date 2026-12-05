// Ячейки персонажа: ключи вида `main:5`, раскладка сетки инвентаря и чистая замена содержимого ячеек.
import type { Catalog } from '../data/catalog';
import capacities from '../../data/backpack-capacities.json';
import type { ItemEntry } from './character-view';

export type InventoryModel = {
  equipment: ItemEntry[]; main: ItemEntry[]; extra: ItemEntry[];
  /** В сейве нет контейнера рюкзака (CharacterData._noBag): ячеек рюкзака нет, хоть рюкзак и надет. */
  _noBag?: boolean;
};
/** Контейнеры ячеек: основной инвентарь, рюкзак (второй контейнер) и экипировка (ячейки куклы, см. equipment.ts). */
export type Container = 'main' | 'extra' | 'equipment';
export type SlotChange = [key: string, entry: ItemEntry | null];

/** Первая часть ключа — контейнер: слот 0 рюкзака и слот 0 инвентаря — разные ячейки. */
export const keyOf = (container: Container, slot: number): string => `${container}:${slot}`;

const splitKey = (key: string): [Container, number] => {
  const at = key.indexOf(':');
  return [key.slice(0, at) as Container, Number(key.slice(at + 1))];
};

/** Сколько ячеек нужно, чтобы вместить все записи списка. */
const spanOf = (list: ItemEntry[]): number => list.reduce((m, e) => (e.slot >= m ? e.slot + 1 : m), 0);

const MAIN_MIN = 40;
/** Основной инвентарь: ячейки 16..31 — панель быстрого доступа, остальные — сама сумка. */
const QUICK_FROM = 16;
const QUICK_TO = 32;

/**
 * Раскладка ячеек. `slotOf` — тип слота предмета ('Backpack' у рюкзака), `capacityOf` — вместимость рюкзака по его предмету.
 * `bag` — сумка и рюкзак, `all` — то же плюс панель быстрого доступа.
 */
export function inventoryLayout(
  model: InventoryModel,
  slotOf: (itemId: number) => string | undefined,
  capacityOf: (itemId: number) => number | undefined,
): { bag: string[]; all: string[] } {
  // рюкзак надет не в фиксированную ячейку, поэтому ищем его по типу слота предмета
  const pack = model.equipment.find((e) => e.count > 0 && slotOf(e.itemId) === 'Backpack');
  const mainSize = Math.max(MAIN_MIN, spanOf(model.main));
  const extraSize = Math.max((!model._noBag && pack && capacityOf(pack.itemId)) || 0, spanOf(model.extra));
  const keys = (container: Container, n: number) => Array.from({ length: n }, (_, i) => keyOf(container, i));
  const main = keys('main', mainSize);
  const quick = main.slice(QUICK_FROM, QUICK_TO);
  const bag = [...main.slice(0, QUICK_FROM), ...main.slice(QUICK_TO), ...keys('extra', extraSize)];
  return { bag, all: [...bag, ...quick] };
}

/** Запись в ячейке; пустая ячейка и запись с нулевым количеством — null. */
export function entryAt(model: InventoryModel, key: string | null | undefined): ItemEntry | null {
  if (key == null) return null;
  const [container, slot] = splitKey(key);
  return model[container].find((e) => e.slot === slot && e.count > 0) ?? null;
}

/**
 * Новое содержимое ячеек: запись `null` освобождает ячейку, иначе кладёт запись в неё (прежнее содержимое заменяется).
 * Меняются только затронутые контейнеры, остальные списки остаются теми же объектами; затронутые упорядочены по ячейке.
 */
export function replaceSlots<M extends InventoryModel>(model: M, changes: SlotChange[]): M {
  const next: M = { ...model };
  const touched = new Set<Container>();
  for (const [key, entry] of changes) {
    const [container, slot] = splitKey(key);
    const rest = next[container].filter((e) => e.slot !== slot);
    next[container] = entry ? [...rest, { ...entry, slot }] : rest;
    touched.add(container);
  }
  for (const container of touched) next[container] = [...next[container]].sort((a, b) => a.slot - b.slot);
  return next;
}

/** Вместимость рюкзака по имени предмета в данных игры (данные-игры/backpack-capacities.json). */
export function backpackCapacity(cat: Catalog, itemId: number): number | undefined {
  const name = cat.items.get(itemId)?.debugName;
  return name ? (capacities as Record<string, number>)[name] : undefined;
}

/** Раскладка по каталогу. */
export const layoutOf = (model: InventoryModel, cat: Catalog): { bag: string[]; all: string[] } =>
  inventoryLayout(model, (id) => cat.items.get(id)?.slot, (id) => backpackCapacity(cat, id));
