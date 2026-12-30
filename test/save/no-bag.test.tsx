// @vitest-environment jsdom
// Сейв нового персонажа, ни разу не надевавшего рюкзак: в каталоге контейнеров нет рюкзака (контейнер B), и ядро
// не даёт класть в него вещи («в каталоге нет контейнера B»). Редактор не показывает ячейки рюкзака у такого сейва,
// даже если рюкзак надет в редакторе, и объясняет это; сохранение проходит.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { buildBytes } from '../../src/core/save/core';
import { saveCharacter, type CharacterDocument } from '../../src/core/save/document';
import { InventoryGrid } from '../../src/ui/character/InventoryGrid';
import { cellsOf, initialState, reducer, type Action, type EditorState } from '../../src/ui/state/document-store';
import type { SaveSlot } from '../../src/platform/types';
import { openCharacter } from '../open-save';

const cat = loadCatalog();
const slot: SaveSlot = { path: 'x', source: 'manual', slot: 0, name: 'T', level: 1, modified: 0 };
const BACKPACK = [...cat.items.values()].filter((d) => d.slot === 'Backpack').at(-1)!;
const MAT = [...cat.items.values()].find((d) => d.category === 'Materials' && d.maxStack >= 50)!;
const run = (s: EditorState, ...as: Action[]) => as.reduce((st, a) => reducer(st, a, cat), s);
let bytes: Uint8Array;
let doc: CharacterDocument;

beforeAll(async () => {
  bytes = new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'new-character-no-bag.ksd')));
  doc = await openCharacter(bytes, cat);
});
afterEach(cleanup);

describe('сейв без контейнера рюкзака', () => {
  it('рюкзак надет в редакторе — ячеек рюкзака нет, класть туда нельзя, сейв собирается', () => {
    expect(doc.character._noBag).toBe(true);
    const s = run(reducer(initialState, { type: 'loaded', doc, slot }, cat),
      { type: 'itemAdd', key: 'equipment:15', itemId: BACKPACK.id, count: 1 });
    expect(s.doc!.character.equipment.some((e) => e.itemId === BACKPACK.id)).toBe(true);
    expect([...cellsOf(s.doc!, cat)].some((k) => k.startsWith('extra:'))).toBe(false);
    expect(run(s, { type: 'itemAdd', key: 'extra:0', itemId: MAT.id, count: 5 })).toBe(s);
    // «добавить много» заполняет только основной инвентарь
    const many = run(s, { type: 'itemAddMany', items: Array(60).fill({ itemId: MAT.id }) });
    expect(many.doc!.character.extra).toHaveLength(0);
    expect(() => buildBytes(bytes, saveCharacter(many.doc!, cat))).not.toThrow();

    render(<InventoryGrid character={s.doc!.character} cat={cat} lang="ru" />);
    expect(screen.getByTestId('no-bag').textContent).toMatch(/наденьте рюкзак в игре/);
  });

  it('обычный сейв: рюкзак есть, ячейки рюкзака на месте, пояснения нет', async () => {
    const usual = await openCharacter(new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'preview-character.ksd'))), cat);
    expect(usual.character._noBag).toBe(false);
    expect([...cellsOf(usual, cat)].some((k) => k.startsWith('extra:'))).toBe(true);
    render(<InventoryGrid character={usual.character} cat={cat} lang="ru" />);
    expect(screen.queryByTestId('no-bag')).toBeNull();
  });
});
