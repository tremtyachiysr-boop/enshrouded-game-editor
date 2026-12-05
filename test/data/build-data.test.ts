import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { POINT_SOURCES } from '../paths';
import { loadCatalog } from '../../src/core/data/catalog';
import ruRaw from '../../src/data/loca.ru.json';
import enRaw from '../../src/data/loca.en.json';
import itemsRaw from '../../src/data/items.json';
import skillRaw from '../../src/data/skilltree.json';
import uiRaw from '../../src/data/skilltree-ui.json';
import knowRaw from '../../src/data/knowledge.json';
import statsUiRaw from '../../src/data/stats-ui.json';
import itemInfoRaw from '../../src/data/item-info.json';
import type { ItemDef, ItemInfoData, KnowledgeDef, SkillNodeDef } from '../../src/core/data/types';

const cat = loadCatalog();

describe('items', () => {
  it('4386 записей', () => {
    expect(cat.items.size).toBe(4386);
  });
  it('Material_T5_Night_Blackflower: id из выгрузки', () => {
    const it = [...cat.items.values()].find((i) => i.debugName === 'Material_T5_Night_Blackflower');
    expect(it?.id).toBe(310580024);
    expect(it?.maxStack).toBe(250);
    expect(it?.rarity).toBe('Uncommon');
    expect(it?.levelMin).toBe(33);
    expect(cat.text(it!.nameKey!, 'ru')).toBe('Стапелия звездная');
  });
  it('>= 97% ключей имён/описаний имеют текст в обоих языках', () => {
    let total = 0;
    let hit = 0;
    for (const i of cat.items.values()) {
      for (const k of [i.nameKey, i.descKey]) {
        if (k === undefined) continue;
        total++;
        if (cat.text(k, 'ru') !== undefined && cat.text(k, 'en') !== undefined) hit++;
      }
    }
    expect(hit / total).toBeGreaterThanOrEqual(0.97);
  });
});

describe('skilltree', () => {
  const nodes = [...cat.skillNodes.values()];
  it('243 узла, 12 корней', () => {
    expect(nodes.length).toBe(243);
    expect(nodes.filter((n) => n.type === 'Root').length).toBe(12);
  });
  it('у каждого узла есть текст имени и описания RU и EN', () => {
    for (const n of nodes) {
      for (const k of [n.nameKey, n.descKey]) {
        expect(cat.text(k, 'ru'), `ru ${n.id}`).toBeTruthy();
        expect(cat.text(k, 'en'), `en ${n.id}`).toBeTruthy();
      }
    }
  });
  it('каждая связь отражена у обоих концов', () => {
    let count = 0;
    for (const n of nodes) {
      for (const o of n.links) {
        count++;
        expect(cat.skillNodes.get(o)!.links, `${n.id}<->${o}`).toContain(n.id);
      }
    }
    expect(count).toBeGreaterThan(0);
  });
});

describe('knowledge', () => {
  const src = JSON.parse(readFileSync(POINT_SOURCES, 'utf8'));
  const flags = cat.knowledge.skillPointFlags;
  it('60 по 1 очку и 18 по 3, совпадают с источниками', () => {
    const one = flags.filter((f) => f.points === 1).map((f) => f.id).sort((a, b) => a - b);
    const three = flags.filter((f) => f.points === 3).map((f) => f.id).sort((a, b) => a - b);
    expect(one.length).toBe(60);
    expect(three.length).toBe(18);
    expect(one).toEqual([...src.shroudRoots_1pt].sort((a: number, b: number) => a - b));
    expect(three).toEqual([...src.elixirWells_3pt].sort((a: number, b: number) => a - b));
  });
});

describe('loca', () => {
  it('содержит только ключи, на которые ссылаются каталоги', () => {
    const used = new Set<string>();
    for (const i of itemsRaw as ItemDef[]) {
      if (i.nameKey !== undefined) used.add(String(i.nameKey));
      if (i.descKey !== undefined) used.add(String(i.descKey));
    }
    for (const n of skillRaw as SkillNodeDef[]) {
      used.add(String(n.nameKey));
      used.add(String(n.descKey));
      if (n.perLevelKey !== undefined) used.add(String(n.perLevelKey));
    }
    for (const h of uiRaw.classHints) used.add(String(h.labelKey));
    for (const k of Object.values(statsUiRaw as Record<string, number>)) used.add(String(k)); // подписи экрана «Характеристики»
    // подсказка предмета: подписи строк характеристик, названия и описания перков, типы урона
    const info = itemInfoRaw as unknown as ItemInfoData;
    for (const k of Object.values(info.dmgTypes)) used.add(String(k));
    for (const p of Object.values(info.perks)) {
      for (const k of [p.n, p.d, ...(p.u ?? []).map((r) => r[0])]) if (k !== undefined) used.add(String(k));
    }
    for (const i of Object.values(info.items)) for (const r of i.u ?? []) used.add(String(r[0]));
    // тип пищи: подпись «Тип» и названия типов («Мясо»…)
    used.add(String(info.foodTypeLabel));
    for (const i of Object.values(info.items)) if (i.f !== undefined) used.add(String(i.f));
    void (knowRaw as KnowledgeDef);
    for (const raw of [ruRaw, enRaw] as Record<string, string>[]) {
      for (const k of Object.keys(raw)) expect(used.has(k), k).toBe(true);
    }
  });
});

describe('knowledge: регионы и виды флагов', () => {
  const flags = cat.knowledge.skillPointFlags;
  const regions = cat.knowledge.regions;
  it('kind соответствует очкам; один флаг с достижением «первый Колодец»', () => {
    for (const f of flags) expect(f.kind).toBe(f.points === 1 ? 'root' : 'well');
    const ach = flags.filter((f) => f.achievement);
    expect(ach.length).toBe(1);
    expect(ach[0]!.kind).toBe('well');
    expect(ach[0]!.id).toBe(1697963061);
    expect(ach[0]!.achievement).toBe('Achievement_Wells_defeated_1st_Well_Shroudroot');
  });
  it('7 регионов с именами и достижениями', () => {
    expect(regions.map((r) => r.id)).toEqual([1, 2, 3, 4, 5, 6, 7]);
    expect(regions.map((r) => r.nameRu)).toEqual(['Земли источников', 'Разгульный лес', 'Нагорья кочевника',
      'Хворостовые пустоши', 'Альбаневские вершины', 'Бухта дымчатых вод', 'Колыбель Пламени']);
    expect(regions[0]!.achievementId).toBe('Achievement_Wells_defeated_all_Shroudroots_Biome01');
    expect(regions[6]!.nameEn).toBe("Cinder's Cradle");
  });
  it('каждый флаг не более чем в одном регионе; region совпадает с requiredFlags', () => {
    const seen = new Map<number, number>();
    for (const r of regions) {
      for (const id of r.requiredFlags) {
        expect(seen.has(id), `флаг ${id} в двух регионах`).toBe(false);
        seen.set(id, r.id);
      }
    }
    for (const f of flags) expect(f.region).toBe(seen.get(f.id) ?? null);
  });
  it('состав регионов (корни/колодцы/флаги) и 3 Корня без региона', () => {
    const shape = regions.map((r) => {
      const fl = r.requiredFlags.map((id) => flags.find((f) => f.id === id)!);
      return [fl.filter((f) => f.kind === 'root').length, fl.filter((f) => f.kind === 'well').length, fl.length];
    });
    expect(shape).toEqual([[8, 3, 11], [8, 3, 11], [6, 3, 9], [8, 4, 12], [9, 2, 11], [6, 3, 9], [12, 0, 12]]);
    const none = flags.filter((f) => f.region === null);
    expect(none.length).toBe(3);
    expect(none.every((f) => f.kind === 'root')).toBe(true);
  });
});
