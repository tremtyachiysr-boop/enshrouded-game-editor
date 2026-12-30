// Правила экземпляра предмета: редкость, диапазон уровня, перки, гнездо камня, прочность. Только чистые функции над данными
// каталога (ItemDef) (реверс enshrouded.exe).
import rulesJson from '../../data/item-rules.json';
import type { ItemDef, ItemRules } from '../data/types';

export const RULES = rulesJson as ItemRules;
export const RARITY_NAMES = ['Common', 'Uncommon', 'Rare', 'Epic', 'Legendary'] as const;
const fr = Math.fround;

/** Индекс редкости по имени (0 Common … 4 Legendary); неизвестное — Common. */
export const rarityIndex = (name: string | undefined): number => Math.max(0, RARITY_NAMES.indexOf(name as (typeof RARITY_NAMES)[number]));

/** Каталожная редкость. */
export const catalogRarity = (def: ItemDef): number => rarityIndex(def.rarity);

/** Допустимы все редкости, кроме запрещённых (disableRarityGeneration); запрещены все — только Legendary (как в игре). */
function generatable(def: ItemDef): number[] {
  const all = [0, 1, 2, 3, 4].filter((i) => !def.noRarity?.includes(i));
  return all.length ? all : [4];
}

/** Редкости, которые игра может дать предмету: generateRarity — любая разрешённая, иначе только каталожная. */
export const allowedRarities = (def: ItemDef): number[] => (def.genRarity ? generatable(def) : [catalogRarity(def)]);

/** Редкость нового предмета: каталожная; при generateRarity — младшая из разрешённых (так игра создаёт предмет). */
export const defaultRarity = (def: ItemDef): number => (def.genRarity ? generatable(def)[0]! : catalogRarity(def));

/** С какой редкостью встаёт новый предмет без выбранного фильтра: каталожная, если игра её допускает
 *  (у вариантов «добыча» часть редкостей запрещена), иначе младшая допустимая. */
export const createdRarity = (def: ItemDef): number =>
  allowedRarities(def).includes(catalogRarity(def)) ? catalogRarity(def) : defaultRarity(def);

/**
 * Редкости, с которыми предмет встаёт при создании (в окне выбора — своя иконка на каждую): у предмета с полями
 * экземпляра (tpl, не стопка) — допустимые; редкость без перка на своей позиции запись не хранит, такой предмет
 * встаёт каталожной редкостью. У остальных — одна, с которой предмет встаёт. По возрастанию.
 */
export function creatableRarities(def: ItemDef): number[] {
  if (!def.tpl || (def.maxStack || 1) > 1) return [createdRarity(def)];
  const out = new Set(allowedRarities(def).map((r) => (hasPerkAt(def, r) ? r : catalogRarity(def))));
  return [...out].sort((a, b) => a - b);
}

/** Редкость экземпляра: upgradesMax 1..5 — это редкость + 1; нет блока улучшений — каталожная. */
export const instanceRarity = (def: ItemDef | undefined, upgradesMax: number | undefined): number =>
  upgradesMax !== undefined && upgradesMax >= 1 && upgradesMax <= 5 ? upgradesMax - 1 : def ? catalogRarity(def) : 0;

/** Имя редкости экземпляра (для рамки и подсказки); предмета нет в каталоге — undefined. */
export const entryRarity = (def: ItemDef | undefined, upgradesMax: number | undefined): (typeof RARITY_NAMES)[number] | undefined =>
  def ? RARITY_NAMES[instanceRarity(def, upgradesMax)] : undefined;

/** У предмета есть перк на позиции редкости (perkReferences[i]). */
export const hasPerkAt = (def: ItemDef, i: number): boolean => !!((def.perkMask ?? 0) & (1 << i));
/** Сколько перков (позиция последнего непустого + 1) — больше открытых улучшений быть не может. */
export const perkCount = (def: ItemDef): number => 32 - Math.clz32(def.perkMask ?? 0);

/** Диапазон уровня: у записи есть уровень, только если minLevel ≠ 0 и minLevel ≤ maxLevel. */
export function levelBounds(def: ItemDef): { min: number; max: number } | null {
  const min = def.levelMin ?? 0, max = def.levelMax ?? 0;
  return min !== 0 && min <= max ? { min, max } : null;
}

/** Гнездо камня: только оружие, всегда при gemSlotOverride и при Legendary (у остальных редкостей — по вероятности, не добавляем). */
export const hasGemSlot = (def: ItemDef, rarity: number): boolean =>
  def.category === 'Weapons' && !!def.tpl && (!!def.gemOverride || rarity === 4);

/**
 * Максимум прочности: round((start + growth × (max(level,1) − 1)) × mod[редкость] × K), счёт в float32 (как в игре).
 * Проверено по сейвам: меч Legendary ур. 55 — 510, кирка Uncommon ур. 12 — 246, щит Legendary ур. 50 — 144, факел ур. 2 — 82.
 */
export function durabilityMaxOf(def: ItemDef, level: number | undefined, rarity: number): number {
  const x = fr(fr(fr(fr(Math.max(level ?? 1, 1) - 1) * fr(RULES.durabilityGrowth)) + fr(RULES.durabilityStart)) * fr(RULES.rarityDurabilityMod[rarity] ?? 1));
  return Math.trunc(fr(x * fr(def.durMul ?? 1)) + 0.5);
}

/**
 * Пределы базового уровня экземпляра: диапазон предмета, но база + редкость не выше itemLevelCap (55).
 * Проверено в игре 29.11: меч 1–55 Legendary с уровнем 60 (база 55) игра опустила до 55/55 (база 50).
 */
export function baseBounds(def: ItemDef, upgradesMax: number | undefined): { min: number; max: number } | null {
  const r = levelBounds(def);
  if (!r) return null;
  const max = Math.max(r.min, Math.min(r.max, RULES.itemLevelCap - (upgradesMax ?? 0)));
  return { min: r.min, max };
}

/**
 * Потолок уровня экземпляра, как пишет игра («Уровень N/потолок»): база + редкость (upgradesMax).
 * Проверено в игре 29.11: молот база 9 Эпич. — 11/13, щит база 45 Необычн. — 45/47, меч база 50 Легенд. — 55/55.
 */
export const levelCap = (level: number, applied: number | undefined, upgradesMax: number | undefined): number =>
  level - (applied ?? 0) + (upgradesMax ?? 0);
