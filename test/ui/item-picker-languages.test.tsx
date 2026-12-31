// @vitest-environment jsdom
// Окно выбора предмета и языки (решения 31.12): поиск находит предмет и сет по названию на любом из 15 языков игры,
// а показывается только язык интерфейса — второй строки на другом языке под названием нет.
import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { loadCatalog } from '../../src/core/data/catalog';
import { buildSets, cellLabel, filterCells, filterSets, groupPickable, pickableItems } from '../../src/core/data/pickable';
import { pairText } from '../../src/core/data/game-text';
import { hasItemIcon } from '../../src/ui/character/item-view';
import { ItemPickerDialog } from '../../src/ui/item/ItemPickerDialog';

afterEach(cleanup);
const cat = loadCatalog();
const cells = groupPickable(pickableItems(cat, hasItemIcon), cat);
const sets = buildSets(cells);
const none = { query: '', rarities: [], tiers: [], group: null };
/** Ячейка, у которой немецкое, японское, русское и английское названия разные (и немецкое не входит в английское). */
const cell = cells.find((c) => {
  const [de, ja] = [cellLabel(c, 'de'), cellLabel(c, 'ja')];
  return de.length > 4 && ja.length > 1 && !c.en.toLowerCase().includes(de.toLowerCase()) && de !== ja && c.ru !== c.en;
})!;
const de = cellLabel(cell, 'de'), ja = cellLabel(cell, 'ja');

describe('поиск по названию на всех 15 языках', () => {
  it('в английском интерфейсе предмет находится по немецкому и японскому названию', () => {
    expect(cell).toBeDefined();
    for (const q of [de, ja, de.toUpperCase(), cell.ru, cell.en]) {
      expect(filterCells(cells, { ...none, query: q }, 'en').map((c) => c.key)).toContain(cell.key);
    }
  });

  it('сет находится по названию на другом языке', () => {
    const set = sets.find((s) => pairText(s, 'fr') && pairText(s, 'fr') !== s.en)!;
    expect(set).toBeDefined();
    const hit = filterSets(sets, { query: pairText(set, 'fr'), rarities: [], tiers: [] }, 'en');
    expect(hit.map((h) => h.set.key)).toContain(set.key);
  });

  it('поиск по полному списку не стал медленным (строка поиска собирается один раз)', () => {
    filterCells(cells, { ...none, query: 'a' }, 'en');
    const t0 = performance.now();
    for (let i = 0; i < 20; i++) filterCells(cells, { ...none, query: `x${i}` }, 'en');
    expect((performance.now() - t0) / 20).toBeLessThan(25);
  });
});

describe('показ — только язык интерфейса', () => {
  it('подсказки поиска: в английском интерфейсе нет немецкого, японского и русского имени', () => {
    render(<ItemPickerDialog open cat={cat} lang="en" onConfirm={() => {}} onClose={() => {}} />);
    const dlg = screen.getByRole('dialog');
    fireEvent.change(within(dlg).getAllByRole('combobox')[0]!, { target: { value: de } });
    const list = dlg.querySelector('#item-pick-suggest')!;
    expect(list).not.toBeNull();
    const text = list.textContent!;
    expect(text).toContain(cell.en);
    for (const other of [de, ja, cell.ru]) expect(text).not.toContain(other);
  });

  it('подсказки поиска: в немецком интерфейсе нет английского и русского имени', () => {
    render(<ItemPickerDialog open cat={cat} lang="de" onConfirm={() => {}} onClose={() => {}} />);
    const dlg = screen.getByRole('dialog');
    fireEvent.change(within(dlg).getAllByRole('combobox')[0]!, { target: { value: cell.en } });
    const row = [...dlg.querySelectorAll('#item-pick-suggest li')].find((li) => li.querySelector('b')?.textContent === de)!;
    expect(row).toBeDefined();
    expect(row.textContent).not.toContain(cell.en);
    expect(row.textContent).not.toContain(cell.ru);
    // под названием — только подробности (редкость и т. п.), если они есть
    const sub = row.querySelector('.item-pick__sugg-names span');
    if (sub) expect(sub.textContent).not.toMatch(/[А-Яа-яЁё]/);
  });
});
