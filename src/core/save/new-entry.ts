// Новая запись инвентаря: какие поля нужны предмету, чтобы игра приняла его целым. Набор полей определяется данными
// каталога (шаблон pidEntity, диапазон уровня, перки, гнездо) по правилам игры (исследование редкости предметов).
// Поля названы под наш ItemEntry; гнездо камня — gem = Uint8Array(5) нулей (u32 id + u8 уровень).
import type { Catalog } from '../data/catalog';
import { allowedRarities, createdRarity, durabilityMaxOf, hasGemSlot, hasPerkAt, levelBounds, baseBounds } from '../rules/item-rarity';
import { flagsOf, type ItemEntry } from './character-view';

export const clampInt = (n: number, min: number, max: number): number =>
  Math.min(max, Math.max(min, Math.floor(Number.isFinite(n) ? n : min)));

/**
 * Новая запись. Складываемые (maxStack > 1) и предметы без шаблона (ключи, планеры, рюкзаки) — только id, слот и количество.
 * Остальные: редкость — каталожная (при generateRarity — младшая разрешённая); уровень — уровень персонажа в [min..max];
 * улучшения 0 (блок — только если есть перк на позиции редкости); прочность — максимум по формуле; жидкость 0 из liquidMax;
 * гнездо камня — пустое, если положено.
 */
/**
 * Новый предмет. Редкость: `wanted` (например, из фильтра окна выбора), если игра допускает её для предмета;
 * иначе каталожная (ею предмет подсвечен в окне выбора), если допустима; иначе младшая допустимая — как создаёт игра.
 */
export function newEntry(itemId: number, slot: number, count: number, charLevel: number | undefined, cat: Catalog, wanted?: number): ItemEntry {
  const def = cat.items.get(itemId);
  if (!def) throw new Error(`Предмета ${itemId} нет в каталоге`);
  const stack = def.maxStack || 1;
  const make = (e: Omit<ItemEntry, 'flags'>): ItemEntry => ({ ...e, flags: flagsOf(e) });
  if (stack > 1) return make({ slot, itemId, count: clampInt(count, 1, stack) });
  const base = { slot, itemId, count: 1 };
  if (!def.tpl) return make(base);

  const allowed = allowedRarities(def);
  const rarity = wanted !== undefined && allowed.includes(wanted) ? wanted : createdRarity(def);
  const range = baseBounds(def, hasPerkAt(def, rarity) ? rarity + 1 : undefined);
  const level = range ? clampInt(charLevel ?? range.min, range.min, range.max) : undefined;
  return make({
    ...base,
    ...(level !== undefined ? { level } : {}),
    ...(def.tpl === 'dur' ? { durability: durabilityMaxOf(def, level, rarity), durabilityMax: durabilityMaxOf(def, level, rarity) } : {}),
    ...(def.tpl === 'fuel' ? { liquid: 0, liquidMax: def.liquidMax ?? 0 } : {}),
    ...(hasPerkAt(def, rarity) ? { upgradesMax: rarity + 1, upgradesApplied: 0 } : {}),
    ...(hasGemSlot(def, rarity) ? { gem: new Uint8Array(5) } : {}),
  });
}
