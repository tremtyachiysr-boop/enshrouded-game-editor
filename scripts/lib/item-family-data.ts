// Семейства предметов для окна выбора («Блоки», «Голова», «Здоровье» у еды…) из выгрузки игры.
// Источники:
//  1. меню крафта FbUiBundle.menu.crafting.recipes.trees: вкладка (group) → подраздел (set) → рецепты → предметы на выходе;
//  2. ItemInfo.tags (метки с названиями из ItemRegistryResource.itemTags): те же подразделы есть у предметов, которых нет в меню;
//  3. ItemRegistryResource.weaponCategories (категория оружия) — у оружия она есть всегда, подразделы меню у него грубее;
//  4. правила по слоту (Armour_Head …) и debugName — там, где в игре семейства нет (названия слотов в локализации игры нет).
// Результат компактный: families — таблица названий (индекс = порядок показа), items — id предмета → индекс семейства.
import { guidTextKey } from './fnv';
import type { DumpSource } from './dump-source';
import { GROUP_ORDER } from '../../src/core/data/groups';
import { SUB_TABLE, mapItem, subLabel, type Sub, type ItemFacts } from './item-groups';

export type FamilyDef = {
  /** Группа окна выбора (кнопка): ключ из GROUP_ORDER, без «Сетов». */
  group: string;
  ru: string;
  en: string;
  /** Вкладка меню крафта над подразделом («Мебель для уюта» над «Кровати»); у вкладки без подразделов — нет. */
  parentRu?: string;
  parentEn?: string;
};
export type FamilyData = { families: FamilyDef[]; items: Record<string, number> };

type Draft = Omit<FamilyDef, 'group'> & { key: string; sort: [number, number] };

/** Подразделы по слоту экипировки. loca — строка игры с названием слота (экран персонажа: «Голова», «Верхняя часть тела»…);
 *  ru/en — запасные, если строки в локализации не окажется. */
const SLOT_FAMILIES: Record<string, { loca?: number; ru: string; en: string; order: number }> = {
  Armour_Head: { loca: 3260434419, ru: 'Голова', en: 'Head', order: 0 },
  Armour_UpperBody: { loca: 2669139744, ru: 'Верхняя часть тела', en: 'Upper Body', order: 1 },
  Armour_Arms: { loca: 23706651, ru: 'Руки', en: 'Arms', order: 2 },
  Armour_LowerBody: { loca: 687859826, ru: 'Нижняя часть тела', en: 'Lower Body', order: 3 },
  Armour_Feet: { loca: 2954882674, ru: 'Ступни', en: 'Feet', order: 4 },
  Armour_Ring: { loca: 1386167737, ru: 'Кольцо', en: 'Ring', order: 5 },
  Shield: { ru: 'Щиты', en: 'Shields', order: 6 }, // имя заменяется названием из игры (метка «Щиты»), если найдётся
  Backpack: { loca: 977743583, ru: 'Заплечный мешок', en: 'Backpack', order: 8 },
  Glider: { loca: 1159819340, ru: 'Планеры', en: 'Gliders', order: 9 },
  HookShot: { loca: 239437521, ru: 'Крюк', en: 'Grappling Hook', order: 10 },
};
/** «Заклинания», «Питомцы» — строки игры. */
const SPELLS_LOCA = 1495678280, PETS_LOCA = 427999101;
/** Категории, где меню/метки игры к семействам не годятся (у коллекционных предметов метка «Ресурсы», у инструментов — «Мебель для уюта»). */
const NO_FAMILY = new Set(['Collectibles', 'Instrument', 'FishingRod', 'WeaponGem', 'Currency']);
/**
 * Порядок подразделов вкладки «Припасы» как в меню еды: сначала типы еды (в игре нельзя съесть две еды одного типа:
 * здоровье, выносливость, регенерации, урон), затем рыба, зелья, прочее. Слияние деревьев меню даёт тут неудобный порядок.
 */
const PREFERRED_SETS: Record<string, string[]> = {
  Припасы: ['Здоровье', 'Восстановление здоровья', 'Выносливость', 'Восстановление выносливости', 'Урон в ближнем бою', 'Магический урон',
    'Урон от кинжалов и в дальнем бою', 'Мана', 'Особая еда', 'Еда', 'Обычная рыба', 'Необычная рыба', 'Редкая рыба', 'Легендарная рыба',
    'Супы из эктоплазмы', 'Целебные зелья', 'Улучшенные зелья здоровья', 'Зелья маны', 'Улучшенные зелья маны', 'Противоядия',
    'Средство для выживания в Пелене', 'Бинты', 'Полезные объекты'],
};
/** Порядок категорий оружия: одноручное, двуручное, следопыт, маг (как вкладка «Оружие» меню). */
const WEAPON_ORDER = ['OneHandSword', 'OneHandAxe', 'OneHandClub', 'OneHandWeapon', 'GreatSword', 'TwoHandAxe', 'TwoHandHammer', 'TwoHandClub',
  'Dagger', 'RangedBow', 'RangedWand', 'RangedStaff', 'Throwable'];

export function buildItemFamilies(src: DumpSource): FamilyData {
  const ruLoca = src.loca('Ru_Ru');
  const enLoca = src.loca('En_Us');
  const label = (key: number | null | undefined): { ru: string; en: string } | null => {
    if (!key) return null;
    const ru = ruLoca[String(key)]?.trim(), en = enLoca[String(key)]?.trim();
    return ru && en ? { ru, en } : null;
  };
  const guidLabel = (guid: string | null | undefined) => (guid ? label(guidTextKey(guid)) : null);

  const registry = [...src.all('ItemRegistryResource')][0];
  const tagLabel = new Map<string, { ru: string; en: string } | null>(registry.itemTags.map((t: any) => [t.tagGuid, label(t.labelId.value)]));
  const weaponCat = new Map<string, { type: string; ru: string; en: string }>();
  for (const w of registry.weaponCategories) {
    const l = guidLabel(w.weaponCategory.locaTag);
    if (l) weaponCat.set(w.guid, { type: w.weaponCategory.categoryType, ...l });
  }

  const ui = [...src.all('FbUiBundle')].find((j) => j.menu?.crafting)!;
  const recipeOut = new Map<number, number[]>();
  for (const j of src.all('RecipeRegistryResource'))
    for (const r of j.recipes) recipeOut.set(r.recipeId.value, r.output.map((o: any) => o.item.value).filter((x: number) => x));

  // ── порядок вкладок и подразделов: сливаем деревья, самые полные первыми; новое — сразу после предыдущего соседа
  const trees: any[] = [...ui.menu.crafting.recipes.trees].sort((a, b) => b.groups.length - a.groups.length);
  const groupOrder: string[] = [];
  const setOrder = new Map<string, string[]>();
  const place = (list: string[], name: string, prev: string | null) => {
    if (list.includes(name)) return;
    const at = prev === null ? -1 : list.indexOf(prev);
    list.splice(at + 1, 0, name);
  };
  const gName = (g: any): string | null => guidLabel(g.label)?.ru ?? null;
  for (const t of trees) {
    let prevG: string | null = null;
    for (const g of t.groups) {
      const gn = gName(g);
      if (!gn) continue;
      place(groupOrder, gn, prevG);
      prevG = gn;
    }
  }
  // подразделы вкладки: сначала дерево, где их больше всего (там порядок самый полный), остальные дополняют
  const groupsByName = new Map<string, any[]>();
  for (const t of trees) for (const g of t.groups) {
    const gn = gName(g);
    if (gn) (groupsByName.get(gn) ?? groupsByName.set(gn, []).get(gn)!).push(g);
  }
  for (const [gn, gs] of groupsByName) {
    const sets: string[] = [];
    for (const g of [...gs].sort((a, b) => b.sets.length - a.sets.length)) {
      let prevS: string | null = null;
      for (const s of g.sets) {
        const sn = guidLabel(s.label)?.ru;
        if (!sn) continue;
        place(sets, sn, prevS);
        prevS = sn;
      }
    }
    const first = (PREFERRED_SETS[gn] ?? []).filter((n) => sets.includes(n));
    setOrder.set(gn, [...first, ...sets.filter((n) => !first.includes(n))]);
  }

  // ── подразделы меню: предмет → (вкладка, подраздел); при нескольких — самый ранний по порядку
  const drafts = new Map<string, Draft>();
  const draft = (g: { ru: string; en: string }, s0: { ru: string; en: string } | null): Draft => {
    const s = s0 && s0.ru !== g.ru ? s0 : null; // подраздел с названием вкладки («Животноводство/Животноводство») — это сама вкладка
    const key = `${g.ru}/${s?.ru ?? ''}`;
    let d = drafts.get(key);
    if (!d) {
      const gi = groupOrder.indexOf(g.ru);
      d = {
        key, ru: s ? s.ru : g.ru, en: s ? s.en : g.en, ...(s ? { parentRu: g.ru, parentEn: g.en } : {}),
        sort: [gi < 0 ? 999 : gi, s ? Math.max(0, (setOrder.get(g.ru) ?? []).indexOf(s.ru)) + 1 : 0],
      };
      drafts.set(key, d);
    }
    return d;
  };
  const better = (a: Draft | undefined, b: Draft): Draft => (!a || b.sort[0] < a.sort[0] || (b.sort[0] === a.sort[0] && b.sort[1] < a.sort[1]) ? b : a);
  // вкладка → категория предмета, которую игра для неё предполагает (groupDefinitions.itemCategoryFallback)
  const groupCategory = new Map<string, string>();
  for (const gd of ui.menu.crafting.groupDefinitions) {
    const l = tagLabel.get(gd.tagRef);
    if (l) groupCategory.set(l.ru, gd.itemCategoryFallback);
  }
  /**
   * Из нескольких кандидатов (место в меню, метка подраздела, метка вкладки) — тот, чья вкладка рассчитана на категорию
   * предмета (боеприпас — «Снаряды», а не «Припасы»); при равенстве — меню, затем метка подраздела, затем метка вкладки;
   * дальше самое раннее по порядку показа.
   */
  const pickFor = (cands: { d: Draft; src: number }[], cat: string): Draft | undefined => {
    const rank = (d: Draft) => { const c = groupCategory.get(d.key.split('/')[0]!); return c === undefined ? 1 : c === cat ? 0 : 2; };
    const cmp = (x: { d: Draft; src: number }, y: { d: Draft; src: number }) =>
      rank(x.d) - rank(y.d) || x.src - y.src || x.d.sort[0] - y.d.sort[0] || x.d.sort[1] - y.d.sort[1];
    return [...cands].sort(cmp)[0]?.d;
  };

  const fromMenu = new Map<number, Draft[]>();
  const tagToSet = new Map<string, Draft>(); // метка (guid) подраздела → подраздел меню с таким названием
  const labelToTag = new Map<string, string>(); // ru-название метки → guid (только метки с названием)
  for (const [guid, l] of tagLabel) if (l && !labelToTag.has(l.ru)) labelToTag.set(l.ru, guid);
  for (const t of trees) {
    for (const g of t.groups) {
      const gl = guidLabel(g.label);
      if (!gl) continue;
      for (const s of g.sets) {
        const sl = guidLabel(s.label);
        const d = draft(gl, sl);
        if (sl) {
          for (const [guid, l] of tagLabel) if (l?.ru === sl.ru) tagToSet.set(guid, better(tagToSet.get(guid), d));
        }
        for (const e of s.entries) for (const item of recipeOut.get(e.value) ?? []) (fromMenu.get(item) ?? fromMenu.set(item, []).get(item)!).push(d);
      }
    }
  }
  // метки вкладок (groupDefinitions.tagRef): предмет с такой меткой и без метки подраздела — в «вкладку целиком»
  const tagToGroup = new Map<string, Draft>();
  for (const gd of ui.menu.crafting.groupDefinitions) {
    const l = tagLabel.get(gd.tagRef);
    if (l) tagToGroup.set(gd.tagRef, draft(l, null));
  }

  // ── названия из игры для ручных правил
  const byLabel = (ru: string): { ru: string; en: string } | null => {
    const g = labelToTag.get(ru);
    return g ? tagLabel.get(g) ?? null : null;
  };
  const manual = (key: string, ru: string, en: string, group: string, order: number): Draft => {
    let d = drafts.get(key);
    if (!d) {
      const gi = groupOrder.indexOf(group);
      d = { key, ru, en, sort: [gi < 0 ? 999 : gi, 100 + order] };
      drafts.set(key, d);
    }
    return d;
  };
  const wards = byLabel('Обереги'), shields = byLabel('Щиты');
  const slotDraft = (slot: string, debugName: string): Draft | null => {
    const f = SLOT_FAMILIES[slot];
    if (!f) return null;
    if (slot === 'Shield' && /^Ward_/i.test(debugName) && wards) return manual('slot:Ward', wards.ru, wards.en, 'Броня', 7);
    const n = slot === 'Shield' && shields ? shields : label(f.loca) ?? f;
    return manual(`slot:${slot}`, n.ru, n.en, 'Броня', f.order);
  };

  const rawFood = manual('rule:rawFood', 'Ингредиенты', 'Ingredients', 'Припасы', 150); // своё название: категории у сырых продуктов в игре нет; слово «ингредиент» — из строк игры (готовка)
  const scrolls = manual('rule:scroll', 'Свитки', 'Scrolls', 'Припасы', 151);
  const spellName = label(SPELLS_LOCA) ?? { ru: 'Заклинания', en: 'Spells' };
  const spells = manual('rule:spell', spellName.ru, spellName.en, 'Снаряды', 50);
  // питомцы (кошки/собаки) и декоративные сосуды без рецепта (Distillery_Pot, Chemistry_Set) — ни в меню, ни в метках их нет
  const husbandry = drafts.get('Животноводство/'), petName = label(PETS_LOCA);
  const pets = husbandry && petName ? manual('rule:pet', petName.ru, petName.en, 'Животноводство', 1) : null;
  if (pets && husbandry) Object.assign(pets, { parentRu: husbandry.ru, parentEn: husbandry.en });
  const decorMisc = drafts.get('Декор/Разное') ?? null;
  const byName = (ru: string) => [...drafts.values()].find((x) => x.ru === ru) ?? null;
  const axes = byName('Топоры лесорубов'), picks = byName('Кирки');
  const rakes = manual('rule:rake', 'Грабли', 'Rakes', axes ? axes.key.split('/')[0]! : 'Главное', 99); // «Грабли» — название самого предмета в игре
  const resources = byLabel('Ресурсы'), terrain = byLabel('Материал ландшафта');
  const materials = resources ? draft(resources, null) : null;

  const items: Record<string, Draft> = {};
  for (const j of src.all('ItemInfo')) {
    const id: number = j.itemId.value;
    const dn: string = j.debugName ?? '';
    const cat: string = j.category;
    const slot: string = j.equipment?.slot ?? '';
    let d: Draft | null | undefined;
    // оружие (кроме метательного): категория оружия игры — точнее подразделов меню
    const wc = cat === 'Weapons' && !/Grenade|Bomb|Throwable/i.test(dn) ? weaponCat.get(j.weaponCategoryReference) : undefined;
    if (wc) {
      const o = WEAPON_ORDER.indexOf(wc.type);
      d = manual(`weapon:${wc.type}`, wc.ru, wc.en, 'Оружие', o < 0 ? 50 : o);
    }
    d ??= slotDraft(slot, dn);
    if (!d && !NO_FAMILY.has(cat)) {
      const cands = (fromMenu.get(id) ?? []).map((x) => ({ d: x, src: 0 }));
      for (const t of j.tags ?? []) {
        const s = tagToSet.get(t.tag);
        if (s && s.parentRu !== undefined) cands.push({ d: s, src: 1 });
        const g = tagToGroup.get(t.tag);
        if (g) cands.push({ d: g, src: 2 });
      }
      d = pickFor(cands, cat);
    }
    if (NO_FAMILY.has(cat)) d = undefined;
    if (!d) {
      if (/^Animal_Pet_(Cat|Dog)_\d/i.test(dn) && pets) d = pets;
      else if (/^Prop_Furniture_(Distillery_Pot|Chemistry_Set)_/i.test(dn) && decorMisc) d = decorMisc;
      else if (/^_?Food_.*raw/i.test(dn)) d = rawFood;
      else if (cat === 'Consumables' && /Scroll/i.test(dn)) d = scrolls;
      else if (cat === 'Ammunition' && j.ammunitionType === 'Spell') d = spells;
      else if (cat === 'Materials' && /TerrainMaterial/i.test(dn) && terrain) d = draft(terrain, null);
      else if (cat === 'Materials' && materials) d = materials;
    }
    // инструменты добычи (группа «Инструмент»): топоры, кирки, грабли — по виду, без «Главного»
    const tool = /^Tool_T\d_(Axe|Pickaxe|Rake)_/i.exec(dn)?.[1]?.toLowerCase();
    if (tool === 'axe' && axes) d = axes;
    else if (tool === 'pickaxe' && picks) d = picks;
    else if (tool === 'rake') d = rakes;
    if (d) items[String(id)] = d;
  }

  // ── новая структура (29.11): группа и подраздел каждого предмета — по правилам item-groups.ts поверх «старого» семейства
  const oldFam = (d: Draft | null | undefined) => (d ? (d.parentRu ? `${d.parentRu} > ${d.ru}` : d.ru) : '-');
  const oldEn = new Map<string, string>();
  for (const d of drafts.values()) if (!oldEn.has(d.ru)) oldEn.set(d.ru, d.en);
  // тип пищи: бафф слота Food с заменой (не отравление) → имя баффа; предмет → бафф через equipment.appliedBuff (как в item-info-data.ts)
  const foodType = new Map<number, string>();
  for (const R of src.all('BuffTypeCollectionResource'))
    for (const b of R.buffs ?? [])
      if (b.slot === 'Food' && b.applyType === 'ReplaceAtEnd' && !b.isFoodPoison) {
        const n = guidLabel(b.name);
        if (n) foodType.set(b.buffTypeId.value, n.ru);
      }
  const facts: (ItemFacts & { id: string })[] = [];
  for (const j of src.all('ItemInfo')) {
    const dn: string = j.debugName ?? '';
    const buff = j.equipment?.appliedBuff;
    const food = buff ? foodType.get(guidTextKey(buff)) : undefined;
    facts.push({ id: String(j.itemId.value), dn, category: j.category, ammoType: j.ammunitionType ?? '', fam: oldFam(items[String(j.itemId.value)]), ...(food ? { food } : {}) });
  }
  // как раньше: предмет без семейства в группе, где семейства есть, уходил в «Разное» (прежняя группа нужна правилам)
  const familied = new Set(facts.filter((f) => f.fam !== '-').map((f) => legacyGroup(f)));
  const subs = new Map<string, Sub & { order: number }>(); // «группа|ключ» → описание подраздела
  SUB_TABLE.forEach((s, order) => subs.set(`${s.group}|${s.key}`, { ...s, order }));
  const used = new Map<string, number>(); // «группа|ключ» → индекс
  const result: Record<string, string> = {};
  const missing: string[] = [];
  for (const f of facts) {
    const g = legacyGroup(f);
    const m = mapItem({ ...f, legacy: f.fam === '-' && g !== 'Misc' && familied.has(g) ? 'Misc' : g });
    if (!m) continue;
    const k = `${m[0]}|${m[1]}`;
    if (!subs.has(k)) { missing.push(`${k} (${f.dn})`); continue; } // служебные/тестовые предметы вне таблицы — без семейства (в окно не попадают; проверяет тест)
    used.set(k, 0);
    result[f.id] = k;
  }
  const keys = [...used.keys()].sort((a, b) => subs.get(a)!.order - subs.get(b)!.order);
  const index = new Map(keys.map((k, i) => [k, i]));
  const families: FamilyDef[] = keys.map((k) => {
    const sub = subs.get(k)!;
    const n = subLabel(sub, label, oldEn);
    const par = sub.parent ? (sub.parent.loca ? label(sub.parent.loca) : null) ?? { ru: sub.parent.ru, en: sub.parent.en } : null;
    return { group: sub.group, ru: n.ru, en: n.en, ...(par ? { parentRu: par.ru, parentEn: par.en } : {}) };
  });
  if (missing.length) console.log(`без подраздела в SUB_TABLE: ${missing.length} (${missing.slice(0, 5).join(", ")}…)`);
  for (const f of families) if (!GROUP_ORDER.includes(f.group)) throw new Error(`группа ${f.group} не в GROUP_ORDER`);
  return { families, items: Object.fromEntries(Object.entries(result).map(([id, k]) => [id, index.get(k)!])) };
}

/** Группа окна выбора до перестройки (прежнее правило groupOf) — нужна правилам item-groups.ts. */
function legacyGroup(f: { dn: string; category: string }): string {
  if (f.category === 'Ammunition' && !/^_?Ammo/i.test(f.dn)) return 'Bait';
  if (f.category === 'Weapons' && /Grenade|Bomb|Throwable/i.test(f.dn)) return 'Throwable';
  if (f.category === 'Consumables' && /Potion|Elixir/i.test(f.dn)) return 'Potions';
  if (/^Tool_T\d_(Axe|Pickaxe|Rake)_/i.test(f.dn)) return 'Tools';
  if (f.category === 'Tools' || f.category === 'Blueprints') return 'Misc';
  return f.category;
}
