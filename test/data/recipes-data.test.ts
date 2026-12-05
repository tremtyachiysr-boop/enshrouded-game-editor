// Данные рецептов (src/data/recipes.json): сверка с выгрузкой build 26430625 и проверка актуальности
import { describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { recipeData as d, stationOf } from '../../src/core/rules/recipes';

const cat = loadCatalog();

describe('recipes.json', () => {
  it('2513 видимых рецептов (реестр минус служебные), 743 флага, 42 станции', () => {
    expect(d.recipes.length).toBe(2513);
    expect(d.flags.length).toBe(743);
    expect(d.stations.length).toBe(42);
  });
  it('служебных нет: улучшения сундуков, пережарка, уровни Пламени, алтарь', () => {
    const names = d.recipes.map((r) => r.name);
    expect(names.some((n) => /^Flame_Level_|^FlameAltar_HomeBase_Upgrade|_Overcooked$|Prop_Storage_(Upgrade|Enchant)_to/i.test(n))).toBe(false);
  });
  it('флаги уровня Пламени редактор не трогает', () => {
    const fl = new Set(cat.stats.flameFlags);
    expect(d.flags.some(([id]) => fl.has(id))).toBe(false);
  });
  it('все результаты и ингредиенты — живые предметы каталога с названием (нет удалённых и тестовых)', () => {
    const ids = new Set<number>();
    for (const r of d.recipes) {
      for (const o of r.out) ids.add(o.item);
      for (const i of r.input) if (i.item !== undefined) ids.add(i.item);
    }
    for (const items of Object.values(d.categories)) for (const i of items) ids.add(i);
    for (const id of ids) {
      const it = cat.items.get(id);
      expect(it, String(id)).toBeDefined();
      expect(it!.debugName).not.toMatch(/^ZZ|deprec|depric/i);
      expect(cat.text(it!.nameKey!, 'ru'), it!.debugName).toBeTruthy();
    }
  });
  it('флаг лежит в знаниях игрока и/или мира; маска не пустая', () => {
    for (const [, mask, where] of d.flags) {
      expect(mask).toBeGreaterThan(0);
      expect([1, 2, 3]).toContain(where);
    }
    expect(d.flags.filter((f) => f[2] === 3).length).toBe(730);
  });
  it('у каждого рецепта есть станция с названием; ремесло в инвентаре — станция 0', () => {
    for (const r of d.recipes) expect(stationOf(r.station)?.ru, r.name).toBeTruthy();
    expect(d.recipes.filter((r) => r.station === 0).length).toBe(57);
    expect(stationOf(1103055054)?.ru).toBe('Кузнец');
  });
  it('пример: древний серый камень — ингредиенты и количество как в реестре', () => {
    const r = d.recipes.find((x) => x.name === 'Block_T7_Ancient_Gray_Stone')!;
    expect(r.out).toEqual([{ item: 2060473756, count: 100 }]);
    expect(r.input).toEqual([{ item: 3516499926, count: 2 }, { item: 2851443310, count: 5 }, { item: 631520303, count: 3 }]);
  });
  it('событийные — с пометкой, ступени заклинаний — с диапазоном Пламени', () => {
    expect(d.recipes.find((r) => r.name === 'Craft_Weapon_T2_1H_SwordEpic_chineseNewYear_01')?.event).toBe(true);
    const mana2 = d.recipes.find((r) => r.name === 'Ammo_Spell_T1_ManaLeechBeam_Channel_Eternal')!;
    expect([mana2.flame, mana2.flameMax]).toEqual([2, 2]);
    expect(d.recipes.filter((r) => r.event).length).toBe(49);
  });
});
