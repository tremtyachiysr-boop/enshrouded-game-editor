import { readFileSync } from 'node:fs';
import { beforeAll, describe, expect, it } from 'vitest';
import { SANDBOX_CHARACTER } from '../paths';
import { loadCatalog } from '../../src/core/data/catalog';
import type { CharacterData } from '../../src/core/save/character-view';
import type { KnowledgeBlock } from '../../src/core/save/knowledge-view';
import { openCharacter } from '../open-save';
import { earnedPoints } from '../../src/core/rules/skill-budget';
import {
  achievementsTriggered, canRemoveSource, listPointSources, planGrant, setPointSource,
} from '../../src/core/rules/skill-points';

const cat = loadCatalog();
let ch: CharacterData;
let kn: KnowledgeBlock;
const total = (k: KnowledgeBlock) => earnedPoints(1, k, cat).total;
const withIds = (k: KnowledgeBlock, ids: number[]) => ids.reduce((a, id) => setPointSource(a, id, true, cat), k);

beforeAll(async () => {
  const doc = await openCharacter(new Uint8Array(readFileSync(SANDBOX_CHARACTER)), cat);
  ch = doc.character;
  kn = doc.knowledge;
});

describe('listPointSources / setPointSource', () => {
  it('песочница: 4 Корня и 3 Колодца найдены, всего 78', () => {
    const s = listPointSources(kn, cat);
    expect(s.length).toBe(78);
    expect(s.filter((x) => x.found && x.kind === 'root').length).toBe(4);
    expect(s.filter((x) => x.found && x.kind === 'well').length).toBe(3);
  });
  it('включить и выключить: возврат к исходным записям, исходный блок не меняется', () => {
    const snapshot = JSON.stringify(kn);
    const id = listPointSources(kn, cat).find((x) => !x.found)!.id;
    const on = setPointSource(kn, id, true, cat);
    expect(on.entries.at(-1)).toEqual({ id, value: 1 });
    expect(on.entries.length).toBe(kn.entries.length + 1);
    expect(setPointSource(on, id, true, cat).entries.length).toBe(on.entries.length); // идемпотентно
    expect(setPointSource(on, id, false, cat)).toEqual(kn);
    expect(JSON.stringify(kn)).toBe(snapshot);
  });
  it('запись со value 0 считается не найденной и поднимается до 1 на месте', () => {
    const id = listPointSources(kn, cat).find((x) => !x.found)!.id;
    const zero: KnowledgeBlock = { ...kn, entries: [{ id, value: 0 }, ...kn.entries] };
    expect(listPointSources(zero, cat).find((x) => x.id === id)!.found).toBe(false);
    expect(setPointSource(zero, id, true, cat).entries[0]).toEqual({ id, value: 1 });
  });
  it('неизвестный id — ошибка', () => {
    expect(() => setPointSource(kn, 12345, true, cat)).toThrow();
  });
});

describe('planGrant', () => {
  it('+15 очков: ровно 15, ни один регион не завершается', () => {
    const p = planGrant(kn, 15, cat);
    expect(p.added).toBe(15);
    expect(p.achievements).toEqual([]);
    const after = withIds(kn, p.ids);
    expect(total(after) - total(kn)).toBe(15);
    expect(achievementsTriggered(kn, after, cat)).toEqual([]);
    expect(p.ids.length).toBeLessThanOrEqual(7);
  });
  it('+114 (больше недостающего 101: берётся всё): все флаги и 7 достижений регионов', () => {
    const p = planGrant(kn, 114, cat);
    expect(p.added).toBe(101);
    expect(p.ids.length).toBe(78 - 7);
    expect(p.achievements.filter((a) => a.includes('all_Shroudroots_Biome')).length).toBe(7);
    expect(total(withIds(kn, p.ids))).toBe(114);
  });
  it('больше недостающего — максимум', () => {
    expect(planGrant(kn, 1000, cat).added).toBe(101);
  });
  it('не берёт флаг «первого Колодца» без Колодцев у игрока', () => {
    const empty: KnowledgeBlock = { version: kn.version, entries: [] };
    const first = cat.knowledge.skillPointFlags.find((f) => f.achievement)!.id;
    const p = planGrant(empty, 9, cat);
    expect(p.ids).not.toContain(first);
    expect(p.achievements).toEqual([]);
    expect(p.added).toBe(9);
  });
  it('0 очков — пустой план', () => {
    expect(planGrant(kn, 0, cat)).toEqual({ ids: [], added: 0, achievements: [] });
  });
});

describe('achievementsTriggered / canRemoveSource', () => {
  it('регион завершается последним флагом', () => {
    const r = cat.knowledge.regions[2]!;
    const empty: KnowledgeBlock = { version: 0, entries: [] };
    const almost = withIds(empty, r.requiredFlags.slice(1));
    expect(achievementsTriggered(empty, almost, cat)).toEqual([]);
    const done = withIds(almost, r.requiredFlags.slice(0, 1));
    expect(achievementsTriggered(almost, done, cat)).toEqual([r.achievementId]);
  });
  it('нельзя снять источник, если очков уже потрачено больше', () => {
    const found = listPointSources(kn, cat).find((x) => x.found)!;
    expect(canRemoveSource(kn, ch.skills, found.id, ch.level, cat)).toBe(false); // песочница потратила всё
    expect(canRemoveSource(kn, ch.skills, found.id, ch.level + 20, cat)).toBe(true);
  });
});
