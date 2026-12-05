import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { SANDBOX_CHARACTER, SANDBOX_DIR } from '../paths';
import { loadCatalog } from '../../src/core/data/catalog';
import type { CharacterData, SkillEntry } from '../../src/core/save/character-view';
import { openCharacter } from '../open-save';
import { earnedPoints, refundAll, validateTree } from '../../src/core/rules/skill-budget';
import { decreaseSkill, increaseSkill, startSkillEdit } from '../../src/core/rules/skill-edit';

const cat = loadCatalog();
const BODY = 134064960; // Телосложение (одноуровневый)
const SPIRIT = 31613866; // Дух (одноуровневый)
let ch: CharacterData;
let earned: number;

async function load(path: string) {
  const doc = await openCharacter(new Uint8Array(readFileSync(path)), cat);
  return { ch: doc.character, kn: doc.knowledge };
}

beforeAll(async () => {
  const l = await load(SANDBOX_CHARACTER);
  ch = l.ch;
  earned = earnedPoints(ch.level, l.kn, cat).total;
});

describe('правило записи навыков (подтверждено в игре)', () => {
  it('refundAll(оригинал) == список, который сбросила сама игра (37 записей, ранг 0)', async () => {
    const game = await load(join(SANDBOX_DIR, 'история', 'local-backup', 'character0.ksd.backup-6'));
    expect(game.ch.skills.length).toBe(37);
    expect(game.ch.skills.every((s) => s.rank === 0)).toBe(true);
    expect(refundAll(ch.skills, cat)).toEqual(game.ch.skills);
  });

  it('отвергнутый игрой список (Телосложение ранг 0 + Дух в конце): zero-rank-single', async () => {
    const bad = await load(join(SANDBOX_DIR, 'тест-дерево-1', 'character0.ksd'));
    const issues = validateTree(bad.ch.skills, earned, cat);
    expect(issues).toContainEqual({ kind: 'zero-rank-single', nodeId: BODY });
  });

  it('сессия: −1 Телосложение, затем +1 Дух = оригинал с заменой позиции (тест 4)', () => {
    const pos = ch.skills.findIndex((s) => s.id === BODY);
    expect(pos).toBeGreaterThanOrEqual(0);
    let s = startSkillEdit(ch.skills);
    const r1 = decreaseSkill(s, BODY, cat);
    expect(r1.ok).toBe(true);
    s = r1.session;
    expect(s.skills.some((e) => e.id === BODY)).toBe(false);
    const r2 = increaseSkill(s, SPIRIT, earned, cat);
    expect(r2.ok).toBe(true);
    const expected = ch.skills.map((e, i) => (i === pos ? { id: SPIRIT, rank: 1 } : e));
    expect(r2.session.skills).toEqual(expected);
    expect(validateTree(r2.session.skills, earned, cat)).toEqual([]);
  });

  it('без −1 бюджет полон: +1 отказ, список не меняется', () => {
    const s = startSkillEdit(ch.skills);
    const r = increaseSkill(s, SPIRIT, earned, cat);
    expect(r.ok).toBe(false);
    expect(r.ok === false && r.reason).toBe('no-points');
    expect(r.session.skills).toEqual(ch.skills);
  });

  it('узел без связи и без очков: причина — нет связи, а не очки', () => {
    const s = startSkillEdit(ch.skills);
    const reach = new Set(ch.skills.filter((e) => e.rank > 0).map((e) => e.id));
    const far = [...cat.skillNodes.values()].find((n) =>
      n.type !== 'Root' && !reach.has(n.id) && !increaseSkill(s, n.id, Infinity, cat).ok)!;
    const r = increaseSkill(s, far.id, earned, cat);
    expect(r.ok === false && r.reason).toBe('not-connected');
  });

  it('+1 узлу без записи и без освобождённых мест: запись в конец', () => {
    const r = increaseSkill(startSkillEdit(ch.skills), SPIRIT, earned + 10, cat);
    expect(r.ok).toBe(true);
    expect(r.session.skills).toEqual([...ch.skills, { id: SPIRIT, rank: 1 }]);
  });

  it('−1 многоуровневому на ранге 1: остаётся на месте с рангом 0', () => {
    // берём запись rank 0 многоуровневого узла, поднимаем до 1 и снимаем обратно
    const j = ch.skills.findIndex((s) => s.rank === 0 && increaseSkill(startSkillEdit(ch.skills), s.id, earned + 10, cat).ok);
    expect(j).toBeGreaterThanOrEqual(0);
    const id = ch.skills[j].id;
    const up = increaseSkill(startSkillEdit(ch.skills), id, earned + 10, cat);
    const down = decreaseSkill(up.session, id, cat);
    expect(down.ok).toBe(true);
    expect(down.session.skills).toEqual(ch.skills);
    expect(down.session.skills[j]).toEqual({ id, rank: 0 });
  });

  it('+1 многоуровневому с записью rank 0: ранг растёт на месте', () => {
    const i = ch.skills.findIndex((s) => s.rank === 0 && (cat.skillNodes.get(s.id)?.maxLevel ?? 0) > 1);
    const cand = ch.skills.filter((s) => s.rank === 0).find((s) => increaseSkill(startSkillEdit(ch.skills), s.id, earned + 10, cat).ok);
    expect(i).toBeGreaterThanOrEqual(0);
    expect(cand).toBeDefined();
    const j = ch.skills.findIndex((s) => s.id === cand!.id);
    const r = increaseSkill(startSkillEdit(ch.skills), cand!.id, earned + 10, cat);
    expect(r.session.skills.length).toBe(ch.skills.length);
    expect(r.session.skills[j]).toEqual({ id: cand!.id, rank: 1 });
  });

  it('Root и неизвестные узлы отказ; −1 без записи отказ', () => {
    const root = [...cat.skillNodes.values()].find((n) => n.type === 'Root')!.id;
    const s = startSkillEdit(ch.skills);
    expect(increaseSkill(s, root, earned + 10, cat).ok).toBe(false);
    expect(increaseSkill(s, 1, earned + 10, cat).ok).toBe(false);
    expect(decreaseSkill(s, SPIRIT, cat).ok).toBe(false);
  });

  it('дубликаты и больше 256 записей', () => {
    const dup: SkillEntry[] = [...ch.skills, { id: BODY, rank: 1 }];
    expect(validateTree(dup, 1000, cat)).toContainEqual({ kind: 'duplicate', nodeId: BODY });
    const many: SkillEntry[] = Array.from({ length: 257 }, (_, i) => ({ id: 1000 + i, rank: 0 }));
    expect(validateTree(many, 1000, cat)).toContainEqual({ kind: 'too-many', count: 257 });
  });
});
