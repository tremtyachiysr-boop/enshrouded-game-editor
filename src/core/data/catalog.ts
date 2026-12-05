import items from '../../data/items.json';
import skilltree from '../../data/skilltree.json';
import itemSkillBonus from '../../data/item-skill-bonus.json';
import knowledge from '../../data/knowledge.json';
import stats from '../../data/stats.json';
import itemInfo from '../../data/item-info.json';
import itemFamilies from '../../data/item-families.json';
import locaRu from '../../data/loca.ru.json';
import locaEn from '../../data/loca.en.json';
import type { FamilyDef, ItemDef, KnowledgeDef, ItemInfoData, SkillNodeDef, StatsData } from './types';

// Слоты куклы (оружие в плотный список снаряжения не входит).
const EQUIP_SLOTS = new Set(['Armour_Head', 'Armour_UpperBody', 'Armour_Arms', 'Armour_LowerBody', 'Armour_Feet',
  'Armour_Ring', 'Shield', 'HookShot', 'Glider', 'Backpack']);

export type Catalog = {
  items: Map<number, ItemDef>;
  skillNodes: Map<number, SkillNodeDef>;
  knowledge: KnowledgeDef;
  /** Данные расчёта экрана «Характеристики» (stats.json). */
  stats: StatsData;
  /** Строки характеристик, перки и урон оружия для подсказки предмета (item-info.json). */
  itemInfo: ItemInfoData;
  /** Бонус к рангам узлов от предмета надетого снаряжения: itemId -> [[nodeId, уровни]]. */
  itemSkillBonus: Map<number, [number, number][]>;
  /** Семейства предметов окна выбора (названия по порядку показа) и семейство предмета (индекс в families; нет — undefined). */
  families: FamilyDef[];
  familyOf(id: number): number | undefined;
  /** Предмет можно надеть (слот куклы); отделяет список снаряжения от рюкзака, который тоже плотный. */
  isEquippable(id: number): boolean;
  text(key: number, lang: 'ru' | 'en'): string | undefined;
};

export function loadCatalog(): Catalog {
  const loca = { ru: locaRu as Record<string, string>, en: locaEn as Record<string, string> };
  const itemMap = new Map((items as ItemDef[]).map((i) => [i.id, i]));
  return {
    items: itemMap,
    families: (itemFamilies as { families: FamilyDef[] }).families,
    familyOf: (id) => (itemFamilies as { items: Record<string, number> }).items[String(id)],
    isEquippable: (id) => EQUIP_SLOTS.has(itemMap.get(id)?.slot ?? ''),
    skillNodes: new Map((skilltree as SkillNodeDef[]).map((n) => [n.id, n])),
    knowledge: knowledge as KnowledgeDef,
    stats: stats as unknown as StatsData,
    itemInfo: itemInfo as unknown as ItemInfoData,
    itemSkillBonus: new Map(Object.entries(itemSkillBonus as unknown as Record<string, [number, number][]>).map(([k, v]) => [Number(k), v])),
    text: (key, lang) => loca[lang][String(key)],
  };
}
