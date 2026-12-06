import { readFileSync } from 'node:fs';
import { beforeAll, describe, expect, it } from 'vitest';
import { SANDBOX_CHARACTER } from '../paths';
import { loadCatalog } from '../../src/core/data/catalog';
import { buildBytes, openBytes } from '../../src/core/save/core';
import { characterDocument, saveCharacter, MAX_PLAYER_LEVEL } from '../../src/core/save/document';
import { bodyOf, withBody } from '../../src/core/save/model-access';
import { earnedPoints, validateTree } from '../../src/core/rules/skill-budget';
import { openCharacter } from '../open-save';

const cat = loadCatalog();
let bytes: Uint8Array;

beforeAll(async () => {
  bytes = new Uint8Array(readFileSync(SANDBOX_CHARACTER));
});

const same = (a: Uint8Array, b: Uint8Array) => Buffer.from(a).equals(Buffer.from(b));

describe('документ сейва', () => {
  it('открыть и собрать без правок: байт-в-байт', async () => {
    const doc = await openCharacter(bytes, cat);
    expect(doc.name.length).toBeGreaterThan(0);
    expect(doc.path).toBe('character0.ksd');
    expect(doc.sha256).toMatch(/^[0-9a-f]{64}$/);
    expect(same(buildBytes(bytes, saveCharacter(doc, cat)), bytes)).toBe(true);
  });

  it('после правки навыков меняется только блок player_character', async () => {
    const doc = await openCharacter(bytes, cat);
    // снимаем один ранг: бюджет остаётся законным (потрачено меньше)
    const bought = doc.character.skills.find((s) => s.rank > 0 && cat.skillNodes.get(s.id)!.type !== 'Root')!;
    // выбираем лист, снятие которого не рвёт дерево
    const leaf = doc.character.skills.find((s) => s.rank > 0 && cat.skillNodes.get(s.id)!.links.filter((l) =>
      doc.character.skills.some((x) => x.id === l && x.rank > 0)).length <= 1) ?? bought;
    // одноуровневый узел: запись удаляется (ранг 0 игра не принимает)
    doc.character.skills = doc.character.skills.filter((s) => s.id !== leaf.id);
    const out = buildBytes(bytes, saveCharacter(doc, cat));
    expect(same(out, bytes)).toBe(false);
    const a = (await openBytes(bytes)).model!;
    const b = (await openBytes(out)).model!;
    expect(b.blocks.map((x) => x.name)).toEqual(a.blocks.map((x) => x.name));
    a.blocks.forEach((blk, i) => {
      expect(blk.raw === b.blocks[i].raw).toBe(blk.name !== 'player_character');
    });
  });

  it('перерасход очков: saveCharacter бросает ошибку', async () => {
    const doc = await openCharacter(bytes, cat);
    doc.character.skills = doc.character.skills.map((s) => ({ ...s, rank: cat.skillNodes.get(s.id)!.type === 'Root' ? s.rank : Math.max(1, s.rank) }));
    expect(() => saveCharacter(doc, cat)).toThrow();
  });

  it('дерево уже «с лишними очками» в файле (моды): остальные правки сохраняются, хуже делать нельзя', async () => {
    const doc = await openCharacter(bytes, cat);
    // файл, где уровень 1, а дерево прежнее: по обычным правилам очков не хватает
    const ch = bodyOf(doc.model, 'player_character', 'character')!;
    const model = withBody(doc.model, 'player_character', { ...ch, level: 1 });
    const modded = { ...doc, model, character: { ...doc.character, level: 1 } };
    // посылка: по обычным правилам это дерево в перерасходе
    const earned = earnedPoints(1, modded.knowledge, cat).total;
    expect(validateTree(modded.character.skills, earned, cat).some((i) => i.kind === 'over-budget')).toBe(true);
    // без правок и с правкой опыта запись проходит
    expect(() => saveCharacter(modded, cat)).not.toThrow();
    expect(() => saveCharacter({ ...modded, character: { ...modded.character, xp: 5 } }, cat)).not.toThrow();
    // снять навык можно: перерасход уменьшается
    const leaf = modded.character.skills.find((s) => s.rank > 0 && cat.skillNodes.get(s.id)!.type !== 'Root'
      && cat.skillNodes.get(s.id)!.links.filter((l) => modded.character.skills.some((x) => x.id === l && x.rank > 0)).length <= 1)!;
    const fewer = modded.character.skills.filter((s) => s.id !== leaf.id);
    expect(() => saveCharacter({ ...modded, character: { ...modded.character, skills: fewer } }, cat)).not.toThrow();
    // добавить ранг сверх того, что было в файле, нельзя
    const have = new Set(modded.character.skills.filter((s) => s.rank > 0).map((s) => s.id));
    const next = [...cat.skillNodes.values()].find((n) => n.type !== 'Root' && n.cost > 0 && !have.has(n.id) && n.links.some((l) => have.has(l)))!;
    expect(next).toBeDefined();
    const more = [...modded.character.skills.filter((s) => s.id !== next.id), { id: next.id, rank: 1 }];
    expect(() => saveCharacter({ ...modded, character: { ...modded.character, skills: more } }, cat)).toThrow(/over-budget/);
    // новое замечание у узла (ранг 0 у одноуровневого) тоже запрещает запись
    const single = modded.character.skills.find((s) => s.rank === 1 && cat.skillNodes.get(s.id)!.type !== 'Root' && cat.skillNodes.get(s.id)!.maxLevel <= 1)!;
    const zero = modded.character.skills.map((s) => (s.id === single.id ? { ...s, rank: 0 } : s));
    expect(() => saveCharacter({ ...modded, character: { ...modded.character, skills: zero } }, cat)).toThrow(/skill-tree-invalid/);
  });

  it('уровень выше 50 уже в файле (мод): остальные правки сохраняются, новый уровень вне пределов — нет', async () => {
    const doc = await openCharacter(bytes, cat);
    const ch = bodyOf(doc.model, 'player_character', 'character')!;
    const model = withBody(doc.model, 'player_character', { ...ch, level: 60 });
    const high = { ...doc, model, character: { ...doc.character, level: 60 } };
    expect(() => saveCharacter({ ...high, character: { ...high.character, xp: 7 } }, cat)).not.toThrow();
    expect(() => saveCharacter({ ...high, character: { ...high.character, level: 61 } }, cat)).toThrow(/level-range/);
    expect(() => saveCharacter({ ...high, character: { ...high.character, level: 40 } }, cat)).not.toThrow();
  });

  it('вещи прочитаны не полностью: уровень и навыки меняются, вещи — нет, остаток блока возвращается как был', async () => {
    const opened = await openCharacter(bytes, cat);
    const ch = bodyOf(opened.model, 'player_character', 'character')!;
    const frozen = { rest: 'AQID', why: 'тест' };
    const model = withBody(opened.model, 'player_character', { ...ch, frozen });
    const doc = characterDocument('character0.ksd', { sha256: opened.sha256, model, payloads: {}, problems: [] }, cat);
    expect(doc.readOnly).toBeNull();
    expect(doc.character._itemsLocked).toBe(true);
    expect(doc.character._itemsUnread).toBeFalsy();
    const out = saveCharacter({ ...doc, character: { ...doc.character, level: doc.character.level + 1, xp: 3 } }, cat);
    const after = bodyOf(out, 'player_character', 'character')!;
    expect(after.frozen).toEqual(frozen);
    expect([after.level, after.xp]).toEqual([ch.level + 1, 3]);
    expect(after.main).toEqual(ch.main);
    const fewer = { ...doc.character, main: doc.character.main.slice(1) };
    expect(doc.character.main.length).toBeGreaterThan(0);
    expect(() => saveCharacter({ ...doc, character: fewer }, cat)).toThrow(/items-locked/);
  });

  it('одноуровневый узел с рангом 0: saveCharacter отказывает', async () => {
    const doc = await openCharacter(bytes, cat);
    const single = doc.character.skills.find((s) => s.rank === 1 && cat.skillNodes.get(s.id)!.type !== 'Root' && cat.skillNodes.get(s.id)!.maxLevel <= 1)!;
    doc.character.skills = doc.character.skills.map((s) => (s.id === single.id ? { ...s, rank: 0 } : s));
    expect(() => saveCharacter(doc, cat)).toThrow(/zero-rank-single/);
  });

  it('песочница открывается не только для чтения', async () => {
    const doc = await openCharacter(bytes, cat);
    expect(doc.readOnly).toBeNull();
  });

  it('уровень: нецелый и вне 1..50 — saveCharacter отказывает', async () => {
    expect(MAX_PLAYER_LEVEL).toBe(50);
    for (const level of [0, -1, 1.5, 51, NaN]) {
      const doc = await openCharacter(bytes, cat);
      doc.character.level = level;
      expect(() => saveCharacter(doc, cat)).toThrow(/level-range/);
    }
    const ok = await openCharacter(bytes, cat);
    ok.character.level = 50;
    expect(() => saveCharacter(ok, cat)).not.toThrow();
  });

  it('знания вне u32: saveCharacter отказывает', async () => {
    const doc = await openCharacter(bytes, cat);
    doc.knowledge.entries[0] = { ...doc.knowledge.entries[0], value: 2 ** 32 };
    expect(() => saveCharacter(doc, cat)).toThrow(/u32/);
  });

  it('блок player_character не разобран ядром: документ только для чтения, saveCharacter отказывает', async () => {
    const opened = await openBytes(bytes);
    const model = withBody(opened.model!, 'player_character', { kind: 'opaque' });
    const doc = characterDocument('c.ksd', { ...opened, model, problems: [['player_character', 'проба']] }, cat);
    expect(doc.readOnly).toBe('player_character: проба');
    expect(() => saveCharacter(doc, cat)).toThrow(/doc-read-only/);
  });

  it('блок player_knowledge не разобран без причины от ядра: документ только для чтения', async () => {
    const opened = await openBytes(bytes);
    const model = withBody(opened.model!, 'player_knowledge', { kind: 'opaque' });
    const doc = characterDocument('c.ksd', { ...opened, model }, cat);
    expect(doc.readOnly).toMatch(/^player_knowledge: /);
  });

  it('предметы вне каталога менять нельзя', async () => {
    const doc = await openCharacter(bytes, cat);
    const stranger = { slot: 39, itemId: 0x7fffff01, count: 3, flags: 0, unknown: true };
    // «неизвестный» предмет появился в копии, которой не было в исходнике
    doc.character.main = [...doc.character.main, stranger];
    expect(() => saveCharacter(doc, cat)).toThrow(/items-locked/);
  });
});
