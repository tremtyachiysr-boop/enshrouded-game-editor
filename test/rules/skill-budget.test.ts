import { readFileSync } from 'node:fs';
import { beforeAll, describe, expect, it } from 'vitest';
import { SANDBOX_CHARACTER } from '../paths';
import { loadCatalog } from '../../src/core/data/catalog';
import type { CharacterData, SkillEntry } from '../../src/core/save/character-view';
import type { KnowledgeBlock } from '../../src/core/save/knowledge-view';
import { openCharacter } from '../open-save';
import {
  canDecrease, canIncrease, earnedPoints, refundAll, resetToLegal, setLevel, spentPoints, validateTree,
} from '../../src/core/rules/skill-budget';

const cat = loadCatalog();
let ch: CharacterData;
let kn: KnowledgeBlock;
let earned: number;

beforeAll(async () => {
  const doc = await openCharacter(new Uint8Array(readFileSync(SANDBOX_CHARACTER)), cat);
  ch = doc.character;
  kn = doc.knowledge;
  earned = earnedPoints(ch.level, kn, cat).total;
});

const type = (id: number) => cat.skillNodes.get(id)!.type;
const rankOf = (s: SkillEntry[], id: number) => s.find((e) => e.id === id)?.rank ?? 0;

describe('бюджет очков: песочница', () => {
  it('заработано 29 = 16 + 4 + 3×3, потрачено 29, ошибок нет', () => {
    const e = earnedPoints(ch.level, kn, cat);
    expect(e).toEqual({ fromLevel: 16, roots: 4, wells: 9, total: 29 });
    expect(spentPoints(ch.skills, cat)).toBe(29);
    expect(validateTree(ch.skills, e.total, cat)).toEqual([]);
  });

  it('записи с rank 0 дают 0 и не участвуют в связности', () => {
    const zeros = ch.skills.filter((s) => s.rank === 0);
    expect(zeros.length).toBe(35);
    expect(spentPoints(zeros, cat)).toBe(0);
    expect(validateTree(zeros, 0, cat)).toEqual([]);
  });

  it('+1 ранг доступному узлу: over-budget', () => {
    const id = [...cat.skillNodes.values()].find(
      (n) => n.type !== 'Root' && n.cost > 0 && canIncrease(ch.skills, n.id, 1000, cat),
    )!.id;
    const skills = ch.skills.some((s) => s.id === id)
      ? ch.skills.map((s) => (s.id === id ? { ...s, rank: s.rank + 1 } : s))
      : [...ch.skills, { id, rank: 1 }];
    const issues = validateTree(skills, earned, cat);
    const over = issues.find((i) => i.kind === 'over-budget');
    expect(over && over.kind === 'over-budget' && over.over > 0).toBe(true);
    expect(canIncrease(ch.skills, id, earned, cat)).toBe(false); // очков нет
  });

  it('узел без купленного соседа с rank 1: disconnected', () => {
    const boughtIds = new Set(ch.skills.filter((s) => s.rank > 0).map((s) => s.id));
    const lone = [...cat.skillNodes.values()].find(
      (n) => n.type !== 'Root' && !boughtIds.has(n.id) && n.links.every((l) => type(l) !== 'Root' && !boughtIds.has(l)),
    )!;
    const issues = validateTree([{ id: lone.id, rank: 1 }], 1000, cat);
    expect(issues).toEqual([{ kind: 'disconnected', nodeId: lone.id }]);
    expect(canIncrease([], lone.id, 1000, cat)).toBe(false);
  });

  it('ранг выше maxLevel: rank-too-high; неизвестный узел: unknown-node', () => {
    const n = [...cat.skillNodes.values()].find((x) => x.maxLevel === 3)!;
    const skills = [...ch.skills.filter((s) => s.id !== n.id), { id: n.id, rank: 4 }];
    expect(validateTree(skills, 1000, cat)).toContainEqual({ kind: 'rank-too-high', nodeId: n.id, rank: 4, max: 3 });
    expect(validateTree([{ id: 1, rank: 1 }], 10, cat)).toEqual([{ kind: 'unknown-node', nodeId: 1 }]);
  });

  it('ранг -1 и 1.5: bad-rank', () => {
    const n = ch.skills.find((x) => x.rank > 0 && type(x.id) !== 'Root')!;
    for (const rank of [-1, 1.5, NaN]) {
      const skills = ch.skills.map((s) => (s.id === n.id ? { ...s, rank } : s));
      expect(validateTree(skills, 1000, cat)).toContainEqual({ kind: 'bad-rank', nodeId: n.id, rank });
    }
  });

  it('canDecrease: узел-мост держит другой купленный узел', () => {
    const bought = ch.skills.filter((s) => s.rank === 1);
    const bridge = bought.find((s) => !canDecrease(ch.skills, s.id, cat));
    expect(bridge).toBeDefined();
    const leaf = bought.find((s) => canDecrease(ch.skills, s.id, cat));
    expect(leaf).toBeDefined();
    // снятие листа (одноуровневый — удаление записи) оставляет дерево законным
    const next = ch.skills.filter((s) => s.id !== leaf!.id);
    expect(validateTree(next, earned, cat)).toEqual([]);
  });

  it('resetToLegal при перерасходе 10: законно, длина и Root без изменений, детерминированно', () => {
    const lowered = earned - 10;
    const a = resetToLegal(ch.skills, lowered, cat);
    expect(spentPoints(a, cat)).toBeLessThanOrEqual(lowered);
    expect(validateTree(a, lowered, cat)).toEqual([]);
    // одноуровневые записи удалены, многоуровневые остались; порядок оставшихся сохранён
    expect(a.length).toBeLessThan(ch.skills.length);
    const ids = new Set(a.map((e) => e.id));
    expect(ch.skills.filter((e) => ids.has(e.id)).map((e) => e.id)).toEqual(a.map((e) => e.id));
    for (const e of ch.skills) if (!ids.has(e.id)) expect(cat.skillNodes.get(e.id)!.maxLevel).toBeLessThanOrEqual(1);
    for (const s of ch.skills.filter((e) => type(e.id) === 'Root')) expect(rankOf(a, s.id)).toBe(s.rank);
    expect(resetToLegal(ch.skills, lowered, cat)).toEqual(a);
    expect(spentPoints(ch.skills, cat)).toBe(29);
  });

  it('resetToLegal не поднимает ранг выше максимума и ничего не меняет в законном дереве', () => {
    expect(resetToLegal(ch.skills, earned, cat)).toEqual(ch.skills);
    const n = [...cat.skillNodes.values()].find((x) => x.maxLevel === 3)!;
    const fixed = resetToLegal([{ id: n.id, rank: 200 }], 1000, cat);
    expect(rankOf(fixed, n.id)).toBeLessThanOrEqual(3);
  });

  it('refundAll и setLevel', () => {
    const r = refundAll(ch.skills, cat);
    expect(r.length).toBe(37); // одноуровневые записи удалены (подробный оракул — в skill-edit.test.ts)
    expect(spentPoints(r, cat)).toBe(0);
    const c2 = setLevel({ ...ch, xp: 55 }, 30);
    expect(c2.level).toBe(30);
    expect(c2.xp).toBe(0);
  });
});
