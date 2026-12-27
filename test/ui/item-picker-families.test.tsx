// @vitest-environment jsdom
// Группы и подразделы окна выбора (структура 29.11): группа и подраздел каждого предмета — из данных игры (меню крафта, метки, слот,
// категория оружия) поверх правил scripts/lib/item-groups.ts; порядок кнопок — GROUP_ORDER.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { loadCatalog } from '../../src/core/data/catalog';
import { GROUP_ORDER, MISC_GROUP, SETS_GROUP, filterCells, groupPickable, pickableItems, sectionCells } from '../../src/core/data/pickable';
import { hasItemIcon } from '../../src/ui/character/item-view';
import { ItemPickerDialog } from '../../src/ui/item/ItemPickerDialog';
import { t } from '../../src/i18n';

afterEach(cleanup);
const cat = loadCatalog();
const pool = pickableItems(cat, hasItemIcon);
const cells = groupPickable(pool, cat);
const none = { query: '', rarity: null, tier: null };
const cellOf = (debugName: string) => cells.find((c) => c.variants.some((v) => v.members.some((m) => m.def.debugName === debugName)))!;
/** «Группа: блок > подраздел» по-русски/англ. (блока нет — «Группа: подраздел»). */
const famOf = (debugName: string, lang: 'ru' | 'en' = 'ru'): string => {
  const c = cellOf(debugName);
  const f = c.family === null ? null : cat.families[c.family]!;
  if (!f) return `${c.variants[0]!.item.group}: -`;
  const [n, p] = lang === 'ru' ? [f.ru, f.parentRu] : [f.en, f.parentEn];
  return `${f.group}: ${p ? `${p} > ` : ''}${n}`;
};
const groupOfName = (debugName: string) => cellOf(debugName).variants[0]!.item.group;

/** Выбирает пункт списка «Вид» по его надписи. */
const pickGroup = (dlg: HTMLElement, label: string) => {
  const sel = within(dlg).getByTestId('pick-category') as HTMLSelectElement;
  fireEvent.change(sel, { target: { value: [...sel.options].find((o) => o.textContent === label)!.value } });
};

describe('структура групп и подразделов (инварианты)', () => {
  it('порядок кнопок: Оружие, Снаряжение, Сеты, Снаряды, Припасы, Инструмент, Материалы, Строительство, Мебель и декор, Ферма, Коллекции, Разное', () => {
    expect(GROUP_ORDER).toEqual(['Weapons', 'Equipment', SETS_GROUP, 'Ammunition', 'Supplies', 'Tools', 'Materials', 'Building', 'Furnishing', 'Farm', 'Collections', MISC_GROUP]);
    expect(GROUP_ORDER.map((g) => t(`pgroup.${g}` as never, 'ru'))).toEqual(
      ['Оружие', 'Снаряжение', 'Сеты', 'Снаряды', 'Припасы', 'Инструмент', 'Материалы', 'Строительство', 'Мебель и декор', 'Ферма', 'Коллекции', 'Разное']);
  });

  it('у каждой ячейки группа из GROUP_ORDER и подраздел (семейство); «Прочего» нет', () => {
    expect(cells.length).toBeGreaterThan(2900); // после скрытия неполучаемых (29.11) — 2959
    for (const c of cells) {
      expect(GROUP_ORDER, c.ru).toContain(c.variants[0]!.item.group);
      expect(c.family, `${c.ru} ${c.variants[0]!.item.def.debugName}`).not.toBeNull();
      // группа ячейки совпадает с группой её семейства
      expect(cat.families[c.family!]!.group, c.ru).toBe(c.variants[0]!.item.group);
    }
    for (const g of GROUP_ORDER) if (g !== SETS_GROUP) expect(cells.some((c) => c.variants[0]!.item.group === g), g).toBe(true);
  });

  it('семейства идут в порядке групп (индекс = порядок показа), блоки родителей не перемешаны', () => {
    const rank = cat.families.map((f) => GROUP_ORDER.indexOf(f.group));
    expect(rank.every((r) => r >= 0)).toBe(true);
    expect(rank).toEqual([...rank].sort((a, b) => a - b));
    const furn = cat.families.filter((f) => f.group === 'Furnishing');
    // сначала мебель для уюта, потом декор
    const parents = furn.map((f) => f.parentRu);
    expect(parents.lastIndexOf('Мебель для уюта')).toBeLessThan(parents.indexOf('Декор'));
  });

  it('разные ячейки с одним именем не плодятся: имя встречается в двух группах только у разных по смыслу предметов', () => {
    const groups = new Map<string, Set<string>>();
    for (const c of cells) (groups.get(`${c.ru}|${c.en}`) ?? groups.set(`${c.ru}|${c.en}`, new Set()).get(`${c.ru}|${c.en}`)!).add(c.variants[0]!.item.group);
    const split = [...groups].filter(([, s]) => s.size > 1).map(([k]) => k).sort();
    // известные тёзки: котёл-компонент и котёл-декор, мицелий (ресурс / заросли), индигофера (ресурс / горшок), «Мираж» (песня / посох)
    expect(split).toEqual(['Индигофера|Indigo Plant', 'Котел|Cauldron', 'Мираж|Mirage', 'Мицелий|Mycelium']);
  });

  it('число ячеек по группам (данные build 27054636)', () => {
    const n = (g: string) => cells.filter((c) => c.variants[0]!.item.group === g).length;
    expect(Object.fromEntries(GROUP_ORDER.filter((g) => g !== SETS_GROUP).map((g) => [g, n(g)]))).toEqual({
      Weapons: 395, Equipment: 430, Ammunition: 146, Supplies: 216, Tools: 24, Materials: 289, Building: 409, Furnishing: 896, Farm: 110, Collections: 94, Misc: 56,
    });
  });

  it('контрольные предметы на своих местах', () => {
    expect(famOf('Tool_T2_Pickaxe_Copper_Deepwoods')).toBe('Tools: Кирки');
    // строительные инструменты и лейка — в «Инструментах» (решение пользователя 27.12.2026)
    expect(famOf('Tool_Quickbuilder_Hammer')).toBe('Tools: Строительные инструменты');
    expect(famOf('Tool_T3_Channelled_Water_Hose_Tool')).toBe('Tools: Строительные инструменты');
    expect(famOf('Tool_T1_WateringCan')).toBe('Tools: Садовые инструменты');
    expect(famOf('Tool_T0_Rake_Wooden')).toBe('Tools: Садовые инструменты');
    expect(famOf('Material_T1_Overgrowth_Ivy')).toBe('Building: Материал для зарослей');
    expect(famOf('Tool_Glider_T1')).toBe('Equipment: Планеры');
    expect(famOf('Lockpick_Ancient_T7')).toBe('Misc: Ключи и отмычки');
    expect(famOf('Key_Gold02_Castle')).toBe('Misc: Ключи и отмычки');
    expect(famOf('Material_T1_Fire_Fly_FishingBait')).toBe('Misc: Рыбалка > Наживка');
    expect(famOf('Prop_Decoration_Comfort2_T1_Bed')).toBe('Furnishing: Мебель для уюта > Кровати');
    expect(famOf('Animal_Pet_Cat_01_Black')).toBe('Farm: Животноводство > Питомцы');
    expect(famOf('Block_Roof_T3_Tarred_Straw')).toBe('Building: Блоки > Кровельные блоки');
    expect(famOf('Flower_Pot_Round_Large_Indigo')).toBe('Furnishing: Декор > Горшки для растений');
    expect(famOf('_Prop_Decoration_Boss_Trophy_Drak_Heavy_02_bronze')).toBe('Furnishing: Декор > Настенные трофеи');
    expect(famOf('T2_Seedling_Fruit_Strawberry')).toBe('Farm: Проростки > Фрукты');
    expect(famOf('Ammo_T4_Arrow_Bone_lvl27')).toBe('Ammunition: Стрелы');
    expect(famOf('Weapon_T4_2H_Staff_02')).toBe('Weapons: Магическое оружие > Посох');
    expect(famOf('Consumable_Potion_Mana_T7')).toMatch(/^Supplies: Зелья > /);
    expect(famOf('Food_T7_dish_meat_CabbageRolls')).toBe('Supplies: Еда > Мясо');
    // съедобное сырое — в подразделе своего типа пищи; в «Ингредиентах» — то, что едят не само по себе
    expect(famOf('Food_T1_raw_vegetable_Tomato')).toBe('Supplies: Еда > Овощ');
    expect(famOf('Food_T1_raw_bad_meat_WolfMeat')).toBe('Supplies: Ингредиенты');
    expect(famOf('Food_T3_processed_bad_Butter')).toBe('Supplies: Ингредиенты');
    expect(famOf('Material_T1_raw_dish_GrainSkewer')).toBe('Supplies: Ингредиенты');
  });

  it('контрольные группы: самоцвет → Оружие, молот → Инструменты, планер → Снаряжение, спелл → Снаряды, удочка → Разное, голова босса → Материалы > Трофеи, картина → Коллекции, стул → Мебель и декор', () => {
    const byCat = (c: string) => pool.find((p) => p.def.category === c)!;
    expect(byCat('WeaponGem').group).toBe('Weapons');
    expect(byCat('FishingRod').group).toBe(MISC_GROUP);
    expect(byCat('Instrument').group).toBe(MISC_GROUP);
    expect(byCat('AnimalFood').group).toBe('Farm');
    expect(byCat('Collectibles').group).toBe('Collections');
    const spell = pool.find((p) => /^_?Ammo/i.test(p.def.debugName) && /Fire/i.test(p.def.debugName) && cat.families[p.family!]?.ru === 'Заклинания')!;
    expect(spell.group).toBe('Ammunition');
    const trophy = pool.find((p) => p.def.category === 'Materials' && /Trophy/i.test(p.def.debugName))!;
    expect(famOfPool(trophy.def.id)).toBe('Materials: Трофеи');
    const painting = pool.find((p) => /^Collection_paintings/i.test(p.def.debugName))!;
    expect(painting.group).toBe('Collections');
    const chair = pool.find((p) => /^Prop_Decoration_Comfort\d_T\d_Chair/i.test(p.def.debugName))!;
    expect(chair.group).toBe('Furnishing');
    expect(groupOfName('Tool_Quickbuilder_Hammer')).toBe('Tools');
    expect(groupOfName('Tool_Glider_T1')).toBe('Equipment');
  });

  it('названия слотов брони и «Заклинания» — строки игры (англ. тоже)', () => {
    expect(famOf('Armor_T4_Mage_BattleWand_Helmet', 'en')).toBe('Equipment: Armor > Head');
    expect(famOf('Backpack_T0', 'en')).toBe('Equipment: Backpack');
    expect(famOf('Food_T6_dish_hydration_CoffeeBlack', 'en')).toBe('Supplies: Food > Liquid');
    expect(famOf('Block_Roof_T3_Tarred_Straw', 'en')).toBe('Building: Blocks > Roof Blocks');
    // «Снаряды» — два подраздела без деления: «Стрелы» и «Заклинания» (решение 29.11)
    expect(cat.families.filter((f) => f.group === 'Ammunition').map((f) => [f.ru, f.en])).toEqual([['Стрелы', 'Arrows'], ['Заклинания', 'Spells']]);
    expect(cat.families.find((f) => f.group === 'Furnishing' && f.ru === 'Кровати')!.parentEn).toBe('Comfort Furniture');
  });

  it('снаряжение: слот брони — голова, кольцо, щиты, обереги, заплечный мешок', () => {
    expect(famOf('Armor_T4_Mage_BattleWand_Helmet')).toBe('Equipment: Броня > Голова');
    expect(famOf('Ring_T1_Ring_of_Mana')).toBe('Equipment: Кольцо');
    expect(famOf('Shield_T3_Tank')).toBe('Equipment: Щиты');
    expect(famOf('Ward_T4_Loot')).toBe('Equipment: Обереги');
    expect(famOf('Backpack_T0')).toBe('Equipment: Заплечный мешок');
  });

  it('еда — по типам пищи игры (имя баффа); отладочный чертёж и картинки сундуков-наград скрыты', () => {
    expect(famOf('Food_T6_dish_hydration_CoffeeBlack')).toBe('Supplies: Еда > Жидкость');
    expect(famOf('Food_T3_dish_grain_baked_FlatBread')).toBe('Supplies: Еда > Зерновой продукт');
    expect(famOf('Food_T3_dish_egg_boiled_BirdEggs')).toBe('Supplies: Еда > Яйцо');
    expect(famOf('Food_T3_raw_egg_BirdEggs')).toBe('Supplies: Еда > Яйцо');
    // шашлык «из мяса и грибов» — тип по второму продукту
    expect(famOf('Food_T1_dish_mushroom_MushroomSkewer')).toBe('Supplies: Еда > Гриб');
    expect(pool.some((p) => p.def.debugName === '_Blueprint_Voxel_Debug_buildingmaterials')).toBe(false);
    expect(pool.some((p) => /^quest_reward_icon_/.test(p.def.debugName))).toBe(false);
  });

  it('«Инструменты»: топоры, кирки, садовые (грабли, лейка) и строительные инструменты; улучшенных нет', () => {
    const tools = pool.filter((p) => p.group === 'Tools').map((p) => p.def.debugName);
    expect(tools.every((n) => /^Tool_T\d_(Axe|Pickaxe|Rake)_/.test(n) || /^Tool_(Quickbuilder_Hammer|Building_(Overgrowth|Decay|Screwdriver)|T3_Channelled_Water_Hose_Tool|T1_WateringCan)$/.test(n))).toBe(true);
    for (const n of ['Tool_Quickbuilder_Hammer', 'Tool_Building_Overgrowth', 'Tool_Building_Decay', 'Tool_Building_Screwdriver', 'Tool_T3_Channelled_Water_Hose_Tool', 'Tool_T1_WateringCan']) expect(tools, n).toContain(n);
    expect(sectionCells(filterCells(cells, { ...none, group: 'Tools' }, 'ru')).map((x) => cat.families[x.family!]!.ru)).toEqual(['Топоры лесорубов', 'Кирки', 'Садовые инструменты', 'Строительные инструменты']);
  });

  it('sectionCells: порядок таблицы, внутри подраздела — по имени (у еды блюда раньше сырого); одно семейство — не делится', () => {
    const eq = filterCells(cells, { ...none, group: 'Equipment' }, 'ru');
    const s = sectionCells(eq);
    expect(s.map((x) => cat.families[x.family!]!.ru)).toEqual(['Голова', 'Верхняя часть тела', 'Руки', 'Нижняя часть тела', 'Ступни', 'Кольцо', 'Щиты', 'Обереги', 'Заплечный мешок', 'Планеры', 'Крюк']);
    expect(s.reduce((n, x) => n + x.cells.length, 0)).toBe(eq.length);
    for (const sec of s) for (let i = 1; i < sec.cells.length; i++) expect(sec.cells[i - 1]!.ru.localeCompare(sec.cells[i]!.ru, 'ru')).toBeLessThanOrEqual(0);
    // «Прочего» нет нигде
    for (const g of GROUP_ORDER.filter((x) => x !== SETS_GROUP)) {
      const secs = sectionCells(filterCells(cells, { ...none, group: g }, 'ru'));
      expect(secs.filter((x) => x.family === null), g).toEqual([]);
    }
    // у еды подразделы — 12 типов пищи по порядку, потом зелья … ингредиенты
    const food = sectionCells(filterCells(cells, { ...none, group: 'Supplies' }, 'ru')).map((x) => cat.families[x.family!]!.ru);
    expect(food.slice(0, 12)).toEqual(['Мясо', 'Фрукт', 'Жидкость', 'Сладость', 'Зерновой продукт', 'Гриб', 'Овощ', 'Трава', 'Яйцо', 'Ночное растение', 'Рыба', 'Прилив сил']);
    expect(food.at(-1)).toBe('Ингредиенты');
    // внутри типа — сначала блюда, потом сырое (каждая часть по имени): «Яйцо» — Вареные яйца, затем Яйца
    const sup = sectionCells(filterCells(cells, { ...none, group: 'Supplies' }, 'ru'));
    const egg = sup.find((x) => cat.families[x.family!]!.ru === 'Яйцо')!;
    expect(egg.cells.map((c) => c.ru)).toEqual(['Вареные яйца', 'Яйца']);
    const veg = sup.find((x) => cat.families[x.family!]!.ru === 'Овощ')!.cells;
    const raw = veg.map((c) => c.variants.every((v) => /_raw_/i.test(v.item.def.debugName)));
    expect(raw.indexOf(true)).toBeGreaterThan(0);
    expect(raw.slice(raw.indexOf(true)).every(Boolean)).toBe(true);
    // семейство одно (только кольца) — подразделов нет
    expect(sectionCells(filterCells(cells, { ...none, group: 'Equipment', query: 'Кольцо малой маны' }, 'ru'))).toEqual([]);
  });
});

const famOfPool = (id: number): string => {
  const f = cat.familyOf(id);
  return f === undefined ? '-' : `${cat.families[f]!.group}: ${cat.families[f]!.ru}`;
};

describe('окно: группы и подразделы', { timeout: 30000 }, () => {
  const open = (lang: 'ru' | 'en' = 'ru') => {
    const onConfirm = vi.fn();
    render(<ItemPickerDialog open cat={cat} lang={lang} onConfirm={onConfirm} onClose={() => {}} />);
    return { dlg: screen.getByRole('dialog'), onConfirm };
  };

  it('кнопки групп идут по порядку: Все, Оружие … Разное', () => {
    const { dlg } = open();
    const cats = dlg.querySelector('[data-testid="pick-category"]')!;
    expect([...cats.querySelectorAll('option')].map((b) => b.textContent)).toEqual(
      ['Все', 'Оружие', 'Снаряжение', 'Сеты', 'Снаряды', 'Припасы', 'Инструмент', 'Материалы', 'Строительство', 'Мебель и декор', 'Ферма', 'Коллекции', 'Разное']);
  });

  it('«Все» — общая сетка, в группе — подразделы с заголовками', () => {
    const { dlg } = open();
    expect(within(dlg).getByTestId('pick-grid')).toBeTruthy();
    expect(within(dlg).queryByTestId('pick-sections')).toBeNull();
    fireEvent.change(within(dlg).getByTestId('pick-category'), { target: { value: 'Equipment' } });
    expect(within(dlg).queryByTestId('pick-grid')).toBeNull();
    const secs = within(within(dlg).getByTestId('pick-sections')).getAllByTestId('pick-section');
    expect(secs.map((s) => s.querySelector('.kit-heading__text')!.textContent)).toEqual(expect.arrayContaining(['Голова', 'Кольцо', 'Щиты', 'Заплечный мешок']));
    expect(secs[0]!.querySelector('.kit-heading__text')!.textContent).toBe('Голова');
    expect(secs[0]!.querySelectorAll('button.item-slot').length).toBeGreaterThan(10);
    fireEvent.change(within(dlg).getByTestId('pick-category'), { target: { value: '' } });
    expect(within(dlg).getByTestId('pick-grid')).toBeTruthy();
  });

  it('«Мебель и декор» — одна кнопка: сначала мебель для уюта, затем декор (блок справа от заголовка); англ. названия', () => {
    const { dlg } = open('en');
    pickGroup(dlg, 'Furniture & Decor');
    const secs = within(dlg).getAllByTestId('pick-section');
    const asides = secs.map((s) => s.querySelector('.kit-heading__aside')?.textContent);
    expect(asides[0]).toBe('Comfort Furniture');
    expect(asides[asides.length - 1]).toBe('Decorative');
    expect(asides.lastIndexOf('Comfort Furniture')).toBeLessThan(asides.indexOf('Decorative'));
    const beds = secs.find((s) => s.querySelector('.kit-heading__text')!.textContent === 'Beds')!;
    expect(beds.querySelector('.kit-heading__aside')!.textContent).toBe('Comfort Furniture');
  });

  it('«Припасы»: блок «Еда» справа от заголовка (англ.)', () => {
    const { dlg } = open('en');
    pickGroup(dlg, 'Supplies');
    const liquid = within(dlg).getAllByTestId('pick-section').find((s) => s.querySelector('.kit-heading__text')!.textContent === 'Liquid')!;
    expect(liquid.querySelector('.kit-heading__aside')!.textContent).toBe('Food');
  });

  it('поиск в группе оставляет только подразделы с совпадениями; выбор предмета и подтверждение работают', () => {
    const { dlg, onConfirm } = open();
    fireEvent.change(within(dlg).getByTestId('pick-category'), { target: { value: 'Equipment' } });
    fireEvent.change(within(dlg).getAllByRole('combobox')[0]!, { target: { value: 'мех' } });
    const secs = within(dlg).getAllByTestId('pick-section');
    expect(secs.length).toBeGreaterThan(1);
    expect(secs.length).toBeLessThan(11);
    const target = cellOf('Armor_T4_Mage_BattleWand_Helmet');
    expect(target.family).not.toBeNull();
    // выбираем первую ячейку первого подраздела: либо сразу предмет, либо через список вариантов
    fireEvent.click(secs[0]!.querySelectorAll('button.item-slot')[0]!);
    const variants = within(dlg).queryByTestId('pick-variants');
    if (variants) fireEvent.click(within(variants).getAllByRole('button')[0]!);
    fireEvent.click(within(dlg).getByRole('button', { name: t('inv.pick.add', 'ru') }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it('поиск с одним семейством в группе — обычная сетка', () => {
    const { dlg } = open();
    fireEvent.change(within(dlg).getByTestId('pick-category'), { target: { value: 'Equipment' } });
    fireEvent.change(within(dlg).getAllByRole('combobox')[0]!, { target: { value: 'Кольцо малой маны' } });
    expect(within(dlg).queryByTestId('pick-sections')).toBeNull();
    expect(within(dlg).getByTestId('pick-grid')).toBeTruthy();
  });
});

describe('неполучаемые предметы скрыты (анализ 29.11)', () => {
  it('нет в окне: ложные двери, трофеи мародёров, служебные, улучшенные строительные инструменты; оставлены DLC, огород, питомцы', () => {
    const names = new Set(pool.map((p) => p.def.debugName));
    for (const n of ['Base_Door_Secret_Wood_Fake', 'Prop_Storage_16_T0_Box_DISABLED', 'Z_Prop_NPC_BlowPipe_LATER', 'Prop_Logic_Sound', 'Tool_Quickbuilder_Hammer_Improved', 'Tool_Building_Overgrowth_Improved', 'Tool_Building_Decay_Improved'])
      expect(names.has(n), n).toBe(false);
    for (const n of ['Prop_Decoration_Comfort5_DLC_Supporter_Mage_Throne', 'Tool_Quickbuilder_Hammer', 'Prop_Decoration_Farmbed_01a', 'Animal_Pet_Cat_01_Black', 'Animal_Pet_Piglet_01_CozyWinterDLC', '_Prop_Decoration_Boss_Trophy_Scavenger_Desert_Heavy_04_gold', 'Block_Cozy_Wallpaper_WinterSeason01_DLC', 'Tool_T2_Pickaxe_Copper_Deepwoods', 'Block_T1_Wood_Rough_CRAFTING'])
      expect(names.has(n), n).toBe(true);
  });
});

describe('список неполучаемых предметов', () => {
  it('каждое имя из unobtainable-items.json есть в каталоге (ловит переименования после патча)', async () => {
    const list = (await import('../../src/data/unobtainable-items.json')).default as string[];
    const have = new Set([...cat.items.values()].map((d) => d.debugName));
    expect(list.filter((n) => !have.has(n))).toEqual([]);
  });
});
