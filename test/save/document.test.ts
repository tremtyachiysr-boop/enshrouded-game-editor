import { readFileSync } from 'node:fs';
import { beforeAll, describe, expect, it } from 'vitest';
import { SANDBOX_CHARACTER } from '../paths';
import { loadCatalog } from '../../src/core/data/catalog';
import { buildBytes, openBytes } from '../../src/core/save/core';
import { characterDocument, saveCharacter, MAX_PLAYER_LEVEL } from '../../src/core/save/document';
import { withBody } from '../../src/core/save/model-access';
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
