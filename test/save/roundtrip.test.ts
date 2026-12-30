// Сквозная проверка: песочница -> правки через хранилище -> сборка ядром -> перечитывание -> правки на месте.
import { readFileSync } from 'node:fs';
import { beforeAll, describe, expect, it } from 'vitest';
import { SANDBOX_CHARACTER } from '../paths';
import { loadCatalog } from '../../src/core/data/catalog';
import { buildBytes } from '../../src/core/save/core';
import { saveCharacter, type CharacterDocument } from '../../src/core/save/document';
import { entryAt } from '../../src/core/save/inventory-cells';
import { bodyOf } from '../../src/core/save/model-access';
import type { SaveSlot } from '../../src/platform/types';
import { initialState, reducer, type Action, type EditorState } from '../../src/ui/state/document-store';
import { nodeVisual } from '../../src/ui/tree/node-state';
import { openCharacter } from '../open-save';

const cat = loadCatalog();
const slot: SaveSlot = { path: 'x', source: 'manual', slot: 0, name: 'T', level: 1, modified: 0 };
let bytes: Uint8Array;
let doc: CharacterDocument;
const run = (s: EditorState, ...as: Action[]) => as.reduce((st, a) => reducer(st, a, cat), s);
const inv = (d: CharacterDocument) => ({ equipment: d.character.equipment, main: d.character.main, extra: d.character.extra });

beforeAll(async () => {
  bytes = new Uint8Array(readFileSync(SANDBOX_CHARACTER));
  doc = await openCharacter(bytes, cat);
});

describe('запись и перечитывание', () => {
  it('без правок: сборка = исходные байты', () => {
    expect(Buffer.from(buildBytes(bytes, saveCharacter(doc, cat))).equals(Buffer.from(bytes))).toBe(true);
  });

  it('уровень, предмет, набор, узел дерева и перенос экипировки в другую ячейку куклы — всё на месте после перечитывания', async () => {
    expect(doc.character._equipDoll).toBe(true);
    const ringKeys = ['equipment:10', 'equipment:11'].filter((k) => entryAt(inv(doc), k));
    expect(ringKeys.length).toBeGreaterThan(0);
    const from = ringKeys[ringKeys.length - 1];
    const to = from === 'equipment:11' ? 'equipment:10' : 'equipment:11';
    const movedId = entryAt(inv(doc), from)!.itemId;
    const freeTo = !entryAt(inv(doc), to);

    const material = [...cat.items.values()].find((d) => d.category === 'Materials' && d.maxStack >= 50)!;
    const setIds = [...cat.items.values()].filter((d) => d.category === 'Materials' && d.id !== material.id).slice(0, 3).map((d) => d.id);

    let s = run(reducer(initialState, { type: 'loaded', doc, slot }, cat), { type: 'level', level: 50 });
    const nodeId = [...cat.skillNodes.values()].find((n) => nodeVisual(n.id, s, cat) === 'inreach')!.id;
    s = run(s, { type: 'skill+', nodeId });
    const bag = [...Array(40).keys()].map((i) => `main:${i}`).find((k) => !entryAt(inv(s.doc!), k))!;
    s = run(s, { type: 'itemAdd', key: bag, itemId: material.id, count: 7 });
    s = run(s, { type: 'itemAddMany', items: setIds.map((itemId: number) => ({ itemId })), full: true });
    // перенос кольца: если целевая ячейка занята, она сначала освобождается
    if (!freeTo) s = run(s, { type: 'itemRemove', key: to });
    s = run(s, { type: 'itemMove', from, to });
    expect(entryAt(inv(s.doc!), to)?.itemId).toBe(movedId);
    expect(entryAt(inv(s.doc!), from)).toBeNull();

    const out = buildBytes(bytes, saveCharacter(s.doc!, cat));
    expect(Buffer.from(out).equals(Buffer.from(bytes))).toBe(false);
    const back = await openCharacter(out, cat);
    expect(back.readOnly).toBeNull();
    expect(back.character.level).toBe(50);
    expect(back.character.skills.find((k) => k.id === nodeId)?.rank).toBeGreaterThan(0);
    expect(entryAt(inv(back), bag)).toMatchObject({ itemId: material.id, count: 7 });
    for (const id of setIds) expect(back.character.main.concat(back.character.extra).some((e) => e.itemId === id && e.count > 0)).toBe(true);
    expect(entryAt(inv(back), to)?.itemId).toBe(movedId);
    expect(entryAt(inv(back), from)).toBeNull();
    // сборка из перечитанного без правок снова совпадает с записанным
    expect(Buffer.from(buildBytes(out, saveCharacter(back, cat))).equals(Buffer.from(out))).toBe(true);
    // старшие биты маски (оружие в руках) не тронуты
    const was = bodyOf(doc.model, 'player_character', 'character')!;
    const now = bodyOf(back.model, 'player_character', 'character')!;
    expect(now.equipMask >>> 16).toBe(was.equipMask >>> 16);
  });
});
