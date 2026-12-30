// @vitest-environment jsdom
// Правка экипировки во вкладке «Персонаж»: окно «Предмет» с «Снять»/«Заменить», выбор только подходящих по слоту.
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { useReducer } from 'react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { type CharacterDocument } from '../../src/core/save/document';
import { t } from '../../src/i18n';
import { CharacterTab } from '../../src/ui/character/CharacterTab';
import { initialState, reducer, type Action, type EditorState } from '../../src/ui/state/document-store';
import type { SaveSlot } from '../../src/platform/types';
import { openCharacter } from '../open-save';

afterEach(cleanup);
const cat = loadCatalog();
const slot: SaveSlot = { path: 'x', source: 'manual', slot: 0, name: 'T', level: 1, modified: 0 };
let doc: CharacterDocument;
let last: EditorState;

beforeAll(async () => {
  doc = await openCharacter(new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'preview-character.ksd'))), cat);
});

function Harness() {
  const [state, dispatch] = useReducer((s: EditorState, a: Action) => reducer(s, a, cat), reducer(initialState, { type: 'loaded', doc, slot }, cat));
  last = state;
  return <CharacterTab state={state} dispatch={dispatch} cat={cat} lang="ru" />;
}

const cell = (key: string) => document.querySelector(`[data-cell="${key}"]`) as HTMLElement;
const wornId = (s: number) => last.doc!.character.equipment.find((e) => e.slot === s)?.itemId;
/** Пункты списка «Вид» окна выбора. */
const groupButtons = (dlg: HTMLElement) => {
  fireEvent.click(within(dlg).getByTestId('pick-category'));
  const items = within(screen.getByRole('listbox')).getAllByRole('option');
  fireEvent.click(within(dlg).getByTestId('pick-category'));
  return items;
};

describe('экипировка: правка во вкладке «Персонаж»', () => {
  it('клик по шлему — окно «Предмет» со «Снять» и «Заменить»; «Снять» кладёт шлем в инвентарь', () => {
    render(<Harness />);
    const helm = wornId(5)!;
    fireEvent.click(cell('equipment:5'));
    const dlg = screen.getByRole('dialog');
    expect(within(dlg).queryByRole('button', { name: t('inv.edit.duplicate', 'ru') })).toBeNull();
    within(dlg).getByRole('button', { name: t('inv.edit.replace', 'ru') });
    fireEvent.click(within(dlg).getByRole('button', { name: t('inv.edit.unequip', 'ru') }));
    expect(wornId(5)).toBeUndefined();
    expect([...last.doc!.character.main, ...last.doc!.character.extra].some((e) => e.itemId === helm)).toBe(true);
  });

  it('пустая ячейка головы — выбор только шлемов: одна группа «Снаряжение», кольца не находятся', () => {
    render(<Harness />);
    fireEvent.click(cell('equipment:5'));
    fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: t('inv.edit.unequip', 'ru') }));
    fireEvent.click(cell('equipment:5'));
    const dlg = screen.getByRole('dialog');
    within(dlg).getByText(t('equip.pick.title', 'ru', { slot: t('equip.head', 'ru') }));
    const groups = [...groupButtons(dlg)].map((b) => b.textContent);
    // сеты из одной части не собираются — остаётся одна группа
    expect(groups).toEqual([t('inv.pick.allCategories', 'ru'), t('pgroup.Equipment' as never, 'ru')]);
    const search = within(dlg).getAllByRole('combobox')[0]!;
    fireEvent.change(search, { target: { value: 'кольцо' } });
    within(dlg).getByText(t('inv.pick.empty', 'ru'));
    // первый шлем сетки надевается
    fireEvent.change(search, { target: { value: '' } });
    const first = dlg.querySelector('.item-pick__grid .item-slot') as HTMLElement;
    fireEvent.click(first);
    const variant = dlg.querySelector('.item-pick__variant') as HTMLElement | null;
    if (variant) fireEvent.click(variant);
    fireEvent.click(within(dlg).getByRole('button', { name: t('equip.pick.equip', 'ru') }));
    expect(cat.items.get(wornId(5)!)!.slot).toBe('Armour_Head');
  });

  it('кольцо: второе такое же в выборе не предлагается', () => {
    render(<Harness />);
    const other = wornId(11)!;
    fireEvent.click(cell('equipment:10'));
    fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: t('inv.edit.replace', 'ru') }));
    const dlg = screen.getByRole('dialog');
    const ids = [...dlg.querySelectorAll('.item-pick__grid .item-slot')].length;
    expect(ids).toBeGreaterThan(10);
    // id второго кольца нет ни в одной ячейке и ни в одном варианте: поиск по имени отладки не находит
    const search = within(dlg).getAllByRole('combobox')[0]!;
    fireEvent.change(search, { target: { value: String(other) } });
    within(dlg).getByText(t('inv.pick.empty', 'ru'));
    // другое кольцо по id находится (поиск по id работает)
    const ring = [...cat.items.values()].find((d) => d.debugName === 'Ring_T1_Ring_of_Mana')!;
    fireEvent.change(search, { target: { value: String(ring.id) } });
    expect(within(dlg).queryByText(t('inv.pick.empty', 'ru'))).toBeNull();
  });
});
