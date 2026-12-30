// Сундук мира как инвентарь: записи сундука — контейнер `main` модели инвентаря, ячейки `main:0..вместимость-1`.
// Правка — те же чистые функции, что у инвентаря персонажа (core/save/inventory-edit), и те же действия хранилища
// (подмножество Action из document-store). Запись в мир — содержимое сундука целиком (WorldEdit 'chest').
import type { Catalog } from '../../core/data/catalog';
import { entryFromItem, itemFromEntry, type ItemEntry } from '../../core/save/character-view';
import { entryAt, keyOf, type InventoryModel } from '../../core/save/inventory-cells';
import {
  addAt, addMany, applyMany, duplicateAt, duplicateMaxAt, moveItem, refill, removeAt, repair, sameEntry, setCount, setFields,
} from '../../core/save/inventory-edit';
import { newEntry } from '../../core/save/new-entry';
import type { Action } from '../state/document-store';
import type { WorldChest, WorldEdit } from './world-api';

/** Действия ячеек, которые есть у сундука (без экипировки и «Снять»/«Заменить»). */
export type ChestAction = Extract<Action, {
  type: 'itemEdit' | 'itemRemove' | 'itemRepair' | 'itemRefill' | 'itemDuplicate' | 'itemDuplicateMax' | 'itemAdd' | 'itemMove' | 'itemAddMany' | 'itemPaste' | 'itemMany';
}>;

/** Ключи ячеек сундука по порядку. */
export const chestKeys = (capacity: number): string[] => Array.from({ length: capacity }, (_, i) => keyOf('main', i));

/** Записи сундука из файла. */
export const chestEntries = (c: WorldChest, cat: Catalog): ItemEntry[] => c.items.map((i) => entryFromItem(i.item, cat));

export const chestModel = (entries: ItemEntry[]): InventoryModel => ({ equipment: [], main: entries, extra: [] });

/**
 * Действие над сундуком. `level` — уровень новых предметов (как у персонажа: уровень персонажа слота).
 * Отказанное действие возвращает тот же список (===).
 */
export function applyChestAction(entries: ItemEntry[], capacity: number, a: ChestAction, cat: Catalog, level?: number): ItemEntry[] {
  const inv = chestModel(entries);
  const keys = chestKeys(capacity);
  const cells = new Set(keys);
  const next = ((): InventoryModel => {
    switch (a.type) {
      case 'itemEdit': {
        let m = inv;
        if (a.count !== undefined) m = setCount(m, a.key, a.count, cat);
        if (a.patch) m = setFields(m, a.key, a.patch, cat);
        return m;
      }
      case 'itemRemove': return removeAt(inv, a.key);
      case 'itemRepair': return repair(inv, a.key);
      case 'itemRefill': return refill(inv, a.key, cat);
      case 'itemDuplicate': return duplicateAt(inv, a.key, keys);
      case 'itemDuplicateMax': return duplicateMaxAt(inv, a.key, keys, cat);
      case 'itemMove': return moveItem(inv, a.from, a.to, cat, cells);
      case 'itemMany': return applyMany(inv, a.keys.filter((k) => cells.has(k)), a.op, keys, cat);
      case 'itemPaste': return addAt(inv, a.key, { ...a.entry, gem: a.entry.gem && new Uint8Array(a.entry.gem) }, cat, cells);
      case 'itemAdd':
        if (!cat.items.has(a.itemId)) return inv;
        return addAt(inv, a.key, newEntry(a.itemId, 0, a.count, level, cat, a.rarity), cat, cells);
      case 'itemAddMany': {
        const made = a.items.filter((x) => cat.items.has(x.itemId))
          .map((x) => newEntry(x.itemId, 0, a.full ? cat.items.get(x.itemId)!.maxStack || 1 : 1, level, cat, x.rarity));
        // start — сначала эта ячейка, дальше свободные по порядку
        const order = a.start && cells.has(a.start) ? [a.start, ...keys.filter((k) => k !== a.start)] : keys;
        return addMany(inv, made, cat, order).model;
      }
    }
  })();
  return next === inv ? entries : next.main;
}

/**
 * «Максимальный стак» для всего сундука: каждый складываемый предмет (максимум стопки больше 1) — до максимума.
 * Пустые записи (количество 0) и предметы, которых нет в каталоге, не трогаем. Менять нечего — тот же список (===).
 */
export function maxAllStacks(entries: ItemEntry[], cat: Catalog): ItemEntry[] {
  let changed = false;
  const next = entries.map((e) => {
    const max = cat.items.get(e.itemId)?.maxStack ?? 1;
    if (e.count <= 0 || max <= 1 || e.count >= max) return e;
    changed = true;
    return { ...e, count: max };
  });
  return changed ? next : entries;
}

/** Свободных ячеек в сундуке. */
export const freeCells = (entries: ItemEntry[], capacity: number): number =>
  chestKeys(capacity).filter((k) => !entryAt(chestModel(entries), k)).length;

/** Те же записи (все поля, по порядку ячеек). */
export const sameEntries = (a: ItemEntry[], b: ItemEntry[]): boolean => a.length === b.length && a.every((e, i) => sameEntry(e, b[i]));

/** Правленые сундуки: адрес сундука -> новые записи. */
export type Drafts = Record<number, ItemEntry[]>;

/** Улучшенные и зачарованные сундуки: адрес сундука -> зачарован ли и сколько шагов цепочки пройдено. */
export type Upgrades = Record<number, { enchanted?: boolean; steps: number }>;

type Kind = { prefab: number; capacity: number };

/** Цепочка улучшений сундука с учётом зачарования и её начало (вид после зачарования или исходный). */
function chainOf(c: WorldChest, ups: Upgrades): { base: Kind; chain: Kind[] } {
  if (ups[c.at]?.enchanted && c.enchant) return { base: c.enchant, chain: c.enchant.upgrades };
  return { base: c, chain: c.upgrades };
}

/** Вид и вместимость сундука с учётом зачарования и улучшения. */
export function chestNow(c: WorldChest, ups: Upgrades): Kind {
  const { base, chain } = chainOf(c, ups);
  const steps = Math.min(ups[c.at]?.steps ?? 0, chain.length);
  return steps > 0 ? chain[steps - 1] : { prefab: base.prefab, capacity: base.capacity };
}

/** Следующий шаг улучшения; null — дальше некуда. */
export const nextUpgrade = (c: WorldChest, ups: Upgrades): Kind | null => chainOf(c, ups).chain[ups[c.at]?.steps ?? 0] ?? null;

/** Можно ли зачаровать сундук сейчас (ещё не зачарован в черновике). */
export const canEnchant = (c: WorldChest, ups: Upgrades): boolean => !!c.enchant && !ups[c.at]?.enchanted;

/** Зачаровать в черновике; размер, уже набранный улучшением, сохраняется (цепочки Box и Magic совпадают по размерам). */
export const enchantIn = (ups: Upgrades, c: WorldChest): Upgrades =>
  (c.enchant ? { ...ups, [c.at]: { enchanted: true, steps: ups[c.at]?.steps ?? 0 } } : ups);

/** Ещё один шаг улучшения. */
export const upgradeIn = (ups: Upgrades, c: WorldChest): Upgrades =>
  ({ ...ups, [c.at]: { enchanted: ups[c.at]?.enchanted, steps: (ups[c.at]?.steps ?? 0) + 1 } });

/** Запись сундука для ядра: поля модели предмета без признака вида. */
const recordOf = (e: ItemEntry) => {
  const { kind: _kind, ...rec } = itemFromEntry(e, e.slot);
  return rec;
};

/**
 * Список правок для общей записи (save_write_slot): сундуки по порядку (улучшение, затем содержимое целиком), затем имя
 * (если изменилось).
 */
export function editsOf(
  chests: WorldChest[], drafts: Drafts, cat: Catalog, name: string | null, oldName: string | null, ups: Upgrades = {},
): WorldEdit[] {
  const out: WorldEdit[] = [];
  for (const c of chests) {
    const now = chestNow(c, ups);
    if (now.prefab !== c.prefab) out.push({ kind: 'upgrade', chest: c.at, prefab: c.prefab, to: now.prefab });
    const draft = drafts[c.at];
    if (!draft || sameEntries(draft, chestEntries(c, cat))) continue;
    out.push({ kind: 'chest', chest: c.at, prefab: c.prefab, before: c.items.map((i) => i.item), after: draft.map(recordOf) });
  }
  if (name !== null && name !== oldName) out.push({ kind: 'rename', name });
  return out;
}
