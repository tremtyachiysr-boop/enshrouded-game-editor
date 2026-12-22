import type { Lang } from '../../i18n/langs';
﻿// Вид предметов: иконки, редкость, подписи слотов. Чистые функции без React.
import { plainText } from '../../core/data/plain-text';
import type { Catalog } from '../../core/data/catalog';
import type { ItemEntry } from '../../core/save/character-view';
import type { MessageKey } from '../../i18n';

/** Слоты 0–4 CharacterData.equipment — внешний вид (Head/Chest/Arms/Legs/Feet), перки не дают. */
export const VANITY_SLOT_COUNT = 5;
export const isVanitySlot = (slot: number): boolean => slot < VANITY_SLOT_COUNT;

export type SlotKind = { slot: number; silhouette: string; label: MessageKey };

/** Надетое (слоты 5–15): силуэт пустого слота и подпись. Оружия в этом списке нет. */
export const WORN_SLOTS: SlotKind[] = [
  { slot: 5, silhouette: 'equipmentslot_head', label: 'equip.head' },
  { slot: 6, silhouette: 'equipmentslot_upperbody', label: 'equip.chest' },
  { slot: 7, silhouette: 'equipmentslot_arms', label: 'equip.arms' },
  { slot: 8, silhouette: 'equipmentslot_legs', label: 'equip.legs' },
  { slot: 9, silhouette: 'equipmentslot_feet', label: 'equip.feet' },
  { slot: 10, silhouette: 'equipmentslot_ring', label: 'equip.ring1' },
  { slot: 11, silhouette: 'equipmentslot_ring', label: 'equip.ring2' },
  { slot: 12, silhouette: 'equipmentslot_shield', label: 'equip.shield' },
  { slot: 13, silhouette: 'equipmentslot_hookshot', label: 'equip.hook' },
  { slot: 14, silhouette: 'equipmentslot_glider', label: 'equip.glider' },
  { slot: 15, silhouette: 'equipmentslot_backpack', label: 'equip.backpack' },
];

const pick = (slots: number[]) => slots.map((n) => WORN_SLOTS.find((s) => s.slot === n)!);
/** Броня: голова, грудь, руки, ноги, ступни (5–9) и щит (12). */
export const ARMOR_SLOTS: SlotKind[] = pick([5, 6, 7, 8, 9, 12]);
/** Аксессуары: кольца (10–11). */
export const JEWELRY_SLOTS: SlotKind[] = pick([10, 11]);
/** Снаряжение: крюк, планер, рюкзак (13–15). */
export const GEAR_SLOTS: SlotKind[] = pick([13, 14, 15]);

export { backpackCapacity } from '../../core/save/inventory-cells';

/** Внешний вид (слоты 0–4): все с одним силуэтом. */
export const VANITY_SLOTS: SlotKind[] = (['equip.head', 'equip.chest', 'equip.arms', 'equip.legs', 'equip.feet'] as const)
  .map((label, slot) => ({ slot, silhouette: 'equipmentslot_vanity', label }));

// Картинки игры (вшиты в обе сборки) — см. src/ui/assets.
export { hasItemIcon, itemIcon, uiImage } from '../assets/bundled';

const RARITY: Record<string, string> = {
  Common: 'var(--rarity-common)',
  Uncommon: 'var(--rarity-uncommon)',
  Rare: 'var(--rarity-rare)',
  Epic: 'var(--rarity-epic)',
  Legendary: 'var(--rarity-legendary)',
};
/** Цвет рамки по редкости (токен темы); неизвестная редкость — как обычная. */
export const rarityColor = (rarity: string | undefined): string => RARITY[rarity ?? ''] ?? RARITY.Common!;

/** Название предмета на языке; без названия — отладочное имя, для неизвестного id — «#id». */
export function itemName(cat: Catalog, itemId: number, lang: Lang): string {
  const def = cat.items.get(itemId);
  if (!def) return `#${itemId}`;
  return plainText(def.nameKey != null ? cat.text(def.nameKey, lang) : undefined) ?? def.debugName;
}

/** Tool_Quickbuilder_Hammer — «Строительный молот». */
export const HAMMER_ID = 693164685;

/** Игра хранит в слоте быстрого доступа не молот, а выбранный в нём чертёж (Blueprint_*, категория Blueprints),
 *  напр. слот 28 = Blueprint_Voxel_Block_Column_4m «Колонна». Возвращает id чертежа, если это он; молот и
 *  инструменты Tool_Building_* (тоже категория Blueprints) чертежами не считаются. */
export function buildBlueprint(cat: Catalog, itemId: number): number | undefined {
  const def = cat.items.get(itemId);
  return def?.category === 'Blueprints' && def.debugName.startsWith('Blueprint_') ? itemId : undefined;
}

/** NpcSummoner_Intro — «Посох призыва». */
export const SUMMONER_ID = 1182285312;

/** Посох призыва игра хранит не своим id, а id призванного им жителя (NPC_*, категория BuildTools), как молот —
 *  выбранным чертежом. Возвращает id жителя, если это он. */
export function summonedNpc(cat: Catalog, itemId: number): number | undefined {
  const def = cat.items.get(itemId);
  return def?.category === 'BuildTools' && def.debugName.startsWith('NPC_') ? itemId : undefined;
}

/** Инструменты «Заросли» и «Ветхость» игра хранит выбранным в них размером (Building_<вид>_Shape_Small/Medium/Big,
 *  категория Blueprints), как молот — чертежом. Улучшенный это инструмент или обычный, по записи не узнать —
 *  показываем обычный. */
const SHAPE_TOOLS: [RegExp, string][] = [
  [/^Building_Overgrowth_Shape_/, 'Tool_Building_Overgrowth'],
  [/^Building_Decay_Shape_/, 'Tool_Building_Decay'],
];
const toolIds = new WeakMap<Catalog, Map<string, number>>();

/** Инструмент, в котором выбран этот размер; иначе undefined. */
export function shapeTool(cat: Catalog, itemId: number): number | undefined {
  const def = cat.items.get(itemId);
  const tool = def?.category === 'Blueprints' ? SHAPE_TOOLS.find(([re]) => re.test(def.debugName))?.[1] : undefined;
  if (!tool) return undefined;
  let ids = toolIds.get(cat);
  if (!ids) {
    ids = new Map([...cat.items.values()].map((d) => [d.debugName, d.id]));
    toolIds.set(cat, ids);
  }
  return ids.get(tool);
}

export type HeldKind = 'blueprint' | 'summon' | 'shape';

/** Подпись «что выбрано в инструменте». */
export const heldKey = (kind: HeldKind) => (kind === 'blueprint' ? 'item.blueprint' : kind === 'summon' ? 'item.summon' : 'item.shape');

/** Что показывать вместо записи: молот вместо чертежа, посох вместо жителя, инструмент «Заросли»/«Ветхость»
 *  вместо размера; held — что выбрано в инструменте. */
export function shownItem(cat: Catalog, itemId: number): { id: number; held?: { kind: HeldKind; id: number } } {
  const tool = shapeTool(cat, itemId);
  if (tool != null) return { id: tool, held: { kind: 'shape', id: itemId } };
  const bp = buildBlueprint(cat, itemId);
  if (bp != null) return { id: HAMMER_ID, held: { kind: 'blueprint', id: bp } };
  const npc = summonedNpc(cat, itemId);
  if (npc != null && cat.items.has(SUMMONER_ID)) return { id: SUMMONER_ID, held: { kind: 'summon', id: npc } };
  return { id: itemId };
}

export const hasItem = (e: ItemEntry | null | undefined): e is ItemEntry => !!e && e.count > 0;
