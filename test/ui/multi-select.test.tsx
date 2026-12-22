// @vitest-environment jsdom
// Выделение нескольких ячеек инвентаря (пункт 18 плана 1.5): щелчок, Ctrl, Shift, сброс;
// действия «Макс. стак», «Дублировать», «Удалить» (с подтверждением «ОК») — каждое одним шагом отмены.
import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { useReducer } from 'react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { type CharacterDocument } from '../../src/core/save/document';
import { entryAt, layoutOf, replaceSlots } from '../../src/core/save/inventory-cells';
import { addAt, applyMany, duplicateRoom } from '../../src/core/save/inventory-edit';
import { newEntry } from '../../src/core/save/new-entry';
import { t } from '../../src/i18n';
import { CharacterTab } from '../../src/ui/character/CharacterTab';
import { NO_SELECTION, clickSelect, type Selection } from '../../src/ui/character/cell-select';
import { initialState, reducer, type Action, type EditorState } from '../../src/ui/state/document-store';
import type { SaveSlot } from '../../src/platform/types';
import { openCharacter } from '../open-save';

afterEach(cleanup);
const cat = loadCatalog();
const slot: SaveSlot = { path: 'x', source: 'manual', slot: 0, name: 'T', level: 1, modified: 0 };
const stackDef = [...cat.items.values()].find((d) => d.maxStack >= 100 && !d.levelMax && !d.tpl)!;
let doc: CharacterDocument;
let last: EditorState;
let send: (a: Action) => void;

beforeAll(async () => {
  doc = await openCharacter(new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'preview-character.ksd'))), cat);
});

describe('выделение: щелчок, Ctrl, Shift', () => {
  const order = ['a', 'b', 'c', 'd', 'e'];
  const filled = (k: string) => k !== 'c'; // c — пустая ячейка
  const click = (s: Selection, k: string, ctrl = false, shift = false) => clickSelect(s, k, { ctrl, shift }, order, filled);

  it('щелчок — одна ячейка без пометки; Ctrl добавляет к ней и помечает', () => {
    let s = click(NO_SELECTION, 'b');
    expect(s).toEqual({ keys: ['b'], anchor: 'b', multi: false });
    s = click(s, 'e', true);
    expect(s).toEqual({ keys: ['b', 'e'], anchor: 'e', multi: true });
    s = click(s, 'a', true);
    expect(s.keys).toEqual(['a', 'b', 'e']);
  });
  it('Ctrl по выбранной — убирает; по пустой — ничего', () => {
    let s = click(click(click(NO_SELECTION, 'a'), 'b', true), 'a', true);
    expect(s.keys).toEqual(['b']);
    expect(click(s, 'c', true)).toBe(s);
  });
  it('Shift — ряд от последней выбранной, пустые пропускаются; повторный Shift — от той же', () => {
    let s = click(NO_SELECTION, 'b');
    s = click(s, 'e', false, true);
    expect(s).toEqual({ keys: ['b', 'd', 'e'], anchor: 'b', multi: true });
    s = click(s, 'a', false, true);
    expect(s.keys).toEqual(['a', 'b']);
  });
  it('Ctrl+Shift добавляет ряд; обычный щелчок сбрасывает выделение', () => {
    let s = click(click(NO_SELECTION, 'a'), 'e', true);
    s = click(s, 'd', true, true);
    expect(s.keys).toEqual(['a', 'd', 'e']);
    s = click(s, 'b');
    expect(s).toEqual({ keys: ['b'], anchor: 'b', multi: false });
  });
});

describe('действия над несколькими ячейками (ядро)', () => {
  const model = () => {
    let m = { equipment: [], main: [], extra: [] } as Parameters<typeof applyMany>[0];
    m = addAt(m, 'main:0', newEntry(stackDef.id, 0, 3, 1, cat), cat, new Set(['main:0']));
    m = addAt(m, 'main:1', newEntry(stackDef.id, 1, 5, 1, cat), cat, new Set(['main:1']));
    return m;
  };
  const cells = (n: number) => Array.from({ length: n }, (_, i) => `main:${i}`);
  it('«Макс. стак» не уменьшает стак, который в сейве больше максимума', () => {
    const big = stackDef.maxStack + 7;
    const m = replaceSlots(model(), [['main:2', { ...entryAt(model(), 'main:0')!, count: big }]]);
    expect(entryAt(m, 'main:2')!.count).toBe(big);
    const max = applyMany(m, ['main:0', 'main:2'], 'maxStack', cells(4), cat);
    expect([entryAt(max, 'main:0')!.count, entryAt(max, 'main:2')!.count]).toEqual([stackDef.maxStack, big]);
    expect(applyMany(m, ['main:2'], 'maxStack', cells(4), cat)).toBe(m);
  });
  it('«Макс. стак» и «Удалить» — по всем выбранным', () => {
    const m = model();
    const max = applyMany(m, ['main:0', 'main:1'], 'maxStack', cells(4), cat);
    expect([entryAt(max, 'main:0')!.count, entryAt(max, 'main:1')!.count]).toEqual([stackDef.maxStack, stackDef.maxStack]);
    expect(applyMany(max, ['main:0', 'main:1'], 'maxStack', cells(4), cat)).toBe(max);
    const rm = applyMany(m, ['main:0', 'main:1'], 'remove', cells(4), cat);
    expect([entryAt(rm, 'main:0'), entryAt(rm, 'main:1')]).toEqual([null, null]);
  });
  it('«Дублировать» — всё или ничего: места на все копии нет — без изменений', () => {
    const m = model();
    const dup = applyMany(m, ['main:0', 'main:1'], 'duplicate', cells(4), cat);
    expect([entryAt(dup, 'main:2')!.count, entryAt(dup, 'main:3')!.count]).toEqual([stackDef.maxStack, stackDef.maxStack]);
    expect(duplicateRoom(m, ['main:0', 'main:1'], cells(3))).toEqual({ need: 2, free: 1 });
    expect(applyMany(m, ['main:0', 'main:1'], 'duplicate', cells(3), cat)).toBe(m);
  });
});

function Harness() {
  const [state, dispatch] = useReducer((s: EditorState, a: Action) => reducer(s, a, cat), reducer(initialState, { type: 'loaded', doc, slot }, cat));
  last = state;
  send = (a) => act(() => dispatch(a));
  return <CharacterTab state={state} dispatch={dispatch} cat={cat} lang="ru" />;
}

describe('выделение в инвентаре (вкладка «Персонаж»)', () => {
  const ch = () => last.doc!.character;
  const bag = () => layoutOf(ch(), cat).bag;
  const cell = (key: string) => document.querySelector(`[data-cell="${key}"]`) as HTMLElement;
  const bar = () => screen.queryByTestId('selbar');
  /** Две пустые ячейки инвентаря заполняем складываемым предметом: с ними и работаем. */
  const prepare = () => {
    const free = bag().filter((k) => !entryAt(ch(), k)).slice(0, 2);
    for (const k of free) send({ type: 'itemAdd', key: k, itemId: stackDef.id, count: 2 });
    return free;
  };
  const pickTwo = (a: string, b: string) => { fireEvent.click(cell(a), { ctrlKey: true }); fireEvent.click(cell(b), { ctrlKey: true }); };

  it('Ctrl+щелчок выделяет, окно предмета не открывается; строка действий и «Снять выделение»', () => {
    render(<Harness />);
    const [a, b] = prepare();
    pickTwo(a, b);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(cell(a).dataset.selected).toBe('true');
    expect(cell(b).dataset.selected).toBe('true');
    expect(within(bar()!).getByText(t('inv.sel.count', 'ru', { n: 2 }))).toBeTruthy();
    fireEvent.click(within(bar()!).getByText(t('inv.sel.clear', 'ru')));
    expect(bar()).toBeNull();
    expect(cell(a).dataset.selected).toBeUndefined();
  });

  it('обычный щелчок открывает окно предмета и снимает выделение', () => {
    render(<Harness />);
    const [a, b] = prepare();
    pickTwo(a, b);
    fireEvent.click(cell(a));
    expect(screen.getByRole('dialog')).toBeTruthy();
    expect(bar()).toBeNull();
  });

  it('быстрый доступ в выделение не входит', () => {
    render(<Harness />);
    const quick = layoutOf(ch(), cat).all.find((k) => !bag().includes(k) && !k.startsWith('equipment:') && entryAt(ch(), k));
    if (!quick) return;
    fireEvent.click(cell(quick), { ctrlKey: true });
    expect(cell(quick).dataset.selected).toBeUndefined();
  });

  it('«Макс. стак» — все выбранные до максимума; один Ctrl+Z (отмена) возвращает всё', () => {
    render(<Harness />);
    const [a, b] = prepare();
    pickTwo(a, b);
    const steps = last.history.length;
    fireEvent.click(within(bar()!).getByText(t('inv.sel.maxStack', 'ru')));
    expect([entryAt(ch(), a)!.count, entryAt(ch(), b)!.count]).toEqual([stackDef.maxStack, stackDef.maxStack]);
    expect(last.history.length).toBe(steps + 1);
    send({ type: 'undo' });
    expect([entryAt(ch(), a)!.count, entryAt(ch(), b)!.count]).toEqual([2, 2]);
  });

  it('«Удалить» — только после «ОК»; «Отмена» ничего не трогает; отмена одним шагом', () => {
    render(<Harness />);
    const [a, b] = prepare();
    pickTwo(a, b);
    fireEvent.click(within(bar()!).getByText(t('inv.menu.remove', 'ru')));
    const dlg = screen.getByRole('dialog');
    fireEvent.click(within(dlg).getByText(t('inv.sel.cancel', 'ru')));
    expect(entryAt(ch(), a)).not.toBeNull();
    fireEvent.click(within(bar()!).getByText(t('inv.menu.remove', 'ru')));
    fireEvent.click(within(screen.getByRole('dialog')).getByText('ОК'));
    expect([entryAt(ch(), a), entryAt(ch(), b)]).toEqual([null, null]);
    expect(bar()).toBeNull();
    send({ type: 'undo' });
    expect([entryAt(ch(), a)!.count, entryAt(ch(), b)!.count]).toEqual([2, 2]);
  });

  it('«Дублировать» — копии полной стопкой в свободные ячейки; отмена одним шагом', () => {
    render(<Harness />);
    const [a, b] = prepare();
    pickTwo(a, b);
    const before = bag().filter((k) => entryAt(ch(), k)).length;
    fireEvent.click(within(bar()!).getByText(t('inv.menu.duplicate', 'ru')));
    expect(bag().filter((k) => entryAt(ch(), k)).length).toBe(before + 2);
    send({ type: 'undo' });
    expect(bag().filter((k) => entryAt(ch(), k)).length).toBe(before);
  });

  it('Shift+щелчок — ряд; свободных ячеек меньше, чем копий — «Дублировать» неактивна и сказано почему', () => {
    render(<Harness />);
    // заполняем инвентарь, оставив одну свободную ячейку
    const free = bag().filter((k) => !entryAt(ch(), k));
    for (const k of free.slice(1)) send({ type: 'itemAdd', key: k, itemId: stackDef.id, count: 1 });
    const filled = bag().filter((k) => entryAt(ch(), k) && !entryAt(ch(), k)!.unknown);
    fireEvent.click(cell(filled[0]));
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    fireEvent.click(cell(filled[2]), { shiftKey: true });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(within(bar()!).getByText(t('inv.sel.count', 'ru', { n: 3 }))).toBeTruthy();
    expect(within(bar()!).getByText(t('inv.menu.duplicate', 'ru')).closest('button')!.hasAttribute('disabled')).toBe(true);
    expect(within(bar()!).getByText(t('inv.sel.noRoom', 'ru', { need: 3, free: 1 }))).toBeTruthy();
  });
});
