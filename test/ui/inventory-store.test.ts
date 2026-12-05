import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { type CharacterDocument } from '../../src/core/save/document';
import { entryAt } from '../../src/core/save/inventory-cells';
import { canSave, initialState, reducer, type Action, type EditorState } from '../../src/ui/state/document-store';
import type { SaveSlot } from '../../src/platform/types';
import { openCharacter } from '../open-save';

const cat = loadCatalog();
const slot: SaveSlot = { path: 'x', source: 'manual', slot: 0, name: 'T', level: 1, modified: 0 };
let doc: CharacterDocument;

const material = [...cat.items.values()].find((d) => d.category === 'Materials' && d.maxStack >= 50)!;
const load = (d: CharacterDocument) => reducer(initialState, { type: 'loaded', doc: d, slot }, cat);
const run = (s: EditorState, ...as: Action[]) => as.reduce((st, a) => reducer(st, a, cat), s);
const inv = (s: EditorState) => ({ equipment: s.doc!.character.equipment, main: s.doc!.character.main, extra: s.doc!.character.extra });

beforeAll(async () => {
  doc = await openCharacter(new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'preview-character.ksd'))), cat);
});

describe('инвентарь в хранилище', () => {
  it('itemAdd: предмет с уровнем персонажа, dirty, снимок в history', () => {
    const s = run(load(doc), { type: 'itemAdd', key: 'main:5', itemId: material.id, count: 12 });
    expect(entryAt(inv(s), 'main:5')).toMatchObject({ itemId: material.id, count: 12 });
    expect(s.dirty).toBe(true);
    expect(s.history).toHaveLength(1);
    expect(canSave(s, cat).ok).toBe(true);
    // оружие получает уровень персонажа (в пределах предмета)
    const weapon = [...cat.items.values()].find((d) => d.category === 'Weapons' && d.maxStack === 1 && d.levelMin === 1 && (d.levelMax ?? 0) >= 9)!;
    const w = run(load(doc), { type: 'itemAdd', key: 'extra:0', itemId: weapon.id, count: 1 });
    expect(entryAt(inv(w), 'extra:0')!.level).toBe(doc.character.level);
  });

  it('отмена и повтор возвращают инвентарь; после отмены нет несохранённых правок', () => {
    const added = run(load(doc), { type: 'itemAdd', key: 'main:5', itemId: material.id, count: 5 });
    const moved = run(added, { type: 'itemMove', from: 'main:16', to: 'extra:3' });
    const edited = run(moved, { type: 'itemEdit', key: 'main:5', count: 9, patch: undefined });
    expect(entryAt(inv(edited), 'main:5')!.count).toBe(9);
    expect(edited.history).toHaveLength(3);

    const u1 = run(edited, { type: 'undo' });
    expect(entryAt(inv(u1), 'main:5')!.count).toBe(5);
    const u3 = run(u1, { type: 'undo' }, { type: 'undo' });
    expect(u3.doc!.character.main).toEqual(doc.character.main);
    expect(u3.doc!.character.extra).toEqual(doc.character.extra);
    expect(u3.dirty).toBe(false);
    expect(u3.future).toHaveLength(3);
    const r = run(u3, { type: 'redo' }, { type: 'redo' }, { type: 'redo' });
    expect(entryAt(inv(r), 'main:5')!.count).toBe(9);
    expect(entryAt(inv(r), 'extra:3')!.itemId).toBe(entryAt(inv(load(doc)), 'main:16')!.itemId);
    expect(r.dirty).toBe(true);
  });

  it('добавить и удалить обратно — правок нет (dirty = отличие от базы)', () => {
    const s = run(load(doc), { type: 'itemAdd', key: 'main:5', itemId: material.id, count: 5 }, { type: 'itemRemove', key: 'main:5' });
    expect(s.dirty).toBe(false);
    expect(s.history).toHaveLength(2);
  });

  it('itemEdit: правка полей предмета зажимается и попадает в историю', () => {
    const s = run(load(doc), { type: 'itemEdit', key: 'main:16', patch: { durability: 10 ** 6, upgradesApplied: 0 } });
    const e = entryAt(inv(s), 'main:16')!;
    expect(e.durability).toBe(e.durabilityMax);
    expect(e.upgradesApplied).toBe(0);
    expect(s.dirty).toBe(true);
  });

  it('отказанные действия не пишут в history и не делают документ грязным', () => {
    const s0 = load(doc);
    for (const a of [
      { type: 'itemMove', from: 'main:5', to: 'main:6' }, // пусто
      { type: 'itemMove', from: 'main:16', to: 'main:99' }, // вне раскладки
      { type: 'itemRemove', key: 'main:5' },
      { type: 'itemAdd', key: 'main:16', itemId: material.id, count: 1 }, // занято
      { type: 'itemAdd', key: 'main:5', itemId: 12345, count: 1 }, // нет в каталоге
      { type: 'itemEdit', key: 'main:5', count: 4 },
    ] as Action[]) {
      const s = reducer(s0, a, cat);
      expect(s).toBe(s0);
    }
  });

  it('рюкзак не больше вместимости: ячейка за пределами не принимает предмет', () => {
    const s0 = load(doc);
    expect(reducer(s0, { type: 'itemAdd', key: 'extra:200', itemId: material.id, count: 1 }, cat)).toBe(s0);
  });

  it('документ только для чтения не правится', () => {
    const s0 = load({ ...doc, readOnly: 'тест' });
    expect(reducer(s0, { type: 'itemAdd', key: 'main:5', itemId: material.id, count: 1 }, cat)).toBe(s0);
    expect(reducer(s0, { type: 'itemMove', from: 'main:16', to: 'main:5' }, cat)).toBe(s0);
  });

  it('экипировка и навыки не затрагиваются; сессия правки навыков сохраняется', () => {
    const s0 = load(doc);
    const s = run(s0, { type: 'itemMove', from: 'main:16', to: 'main:5' });
    expect(s.doc!.character.equipment).toBe(doc.character.equipment);
    expect(s.doc!.character.skills).toEqual(doc.character.skills);
    expect(s.session).toBe(s0.session);
  });
});
