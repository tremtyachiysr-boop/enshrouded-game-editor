import { LANGS, langInfo, type Lang } from '../../i18n/langs';
import { locaText, pairText } from './game-text';
// Предметы, которые можно выдать через окно выбора: без служебных (CHEAT/DEPRECATED), без названия
// в локализации и без иконки; Customization и ColorPalette (внешность) в инвентарь не кладутся.
import { plainText } from './plain-text';
import type { Catalog } from './catalog';
import { ARMOR_SLOTS, type ItemDef } from './types';
import { MISC_GROUP } from './groups';
import unobtainable from '../../data/unobtainable-items.json';
import { creatableRarities } from '../rules/item-rarity';

const HIDDEN_CATEGORIES = new Set(['Customization', 'ColorPalette']);
// Ammo_Enemy / Ammo_Trap — снаряды врагов и ловушек, не для игрока
// _Weapon_Unarmed — «голые кулаки»; Blueprint_* / Building_*_Shape_* / _no_blueprint_* — формы блоков строительного
// молота (выбираются в самом молоте, в сумке не лежат); _Blueprint_Voxel_Debug — отладочный
const SERVICE = /CHEAT|DEPRECATED|_WIP|^Ammo_(Enemy|Trap)|^_Ammo_Consumable_Fireworks|^_Weapon_Unarmed|^_?no_blueprint|^_?Blueprint_|^Building_.*_Shape_/i;
// Жители базы и животные-существа (NPC_*, посох призыва NPC, Animal_Farming/Animal_Baby) — это не предметы сумки
const NPC = /^(NPC_|NpcSummoner|Animal_Farming|Animal_Baby)/i;
// Ability_* — способности (перекат, атаки в прыжке), числятся «материалами»; Test_* — тестовые;
// BuildTool_Block_Remove — режим «Разбор блока» строительного молота; quest_reward_icon_chest_* — картинки сундуков-наград
// заданий (имя взято у «Грубого деревянного блока», значок — сундук). Это не вещи.
const NOT_ITEMS = /^(Ability_|Test_|BuildTool_Block_Remove|quest_reward_icon_)/i;
// «Устарело» (<b>Outdated</b> в описании): старые версии предметов, например Backpack_T1–T3 до улучшения у ремесленника
const OUTDATED = /<b>\s*Outdated\s*<\/b>/i;
// Внешность, а не предметы инвентаря: цвета глаз/волос (Icon_*, слоты BodyPart_*) и облики (Vanity_*) —
// они открываются для внешнего вида (цирюльник, «Настроить внешний вид»), в сумке им не место.
const COSMETIC = /^(NO_)?(Icon_|Vanity_)/i;
// «Очко навыка» (Token_SkillPoint): остаток старой механики — Пламени его отдать нельзя (тест 9, 28.11).
const USELESS = new Set(['Token_SkillPoint']);
// Предметы, которые в игре не получить (нет рецепта, лута, добычи, рыбалки, награды) и двойники без своего источника —
// анализ выгрузки 29.11, список одобрен пользователем. DLC/Twitch — оставлены;
// «Пустой огород» оставлен (анализ не видит улучшения у ремесленника). Улучшенные строительные инструменты
// (Tool_Quickbuilder_Hammer_Improved, Tool_Building_Overgrowth_Improved, Tool_Building_Decay_Improved) скрыты:
// рецепта в игре нет. После патча сверять: появился рецепт — вернуть. Список ведётся руками; он скрывает предмет
// только в окне выбора — предмет, уже лежащий в сейве, показывается как раньше.
const UNOBTAINABLE = new Set<string>(unobtainable);

/** family — семейство предмета (индекс в cat.families; нет — undefined): подраздел группы в окне выбора. */
export type PickableItem = { def: ItemDef; group: string; ru: string; en: string; search: string; family?: number };

export { GROUP_ORDER, MISC_GROUP, SETS_GROUP } from './groups';
const TOOL = /^Tool_T\d_(Axe|Pickaxe|Rake)_/i;

/**
 * Группа в окне выбора: берётся из семейства предмета (src/data/item-families.json, правила — scripts/lib/item-groups.ts).
 * Запасной вариант (предмета нет в данных семейств) — по категории игры; всё прочее — в «Разное».
 */
export const groupOf = (def: ItemDef, cat?: Catalog): string => {
  const fam = cat?.familyOf(def.id);
  if (fam !== undefined) return cat!.families[fam]!.group;
  // «Инструмент» — только топоры, кирки и грабли
  if (TOOL.test(def.debugName)) return 'Tools';
  switch (def.category) {
    case 'Weapons': case 'WeaponGem': return 'Weapons';
    case 'Equipment': return 'Equipment';
    case 'Ammunition': return /^_?Ammo/i.test(def.debugName) ? 'Ammunition' : MISC_GROUP;
    case 'Consumables': return 'Supplies';
    case 'Materials': return 'Materials';
    case 'BuildTools': return 'Building';
    case 'Collectibles': return 'Collections';
    case 'AnimalFood': return 'Farm';
    default: return MISC_GROUP;
  }
};

export const isPickable = (def: ItemDef, cat: Catalog, hasIcon: (id: number) => boolean): boolean =>
  !SERVICE.test(def.debugName) && !COSMETIC.test(def.debugName) && !NPC.test(def.debugName) && !NOT_ITEMS.test(def.debugName) && !USELESS.has(def.debugName) && !UNOBTAINABLE.has(def.debugName) && !(def.slot ?? '').startsWith('BodyPart') &&
  !HIDDEN_CATEGORIES.has(def.category) && def.nameKey !== undefined &&
  !!cat.text(def.nameKey, 'ru')?.trim() && !!cat.text(def.nameKey, 'en')?.trim() &&
  !OUTDATED.test(def.descKey !== undefined ? cat.text(def.descKey, 'en') ?? '' : '') && hasIcon(def.id);

/** Вручную в «Разное» (debugName) — пополняется по решению пользователя. */
const TO_MISC = new Set<string>([]);

/**
 * Список для выбора с готовой строкой поиска (имена на обоих языках в нижнем регистре).
 * В «Разное» уходят: предметы из TO_MISC и предметы без подраздела в группе, где подразделы есть (вместо «Прочего»).
 */
export function pickableItems(cat: Catalog, hasIcon: (id: number) => boolean): PickableItem[] {
  const out: PickableItem[] = [];
  for (const def of cat.items.values()) {
    if (!isPickable(def, cat, hasIcon)) continue;
    const ru = plainText(cat.text(def.nameKey!, 'ru'))!.trim(), en = plainText(cat.text(def.nameKey!, 'en'))!.trim();
    out.push({ def, group: groupOf(def, cat), ru, en, search: `${ru}\n${en}\n${def.id}`.toLowerCase(), family: cat.familyOf(def.id) });
  }
  const withFamilies = new Set(out.filter((p) => p.family != null).map((p) => p.group));
  for (const p of out) if (TO_MISC.has(p.def.debugName) || (p.family == null && withFamilies.has(p.group))) p.group = MISC_GROUP;
  return out;
}

/** Фильтр по подстроке имени (ру или англ) и группе; сортировка по имени на языке lang. */
export function filterPickable(list: PickableItem[], query: string, group: string | null, lang: Lang): PickableItem[] {
  const q = query.trim().toLowerCase();
  return list
    .filter((p) => (!group || p.group === group) && (!q || p.search.includes(q)))
    .sort((a, b) => cmp(itemLabel(a, lang), itemLabel(b, lang), lang));
}

// ───────── Склейка дублей и фильтры окна выбора ─────────
// В каталоге много записей с одним именем (заметки.md, «Каталог предметов: дубли»): X и X_Loot, облики Twitch,
// декор, пары «крафт/добыча» с разными статами, тиры. В окне выбора это одна ячейка на имя (ру + англ).

/** Тир из debugName (_T1.._T7); без тира — 0. */
export const tierOf = (def: ItemDef): number => {
  const m = /(?:^|_)T(\d)(?:-TX)?(?:_|$)/.exec(def.debugName); // T5-TX — особые комплекты 5-го тира
  return m ? Number(m[1]) : 0;
};
/** Крафтовая версия (Craft_*) или добыча (*_Loot); у остальных — null. */
export const kindOf = (def: ItemDef): 'craft' | 'loot' | null =>
  /^Craft_/i.test(def.debugName) ? 'craft' : /_Loot$/i.test(def.debugName) ? 'loot' : null;

/**
 * Значимые данные предмета: если они совпали, игроку всё равно, какой из id брать. Категория, слот, редкость, стек,
 * уровни, форма записи (tpl/редкости/перки/гнездо), статы и перки игры (item-info, stats) и текст описания —
 * описание входит намеренно: горшки «Растение в горшке» разных размеров различаются только им.
 */
export function itemSignature(def: ItemDef, cat: Catalog): string {
  const desc = def.descKey !== undefined ? `${cat.text(def.descKey, 'ru') ?? ''}\n${cat.text(def.descKey, 'en') ?? ''}` : '';
  return JSON.stringify([
    def.category, def.slot, def.rarity, def.maxStack, def.levelMin, def.levelMax,
    def.tpl, def.liquidMax, def.durMul, def.genRarity, def.noRarity, def.perkMask, def.gemOverride, def.paint,
    cat.itemInfo.items[def.id] ?? null, cat.stats.items[def.id] ?? null, desc,
  ]);
}

/**
 * Какой id из «полностью одинаковых» считать каноническим. Предпочитаем «чистый» id: не *_Loot (копия для таблиц добычи
 * сундуков/врагов), не Craft_* (рецептная копия) и не устаревший/служебный (Z_*, *_OLD_*, NORECIPE); затем короче имя
 * (X раньше X_Something), затем меньший id — порядок стабилен между запусками.
 */
const penalty = (d: ItemDef): number =>
  (/_Loot$/i.test(d.debugName) ? 4 : 0) + (/^Craft_/i.test(d.debugName) ? 2 : 0) + (/^Z_|_OLD|NORECIPE/i.test(d.debugName) ? 8 : 0);
const canonicalOrder = (a: PickableItem, b: PickableItem): number =>
  penalty(a.def) - penalty(b.def) || a.def.debugName.length - b.def.debugName.length || a.def.id - b.def.id;

/** Вариант предмета в ячейке: канонический id и «полностью одинаковые» дубли, склеенные в него. */
export type PickVariant = { item: PickableItem; members: PickableItem[]; tier: number; kind: 'craft' | 'loot' | null };
/** Ячейка окна: одно имя; variants.length > 1 — есть различающиеся варианты (бейдж с числом). */
export type PickCell = { key: string; ru: string; en: string; variants: PickVariant[]; family: number | null };

const variantOrder = (a: PickVariant, b: PickVariant): number =>
  a.tier - b.tier || (a.kind ? 1 : 0) - (b.kind ? 1 : 0) || (a.kind ?? '').localeCompare(b.kind ?? '') ||
  (a.item.def.levelMin ?? 0) - (b.item.def.levelMin ?? 0) || a.item.def.id - b.item.def.id;

/** Список → ячейки: по имени (ру|англ после plainText) и группе (разные группы под одним именем не склеиваем). */
export function groupPickable(list: PickableItem[], cat: Catalog): PickCell[] {
  const cells = new Map<string, Map<string, PickableItem[]>>();
  for (const p of list) {
    const key = `${p.group}|${p.ru}|${p.en}`.toLowerCase();
    const bySig = cells.get(key) ?? cells.set(key, new Map()).get(key)!;
    const sig = itemSignature(p.def, cat);
    (bySig.get(sig) ?? bySig.set(sig, []).get(sig)!).push(p);
  }
  return [...cells].map(([key, bySig]) => {
    const variants: PickVariant[] = [...bySig.values()].map((members) => {
      const sorted = [...members].sort(canonicalOrder);
      const item = sorted[0]!;
      return { item, members: sorted, tier: tierOf(item.def), kind: kindOf(item.def) };
    }).sort(variantOrder);
    // семейство ячейки — у канонического варианта; нет — у любого склеенного или соседнего варианта (у X_Loot метки может не быть)
    const family = [variants[0]!, ...variants].flatMap((v) => v.members).find((m) => m.family !== undefined)?.family ?? null;
    return { key, ru: variants[0]!.item.ru, en: variants[0]!.item.en, variants, family };
  });
}

/** rarities — включённые редкости (индексы 0..4), tiers — включённые тиры (0 — без тира); пусто — все. */
export type PickFilter = { query: string; group: string | null; rarities: readonly number[]; tiers: readonly number[] };

/** Вариант бывает одной из включённых редкостей (по редкостям, с которыми предмет можно создать, а не по каталожной). */
const rarityHit = (def: ItemDef, rarities: readonly number[]): boolean =>
  !rarities.length || creatableRarities(def).some((r) => rarities.includes(r));

/**
 * Фильтр ячеек: группа, редкости и тиры отбирают варианты, поиск — по имени на любом из 15 языков (тогда остаются все оставшиеся
 * варианты) или по id (остаются варианты, где есть такой id, в том числе склеенный дубль: он становится item варианта,
 * чтобы выбор отдал именно введённый id). Ячейка без вариантов пропадает; сортировка по имени на языке lang.
 */
/**
 * Строка поиска по имени: названия на всех 15 языках игры (решение 31.12), в нижнем регистре. Показывается только язык
 * интерфейса; строка собирается один раз на ячейку или сет и запоминается.
 */
const CELL_SEARCH = new WeakMap<PickCell, string>();
const SET_SEARCH = new WeakMap<PickSet, string>();
const allLangs = (name: (lang: Lang) => string): string =>
  [...new Set(LANGS.map((l) => name(l.code)).filter(Boolean))].join('\n').toLowerCase();
export function cellSearchText(c: PickCell): string {
  let s = CELL_SEARCH.get(c);
  if (s === undefined) { s = allLangs((l) => cellLabel(c, l)); CELL_SEARCH.set(c, s); }
  return s;
}
export function setSearchText(set: PickSet): string {
  let s = SET_SEARCH.get(set);
  if (s === undefined) { s = allLangs((l) => pairText(set, l)); SET_SEARCH.set(set, s); }
  return s;
}

export function filterCells(cells: PickCell[], f: PickFilter, lang: Lang): PickCell[] {
  const q = f.query.trim().toLowerCase();
  const out: PickCell[] = [];
  for (const c of cells) {
    const byName = !q || cellSearchText(c).includes(q);
    const variants: PickVariant[] = [];
    for (const v of c.variants) {
      if (f.group && v.item.group !== f.group) continue;
      if (!rarityHit(v.item.def, f.rarities)) continue;
      if (f.tiers.length && !f.tiers.includes(v.tier)) continue;
      if (byName) { variants.push(v); continue; }
      const hit = v.members.find((m) => String(m.def.id).includes(q));
      if (hit) variants.push({ ...v, item: hit });
    }
    if (variants.length) out.push({ ...c, variants });
  }
  return out.sort((a, b) => cmp(cellLabel(a, lang), cellLabel(b, lang), lang));
}

// ───────── Подразделы-семейства ─────────
// Внутри группы (Строительство, Снаряжение, Расходуемое…) ячейки делятся на семейства, как делит игра: подразделы меню крафта,
// метки предметов, категория оружия, слот брони (scripts/lib/item-family-data.ts). Порядок — как в игре, внутри — по имени.

/** Ячейка окна с редкостью: у предмета, который бывает разной редкости, — своя ячейка (иконка) на каждую. */
export type RarityCell = PickCell & { rarity: number };

/**
 * Ячейки → ячейки по редкостям: на каждую редкость, с которой можно создать хоть один вариант, — своя ячейка
 * с вариантами этой редкости (варианты по тиру остаются в одной ячейке). `rarities` — включённые редкости (пусто — все).
 * Порядок ячеек сохраняется, редкости одной ячейки — по возрастанию.
 */
export function byRarity(cells: PickCell[], rarities: readonly number[] = []): RarityCell[] {
  const out: RarityCell[] = [];
  for (const c of cells) {
    const all = [...new Set(c.variants.flatMap((v) => creatableRarities(v.item.def)))]
      .filter((r) => !rarities.length || rarities.includes(r)).sort((a, b) => a - b);
    for (const r of all) {
      const variants = c.variants.filter((v) => creatableRarities(v.item.def).includes(r));
      if (variants.length) out.push({ ...c, key: all.length > 1 ? `${c.key}#${r}` : c.key, variants, rarity: r });
    }
  }
  return out;
}

/** Подраздел окна: семейство (индекс в cat.families; null — «Прочее», у предмета семейства нет) и его ячейки. */
export type PickSection<C extends PickCell = PickCell> = { family: number | null; cells: C[] };

/**
 * Ячейки (уже отфильтрованные и отсортированные по имени) → подразделы в порядке показа игры; «Прочее» — в конце.
 * Подразделы нужны, когда семейств больше одного: иначе (одно семейство или ни одного) возвращается пусто — UI рисует сетку.
 */
export function sectionCells<C extends PickCell>(cells: C[]): PickSection<C>[] {
  const by = new Map<number | null, C[]>();
  for (const c of cells) (by.get(c.family) ?? by.set(c.family, []).get(c.family)!).push(c);
  if (by.size < 2) return [];
  // внутри подраздела еды сначала блюда, затем сырые продукты (решение пользователя 29.11); в каждой части — по имени (сортировка устойчивая)
  return [...by].map(([family, cs]) => ({ family, cells: [...cs].sort((x, y) => rawFood(x) - rawFood(y)) }))
    .sort((a, b) => (a.family ?? Infinity) - (b.family ?? Infinity));
}

/** 1 — сырой продукт (Food_…_raw_…: ягоды, молоко, сырое мясо), 0 — остальное (блюда, жареная рыба, всё вне еды). */
const rawFood = (c: PickCell): number => (c.variants.every((v) => /^_?Food_.*_raw_/i.test(v.item.def.debugName)) ? 1 : 0);

// ───────── Сеты брони ─────────
// Явного описания сетов в выгрузке нет: собираем по debugName брони (слоты Armour_*). Ключ сета — debugName без суффикса части
// (Armor_T4_Mage_BattleWand_Helmet_Loot → Armor_T4_Mage_BattleWand). Ключи с одинаковым русским названием и тиром склеиваем
// (комплект «душесвязи Воргота» разнесён по трём ключам). В сет входят уже склеенные ячейки (PickCell), поэтому варианты
// и бейдж числа вариантов работают так же, как в обычной сетке.

/** Слоты брони в порядке показа: шлем, нагрудник, перчатки, штаны, обувь. */
export const SET_SLOTS = ARMOR_SLOTS;
/** Классы по порядку сортировки; MultiClass — «любой класс». */
export const SET_CLASSES = ['Warrior', 'Ranger', 'Mage', 'MultiClass'] as const;
const SET_PART = /_(Helmet|Hood|Hat|Mask|Head|Chest|Arms|Gloves|Legs|Pants|Boots|Feet)(_.*)?$/i;
const SET_SKIP = /TEST|NPC_ONLY/i; // тестовые и одежда только для NPC
const MIN_SET_PARTS = 3;

export type PickSet = {
  key: string;
  /** Название без слова «сет»: «колдуна» / «Warlock» (оформляет UI по шаблону i18n). */
  ru: string; en: string;
  tier: number;
  classes: string[];
  /** Ячейки в порядке слотов SET_SLOTS. */
  parts: PickCell[];
};

/** Общая часть названий: хвост слов (ру: «Шлем колдуна» → «колдуна») или голова (англ: «Warlock Helmet» → «Warlock»); берётся самый длинный из общих минимум для половины частей. */
function commonWords(names: string[], side: 'tail' | 'head'): string | null {
  const uniq = [...new Set(names.map((n) => n.trim()))];
  const counts = new Map<string, number>();
  for (const n of uniq) {
    const w = n.split(/\s+/);
    for (let k = 1; k < w.length; k++) {
      const s = (side === 'tail' ? w.slice(w.length - k) : w.slice(0, k)).join(' ');
      counts.set(s, (counts.get(s) ?? 0) + 1);
    }
  }
  // кандидаты — общие минимум для половины частей (опечатка в одной части не должна обрезать название); из них самый длинный
  const need = Math.max(2, Math.ceil(uniq.length / 2));
  let best: string | null = null, bc = 0;
  for (const [s, c] of counts) if (c >= need && (best === null || s.length > best.length || (s.length === best.length && c > bc))) { best = s; bc = c; }
  return best;
}
/** Название одной части без слова-типа: ру — без первого слова, англ — без последнего. */
function stripOne(name: string, side: 'tail' | 'head'): string {
  const w = name.trim().split(/\s+/);
  return w.length < 2 ? name.trim() : (side === 'tail' ? w.slice(1) : w.slice(0, -1)).join(' ');
}
const SET_RU_NAMES: [RegExp, string][] = [[/^Armor_T0_Fur/i, 'из меха'], [/^Armor_T0_Rags/i, 'из лохмотьев']];
const setNames = (cells: PickCell[]) => {
  const ruAll = cells.map((c) => c.ru), enAll = cells.map((c) => c.en);
  // у T0 «Меховых» и «Потрёпанных» вещей нет общего слова в ру-названиях (Меховая/Меховые/Меховой) — задаём вручную
  const manual = SET_RU_NAMES.find(([re]) => re.test(cells[0]?.variants[0]?.item.def.debugName ?? ''))?.[1];
  const ru = manual ?? commonWords(ruAll, 'tail') ?? (cells.length === 1 ? stripOne(ruAll[0]!, 'tail') : null);
  const en = commonWords(enAll, 'head') ?? stripOne(enAll[0]!, 'head');
  return { ru, en };
};
const classRank = (s: { classes: string[] }): number => Math.min(...s.classes.map((c) => SET_CLASSES.indexOf(c as never)), SET_CLASSES.length);

/** Ячейки → сеты брони (≥3 разных слота), порядок: тир, класс, русское название. */
export function buildSets(cells: PickCell[]): PickSet[] {
  type Raw = { key: string; tier: number; cls: string | null; cells: PickCell[] };
  const raws = new Map<string, Raw>();
  for (const c of cells) {
    const d = c.variants[0]!.item.def;
    if (!(SET_SLOTS as readonly string[]).includes(d.slot ?? '') || SET_SKIP.test(d.debugName)) continue;
    const key = d.debugName.replace(SET_PART, '');
    const r = raws.get(key) ?? raws.set(key, {
      key, tier: Number(/^Armor_T(\d)/.exec(key)?.[1] ?? tierOf(d)),
      cls: /^Armor_T\d(?:-TX)?_(Warrior|Ranger|Mage|MultiClass)(?:_|$)/.exec(key)?.[1] ?? null, cells: [],
    }).get(key)!;
    r.cells.push(c);
  }
  // склейка ключей по тиру и русскому названию; без общего названия ключ остаётся сам по себе
  const merged = new Map<string, { key: string; tier: number; classes: Set<string>; cells: PickCell[] }>();
  for (const r of raws.values()) {
    const ru = setNames(r.cells).ru;
    const id = ru ? `${r.tier}|${ru.toLowerCase()}` : `key|${r.key}`;
    const m = merged.get(id) ?? merged.set(id, { key: r.key, tier: r.tier, classes: new Set(), cells: [] }).get(id)!;
    if (r.cls) m.classes.add(r.cls);
    m.cells.push(...r.cells);
  }
  const sets: PickSet[] = [];
  for (const m of merged.values()) {
    const slotOf = (c: PickCell) => (SET_SLOTS as readonly string[]).indexOf(c.variants[0]!.item.def.slot ?? '');
    const parts = [...new Set(m.cells)].sort((a, b) => slotOf(a) - slotOf(b) || a.ru.localeCompare(b.ru, 'ru'));
    if (new Set(parts.map(slotOf)).size < MIN_SET_PARTS) continue;
    const n = setNames(parts);
    sets.push({ key: m.key, ru: n.ru ?? n.en, en: n.en, tier: m.tier, classes: [...m.classes].sort((a, b) => SET_CLASSES.indexOf(a as never) - SET_CLASSES.indexOf(b as never)), parts });
  }
  return sets.sort((a, b) => a.tier - b.tier || classRank(a) - classRank(b) || a.ru.localeCompare(b.ru, 'ru'));
}

export type SetHit = { set: PickSet; parts: PickCell[] };

/**
 * Фильтр сетов: редкость и тир отбирают варианты частей. Поиск по названию сета (любой из 15 языков) оставляет все части, прошедшие
 * редкость и тир; иначе поиск идёт по частям (имя или id, как в filterCells) и остаются только совпавшие части.
 * Сет без подходящих частей пропадает. Порядок: тир, класс, название на языке lang; части — в порядке слотов.
 */
export function filterSets(sets: PickSet[], f: Omit<PickFilter, 'group'>, lang: Lang): SetHit[] {
  const q = f.query.trim().toLowerCase();
  const out: SetHit[] = [];
  for (const set of sets) {
    const byName = !!q && setSearchText(set).includes(q);
    const order = new Map(set.parts.map((c, i) => [c.key, i]));
    const parts = filterCells(set.parts, { ...f, query: byName ? '' : f.query, group: null }, lang)
      .sort((a, b) => order.get(a.key)! - order.get(b.key)!);
    if (parts.length) out.push({ set, parts });
  }
  return out.sort((a, b) => a.set.tier - b.set.tier || classRank(a.set) - classRank(b.set) ||
    cmp(pairText(a.set, lang), pairText(b.set, lang), lang));
}


/** Название предмета окна выбора на языке интерфейса: строка игры по ключу, иначе пара ru/en. */
export function itemLabel(p: PickableItem, lang: Lang): string {
  if (lang === 'ru') return p.ru;
  if (lang === 'en') return p.en;
  const s = p.def.nameKey != null ? locaText(p.def.nameKey, lang)?.replace(/<[^>]*>/g, '').trim() : undefined;
  return s || p.en;
}
/** Название ячейки окна выбора на языке интерфейса (по первому варианту). */
export const cellLabel = (c: PickCell, lang: Lang): string => (lang === 'ru' ? c.ru : lang === 'en' ? c.en : itemLabel(c.variants[0]!.item, lang));
const cmp = (a: string, b: string, lang: Lang) => a.localeCompare(b, langInfo(lang).locale);
