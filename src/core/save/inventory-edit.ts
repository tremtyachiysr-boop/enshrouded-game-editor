// Правка инвентаря (main + extra) и экипировки (`equipment:N`): чистые функции над InventoryModel.
// Правила надевания (слот, кольца, рюкзак) проверяет equipmentChangeAllowed (equipment.ts) — хранилище зовёт его после каждой операции.
// Любая отказанная операция возвращает ту же модель (===). Неизвестные предметы (unknown) нельзя
// двигать, править, удалять и заменять; в рюкзак кладём только в ячейки раскладки (cells).
import type { Catalog } from '../data/catalog';
import { ARMOR_SLOTS } from '../data/types';
import { flagsOf, type ItemEntry } from './character-view';
import { entryAt, replaceSlots, type InventoryModel } from './inventory-cells';
import {
  allowedRarities, durabilityMaxOf, hasGemSlot, hasPerkAt, instanceRarity, levelBounds, perkCount, baseBounds } from '../rules/item-rarity';
import { clampInt } from './new-entry';

/**
 * Правка полей записи; применяются только поля, которые у записи уже есть (кроме блока улучшений и гнезда при смене редкости).
 * level — итоговый уровень (база + улучшения): база зажимается в [minLevel..maxLevel] предмета, пишется база + улучшения.
 */
export type ItemPatch = {
  /** Редкость экземпляра, индекс 0 Common … 4 Legendary; только допустимая для предмета (см. rarityOptions). */
  rarity?: number;
  level?: number;
  durability?: number;
  /** Жидкость во фляге/лейке/шланге: 0..liquidMax. */
  liquid?: number;
  upgradesApplied?: number;
  /** Самоцвет в гнезде: id и уровень; null — гнездо пустое. */
  gem?: { itemId: number; level: number } | null;
  /** Краска брони (и вещей внешнего вида): id предмета палитры; null — без краски. */
  color?: number | null;
};

/**
 * Красить можно броню пяти слотов (голова, тело, руки, ноги, ступни) — и обычную, и вещи внешнего вида (Vanity_*):
 * в слоты внешнего вида кладут и обычную броню. Только если игра разрешает (paint: своя раскраска
 * itemColorCombinationSetup и нет флага IsNonTintable), иначе она пишет «Этот предмет нельзя окрасить». Кольца, оружие и прочее не красим.
 */
export const isPaintable = (def: { category: string; slot?: string; paint?: 1 } | undefined): boolean =>
  !!def && def.category === 'Equipment' && !!def.paint && (ARMOR_SLOTS as readonly (string | undefined)[]).includes(def.slot);

export const isEditable = (e: ItemEntry | null): e is ItemEntry => !!e && e.count > 0 && !e.unknown;

/** 5 байт гнезда: u32 id (LE) + u8 уровень. */
export function encodeGem(itemId: number, level: number): Uint8Array {
  const g = new Uint8Array(5);
  new DataView(g.buffer).setUint32(0, itemId >>> 0, true);
  g[4] = level & 0xff;
  return g;
}

export function setCount<M extends InventoryModel>(model: M, key: string, count: number, cat: Catalog): M {
  const e = entryAt(model, key);
  if (!isEditable(e)) return model;
  const stack = cat.items.get(e.itemId)?.maxStack ?? 1;
  if (stack <= 1) return model;
  const next = clampInt(count, 1, stack);
  return next === e.count ? model : replaceSlots(model, [[key, { ...e, count: next }]]);
}

/** Кнопки редкости окна «Предмет»: enabled — можно выбрать, selected — текущая редкость экземпляра. */
export function rarityOptions(e: ItemEntry, cat: Catalog): { rarity: number; enabled: boolean; selected: boolean }[] {
  const def = cat.items.get(e.itemId);
  const cur = instanceRarity(def, e.upgradesMax);
  return [0, 1, 2, 3, 4].map((rarity) => ({
    rarity, selected: rarity === cur,
    enabled: !!def?.tpl && !e.unknown && (rarity === cur || (allowedRarities(def).includes(rarity) && (e.upgradesMax !== undefined || hasPerkAt(def, rarity)))),
  }));
}

/** Сколько улучшений можно поставить: не больше редкости и числа перков (значение из сейва выше этого сохраняется). */
export const upgradesCap = (e: ItemEntry, cat: Catalog): number => {
  const def = cat.items.get(e.itemId);
  return Math.max(Math.min(e.upgradesMax ?? 0, def ? perkCount(def) : 0), e.upgradesApplied ?? 0);
};

export function setFields<M extends InventoryModel>(model: M, key: string, patch: ItemPatch, cat: Catalog): M {
  const e = entryAt(model, key);
  const def = e && cat.items.get(e.itemId);
  if (!isEditable(e) || !def) return model;
  const n: ItemEntry = { ...e };
  const rarity0 = instanceRarity(def, e.upgradesMax);
  const base0 = e.level !== undefined ? e.level - (e.upgradesApplied ?? 0) : undefined; // базовый уровень
  let base = base0;

  if (patch.rarity !== undefined && rarityOptions(e, cat).find((o) => o.rarity === patch.rarity)?.enabled) {
    n.upgradesMax = patch.rarity + 1;
    n.upgradesApplied = Math.min(e.upgradesApplied ?? 0, n.upgradesMax, perkCount(def));
    if (hasGemSlot(def, patch.rarity) && n.gem === undefined) n.gem = new Uint8Array(5);
    n.flags = flagsOf(n);
  }
  if (patch.upgradesApplied !== undefined && n.upgradesApplied !== undefined) {
    n.upgradesApplied = clampInt(patch.upgradesApplied, 0, Math.max(Math.min(n.upgradesMax ?? 0, perkCount(def)), e.upgradesApplied ?? 0));
  }
  if (patch.level !== undefined && base !== undefined) {
    const r = baseBounds(def, n.upgradesMax);
    base = r ? clampInt(patch.level - (n.upgradesApplied ?? 0), r.min, r.max) : Math.max(0, Math.floor(patch.level - (n.upgradesApplied ?? 0)));
  } else if (base !== undefined && n.upgradesMax !== e.upgradesMax) {
    // редкость выросла: база + редкость не выше 55 (иначе игра сама опустит уровень)
    const r = baseBounds(def, n.upgradesMax);
    if (r) base = clampInt(base, r.min, r.max);
  }
  if (base !== undefined) n.level = base + (n.upgradesApplied ?? 0);

  // уровень или редкость изменились: прочность пересчитывается, доля сохраняется
  const rarity1 = instanceRarity(def, n.upgradesMax);
  if (def.tpl === 'dur' && e.durabilityMax !== undefined && (n.level !== e.level || rarity1 !== rarity0)) {
    const max = durabilityMaxOf(def, n.level, rarity1);
    const share = e.durabilityMax > 0 ? (e.durability ?? e.durabilityMax) / e.durabilityMax : 1;
    n.durabilityMax = max;
    if (e.durability !== undefined) n.durability = Math.min(max, Math.round(max * share));
  }
  if (patch.durability !== undefined && n.durability !== undefined) n.durability = clampInt(patch.durability, 0, n.durabilityMax ?? n.durability);
  if (patch.liquid !== undefined && n.liquid !== undefined) {
    n.liquid = clampInt(patch.liquid, 0, Math.max(n.liquidMax ?? def.liquidMax ?? 0, n.liquid));
  }
  if (patch.gem !== undefined && n.gem !== undefined) {
    const gd = patch.gem && cat.items.get(patch.gem.itemId);
    if (patch.gem === null || !gd || gd.category !== 'WeaponGem') n.gem = new Uint8Array(5);
    else { const r = levelBounds(gd); n.gem = encodeGem(patch.gem.itemId, r ? clampInt(patch.gem.level, r.min, r.max) : clampInt(patch.gem.level, 1, 105)); }
  }
  if (patch.color !== undefined && (isPaintable(def) || e.color !== undefined)) {
    const pd = patch.color !== null ? cat.items.get(patch.color) : undefined;
    if (patch.color === null) delete n.color;
    else if (pd?.category === 'ColorPalette' && isPaintable(def)) n.color = patch.color;
    n.flags = flagsOf(n);
  }
  return sameEntry(e, n) ? model : replaceSlots(model, [[key, n]]);
}

/** «Починить»: прочность = максимум. */
export function repair<M extends InventoryModel>(model: M, key: string): M {
  const e = entryAt(model, key);
  if (!isEditable(e) || e.durability === undefined || e.durabilityMax === undefined || e.durability === e.durabilityMax) return model;
  return replaceSlots(model, [[key, { ...e, durability: e.durabilityMax }]]);
}

/** «Наполнить»: жидкость = максимум (из записи, иначе из каталога). */
export function refill<M extends InventoryModel>(model: M, key: string, cat: Catalog): M {
  const e = entryAt(model, key);
  if (!isEditable(e) || e.liquid === undefined) return model;
  const max = e.liquidMax ?? cat.items.get(e.itemId)?.liquidMax;
  if (!max || e.liquid === max) return model;
  return replaceSlots(model, [[key, { ...e, liquid: max, liquidMax: max }]]);
}

/** «Дублировать»: копия в первую свободную ячейку того же контейнера (инвентарь/рюкзак) из cells, а если там места нет —
 *  в первую свободную из остальных cells (инвентарь полон — в рюкзак, и наоборот); нет места нигде — без изменений. */
export function duplicateAt<M extends InventoryModel>(model: M, key: string, cells: Iterable<string>): M {
  const e = entryAt(model, key);
  if (!isEditable(e)) return model;
  const prefix = `${key.split(':')[0]}:`;
  const free = [...cells].filter((c) => !entryAt(model, c));
  const c = free.find((x) => x.startsWith(prefix)) ?? free[0];
  if (!c) return model;
  return replaceSlots(model, [[c, { ...e, gem: e.gem && new Uint8Array(e.gem) }]]);
}

/** «Дублировать» из меню: копия (duplicateAt) с максимальным стаком из каталога; нестакаемые — точная копия; нет места — без изменений. */
export function duplicateMaxAt<M extends InventoryModel>(model: M, key: string, cells: Iterable<string>, cat: Catalog): M {
  const list = [...cells];
  const next = duplicateAt(model, key, list);
  if (next === model) return model;
  const copy = list.find((c) => !entryAt(model, c) && entryAt(next, c));
  const stack = cat.items.get(entryAt(model, key)!.itemId)?.maxStack ?? 1;
  return copy && stack > 1 ? setCount(next, copy, stack, cat) : next;
}

/** Действие над несколькими выбранными ячейками (выделение в инвентаре и сундуке). */
export type ManyOp = 'maxStack' | 'remove' | 'duplicate';

/**
 * Действие над ячейками keys по порядку — теми же функциями, что у одной ячейки (setCount, removeAt, duplicateMaxAt).
 * maxStack и remove: ячейки, где менять нечего (пустая, неизвестный предмет, нестакаемый или уже полный), пропускаются.
 * duplicate — всё или ничего: копии кладутся в свободные ячейки из cells; если места не хватает хоть одной копии,
 * возвращается та же модель (===), наполовину ничего не дублируется.
 */
export function applyMany<M extends InventoryModel>(model: M, keys: readonly string[], op: ManyOp, cells: readonly string[], cat: Catalog): M {
  let next = model;
  for (const key of keys) {
    if (op === 'remove') next = removeAt(next, key);
    else if (op === 'maxStack') {
      const e = entryAt(next, key);
      const max = e ? cat.items.get(e.itemId)?.maxStack ?? 1 : 1;
      // стак больше максимума из каталога (так бывает в сейве) не уменьшаем — как «Максимальный стак» у сундука
      if (isEditable(e) && e.count < max) next = setCount(next, key, max, cat);
    } else {
      if (!isEditable(entryAt(model, key))) continue;
      const step = duplicateMaxAt(next, key, cells, cat);
      if (step === next) return model;
      next = step;
    }
  }
  return next;
}

/** Сколько копий нужно для «Дублировать» по keys и сколько свободных ячеек в cells. */
export function duplicateRoom(model: InventoryModel, keys: readonly string[], cells: readonly string[]): { need: number; free: number } {
  return {
    need: keys.filter((k) => isEditable(entryAt(model, k))).length,
    free: cells.filter((c) => !entryAt(model, c)).length,
  };
}

/** «Снять»: предмет экипировки — в первую свободную ячейку из cells (рюкзак — не в собственные ячейки); места нет — без изменений. */
export function unequipAt<M extends InventoryModel>(model: M, key: string, cells: Iterable<string>, backpack: boolean): M {
  const e = entryAt(model, key);
  if (!isEditable(e) || !key.startsWith('equipment:')) return model;
  for (const c of cells) {
    if (c.startsWith('equipment:') || (backpack && c.startsWith('extra:')) || entryAt(model, c)) continue;
    return replaceSlots(model, [[key, null], [c, e]]);
  }
  return model;
}

export function removeAt<M extends InventoryModel>(model: M, key: string): M {
  const e = entryAt(model, key);
  return isEditable(e) ? replaceSlots(model, [[key, null]]) : model;
}

/** Кладёт запись в пустую ячейку из cells; количество зажимается в 1..maxStack. */
export function addAt<M extends InventoryModel>(model: M, key: string, entry: ItemEntry, cat: Catalog, cells: ReadonlySet<string>): M {
  const def = cat.items.get(entry.itemId);
  if (!def || entry.unknown || !cells.has(key) || entryAt(model, key)) return model;
  return replaceSlots(model, [[key, { ...entry, count: clampInt(entry.count, 1, def.maxStack || 1) }]]);
}

/** Несколько предметов подряд в первые свободные ячейки из cells (по порядку); что не влезло — не кладётся.
 *  Возвращает модель и сколько положено. */
export function addMany<M extends InventoryModel>(model: M, entries: ItemEntry[], cat: Catalog, cells: readonly string[]): { model: M; added: number } {
  let next = model, added = 0;
  const free = cells.filter((c) => !entryAt(model, c));
  for (const e of entries) {
    const key = free[added];
    if (key === undefined) break;
    const placed = addAt(next, key, e, cat, new Set([key]));
    if (placed === next) break;
    next = placed;
    added += 1;
  }
  return { model: next, added };
}

/**
 * Перенос мышью: в пустую ячейку — перенос; на занятую — обмен; на такой же складываемый предмет —
 * объединение до maxStack (остаток остаётся в исходной ячейке; если места нет — ничего не меняется).
 * Неизвестные предметы не двигаются и не заменяются.
 */
export function moveItem<M extends InventoryModel>(model: M, from: string, to: string, cat: Catalog, cells: ReadonlySet<string>): M {
  if (from === to || !cells.has(from) || !cells.has(to)) return model;
  const a = entryAt(model, from);
  if (!isEditable(a)) return model;
  const b = entryAt(model, to);
  if (!b) return replaceSlots(model, [[from, null], [to, a]]);
  if (!isEditable(b)) return model;
  const stack = cat.items.get(a.itemId)?.maxStack ?? 1;
  if (a.itemId === b.itemId && stack > 1) {
    const moved = Math.min(a.count, stack - b.count);
    if (moved <= 0) return model;
    return replaceSlots(model, [
      [to, { ...b, count: b.count + moved }],
      [from, moved === a.count ? null : { ...a, count: a.count - moved }],
    ]);
  }
  return replaceSlots(model, [[from, b], [to, a]]);
}

const bytesEq = (x?: Uint8Array, y?: Uint8Array): boolean =>
  x === y || (!!x && !!y && x.length === y.length && x.every((v, i) => v === y[i]));

/** Совпадают ли записи по всем сериализуемым полям. */
export function sameEntry(a: ItemEntry | null | undefined, b: ItemEntry | null | undefined): boolean {
  if (!a || !b) return !a && !b;
  return a.slot === b.slot && a.itemId === b.itemId && a.count === b.count && a.level === b.level &&
    a.durability === b.durability && a.durabilityMax === b.durabilityMax && a.liquid === b.liquid &&
    a.liquidMax === b.liquidMax && a.upgradesMax === b.upgradesMax && a.upgradesApplied === b.upgradesApplied &&
    a.color === b.color && bytesEq(a.gem, b.gem) && !!a.unknown === !!b.unknown;
}

const sameList = (a: ItemEntry[], b: ItemEntry[]): boolean => {
  const live = (l: ItemEntry[]) => l.filter((e) => e.count > 0);
  const x = live(a), y = live(b);
  return x.length === y.length && x.every((e, i) => sameEntry(e, y[i]));
};

/** Совпадает ли инвентарь и экипировка (записи с count > 0 по порядку слотов). */
export const sameInventory = (a: InventoryModel, b: InventoryModel): boolean =>
  sameList(a.main, b.main) && sameList(a.extra, b.extra) && sameList(a.equipment, b.equipment);

/** Сколько ячеек инвентаря и экипировки отличается между двумя состояниями (для списка изменений). */
export function changedCells(a: InventoryModel, b: InventoryModel): number {
  let n = 0;
  for (const c of ['main', 'extra', 'equipment'] as const) {
    const slots = new Set([...a[c], ...b[c]].map((e) => e.slot));
    for (const s of slots) {
      const x = a[c].find((e) => e.slot === s && e.count > 0), y = b[c].find((e) => e.slot === s && e.count > 0);
      if (!sameEntry(x, y)) n++;
    }
  }
  return n;
}
