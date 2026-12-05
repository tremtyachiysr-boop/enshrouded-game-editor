import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import type { SkillEntry } from '../../src/core/save/character-view';
import { isSingleLevel, spentPoints, validateTree } from '../../src/core/rules/skill-budget';
import {
  applyLoadout, checkLoadout, cleanLoadoutName, fromSkills, loadoutPoints, type LoadoutNode,
} from '../../src/core/rules/skill-loadout';
import { openCharacter } from '../open-save';

const cat = loadCatalog();
const FIX = join(__dirname, '..', 'fixtures');
let preview: SkillEntry[];
let reset: SkillEntry[];

beforeAll(async () => {
  preview = (await openCharacter(new Uint8Array(readFileSync(join(FIX, 'preview-character.ksd'))), cat)).character.skills;
  reset = (await openCharacter(new Uint8Array(readFileSync(join(FIX, 'game-reset-37.ksd'))), cat)).character.skills;
});

const ranks = (s: SkillEntry[]) => new Map(s.filter((e) => e.rank > 0).map((e) => [e.id, e.rank]));
const sameBought = (a: SkillEntry[], b: LoadoutNode[]) =>
  JSON.stringify([...ranks(a)].sort((x, y) => x[0] - y[0])) === JSON.stringify(b.map((n) => [n.id, n.rank]).sort((x, y) => x[0] - y[0]));
/** Первый ряд узлов, соседних с Root: они покупаются первыми и всегда связаны. */
const rootNeighbours = () => [...cat.skillNodes.values()].filter((n) => n.type === 'Root').flatMap((r) => r.links.filter((l) => cat.skillNodes.has(l) && cat.skillNodes.get(l)!.type !== 'Root'));
const single = (id: number) => isSingleLevel(cat.skillNodes.get(id)!.maxLevel);

describe('fromSkills', () => {
  it('только купленные, без Root и неизвестных, без рангов 0, по возрастанию id', () => {
    const set = fromSkills(preview, cat);
    expect(set.length).toBeGreaterThan(0);
    expect(set.every((n) => n.rank > 0 && cat.skillNodes.get(n.id)!.type !== 'Root')).toBe(true);
    expect(set.map((n) => n.id)).toEqual([...set.map((n) => n.id)].sort((a, b) => a - b));
    expect(fromSkills([{ id: 1, rank: 3 }, { id: preview[0].id, rank: 0 }], cat)).toEqual([]);
  });
});

describe('applyLoadout: правка на месте', () => {
  it('набор из собственного дерева: итог тот же, порядок записей сохранён', () => {
    const r = applyLoadout(preview, fromSkills(preview, cat), cat);
    expect(r.ok).toBe(true);
    if (r.ok) { expect(r.skills).toEqual(preview); expect([r.skipped, r.lowered, r.detached]).toEqual([0, 0, 0]); }
  });

  it('другой набор: купленное совпадает с набором, ошибок дерева нет, лишнее одноуровневое удалено', () => {
    // набор — три соседа Root: старое дерево целиком заменяется
    const set: LoadoutNode[] = rootNeighbours().filter(single).slice(0, 3).map((id) => ({ id, rank: 1 }));
    expect(set.length).toBe(3);
    expect(set.some((n) => !preview.some((e) => e.id === n.id && e.rank > 0))).toBe(true);
    expect(preview.some((e) => e.rank > 0 && single(e.id) && !set.some((n) => n.id === e.id))).toBe(true);
    const r = applyLoadout(preview, set, cat);
    expect(r.ok).toBe(true);
    if (!r.ok) return;
    expect(sameBought(r.skills, set)).toBe(true);
    expect(validateTree(r.skills, Infinity, cat)).toEqual([]);
    expect(r.skills.some((e) => e.rank === 0 && single(e.id))).toBe(false);
    // многоуровневые узлы старого дерева остались с рангом 0 на прежних местах
    for (const old of preview.filter((e) => !single(e.id) && !set.some((n) => n.id === e.id))) {
      expect(r.skills.find((e) => e.id === old.id)).toEqual({ id: old.id, rank: 0 });
    }
  });

  it('позиции: новые узлы встают в освободившиеся места по возрастанию, остальные — в конец', () => {
    const [a, b, c] = rootNeighbours().filter(single);
    const [n1, n2, n3] = [a, b, c];
    const cur: SkillEntry[] = [{ id: n1, rank: 1 }, { id: n2, rank: 1 }];
    // набор: только n3 и n1 → n2 удалён, его позиция (1) отдана n3
    const r = applyLoadout(cur, [{ id: n1, rank: 1 }, { id: n3, rank: 1 }], cat);
    expect(r.ok && r.skills).toEqual([{ id: n1, rank: 1 }, { id: n3, rank: 1 }]);
    // две освободившиеся позиции подряд и один лишний узел: сначала дыры, затем конец
    const cur2: SkillEntry[] = [{ id: n1, rank: 1 }, { id: n2, rank: 1 }];
    const n4 = rootNeighbours().filter(single).find((x) => ![n1, n2, n3].includes(x))!;
    expect(n4).toBeDefined();
    const r2 = applyLoadout(cur2, [{ id: n3, rank: 1 }, { id: n4, rank: 1 }], cat);
    expect(r2.ok && r2.skills).toEqual([{ id: n3, rank: 1 }, { id: n4, rank: 1 }]);
    const r3 = applyLoadout([{ id: n1, rank: 1 }], [{ id: n2, rank: 1 }, { id: n3, rank: 1 }], cat);
    expect(r3.ok && r3.skills).toEqual([{ id: n2, rank: 1 }, { id: n3, rank: 1 }]);
  });

  it('Root и неизвестные записи текущего списка не трогаются; запись без набора не создаёт ранг 0 одноуровневому', () => {
    const root = [...cat.skillNodes.values()].find((n) => n.type === 'Root')!;
    const [n1] = rootNeighbours().filter(single);
    const r = applyLoadout([{ id: root.id, rank: 0 }, { id: n1, rank: 1 }], fromSkills(preview, cat), cat);
    // неизвестных нет, Root на месте
    expect(r.ok && r.skills[0]).toEqual({ id: root.id, rank: 0 });
    expect(r.ok && r.skills.some((e) => e.id === n1 && e.rank === 0)).toBe(false);
  });

  it('набор не меняет переданный список', () => {
    const copy = JSON.stringify(preview);
    applyLoadout(preview, fromSkills(reset, cat), cat);
    expect(JSON.stringify(preview)).toBe(copy);
  });
});

describe('checkLoadout и плохие наборы', () => {
  const [n1, n2] = rootNeighbours().filter(single);
  const multi = [...cat.skillNodes.values()].find((n) => n.type !== 'Root' && n.maxLevel > 1 && rootNeighbours().includes(n.id));

  it('неизвестный узел: пропуск со счётчиком', () => {
    const r = checkLoadout([{ id: n1, rank: 1 }, { id: 4_000_000_001, rank: 1 }], cat);
    expect(r.ok && [r.skipped, r.nodes.length]).toEqual([1, 1]);
  });

  it('Root — пропуск молча', () => {
    const root = [...cat.skillNodes.values()].find((n) => n.type === 'Root')!;
    const r = checkLoadout([{ id: root.id, rank: 1 }, { id: n1, rank: 1 }], cat);
    expect(r.ok && [r.skipped, r.nodes.map((n) => n.id)]).toEqual([0, [n1]]);
  });

  it('ранг выше максимума снижается до максимума', () => {
    const id = multi?.id ?? n1;
    const max = Math.max(1, cat.skillNodes.get(id)!.maxLevel);
    const r = checkLoadout([{ id, rank: max + 1 }], cat);
    expect(r.ok && [r.lowered, r.nodes[0].rank]).toEqual([1, max]);
  });

  it('оторванные узлы снимаются со счётчиком', () => {
    const far = [...cat.skillNodes.values()].find((n) => n.type !== 'Root' && !rootNeighbours().includes(n.id) && !n.links.some((l) => rootNeighbours().includes(l)))!;
    const r = checkLoadout([{ id: n1, rank: 1 }, { id: far.id, rank: 1 }], cat);
    expect(r.ok && [r.detached, r.nodes.map((n) => n.id)]).toEqual([1, [n1]]);
  });

  it('после чистки ничего не осталось: empty', () => {
    expect(checkLoadout([{ id: 4_000_000_001, rank: 1 }], cat)).toEqual({ ok: false, reason: 'empty' });
  });

  it.each([
    ['пустой', []],
    ['ранг 0', [{ id: n1, rank: 0 }]],
    ['дубль', [{ id: n1, rank: 1 }, { id: n1, rank: 1 }]],
    ['ранг не целый', [{ id: n1, rank: 1.5 }]],
    ['257 узлов', Array.from({ length: 257 }, (_, i) => ({ id: i + 1, rank: 1 }))],
  ] as [string, LoadoutNode[]][])('плохой набор — %s: corrupt', (_n, nodes) => {
    expect(checkLoadout(nodes, cat)).toEqual({ ok: false, reason: 'corrupt' });
    expect(applyLoadout(preview, nodes, cat)).toEqual({ ok: false, reason: 'corrupt' });
  });

  it('перерасход: набор применяется, validateTree показывает только over-budget', () => {
    const set = fromSkills(preview, cat);
    const r = applyLoadout([], set, cat);
    expect(r.ok).toBe(true);
    if (!r.ok) return;
    const need = loadoutPoints(set, cat).total;
    expect(need).toBe(spentPoints(r.skills, cat));
    const issues = validateTree(r.skills, need - 1, cat);
    expect(issues.map((i) => i.kind)).toEqual(['over-budget']);
    expect(validateTree(r.skills, need, cat)).toEqual([]);
  });
});

describe('loadoutPoints', () => {
  it('сумма cost × rank и разбивка по группам даёт тот же итог', () => {
    const set = fromSkills(preview, cat);
    const p = loadoutPoints(set, cat);
    expect(p.total).toBe(spentPoints(preview, cat));
    expect(p.warrior + p.mage + p.ranger + p.general).toBe(p.total);
  });
});

describe('cleanLoadoutName', () => {
  it('до 40 знаков, без управляющих, пусто — запасное', () => {
    expect(cleanLoadoutName('a\u0007b\nc', 'x')).toBe('a b c');
    expect(cleanLoadoutName('я'.repeat(60), 'x').length).toBe(40);
    expect(cleanLoadoutName('  \u0001 ', 'Набор')).toBe('Набор');
  });
});
