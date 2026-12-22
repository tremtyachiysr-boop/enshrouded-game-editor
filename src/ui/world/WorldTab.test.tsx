// @vitest-environment jsdom
// Вкладка «Сундуки»: сундук как инвентарь (сетка ячеек, окно предмета, меню, выбор), поиск по миру, правки -> наверх (общая «Сохранить»).
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { loadCatalog } from '../../core/data/catalog';
import type { KnownItem } from '../../core/save/model.gen';
import { SUMMONER_ID, shownItem } from '../character/item-view';
import { applyChestAction, chestEntries, editsOf } from './chest-edit';
import type { WorldApi, WorldChest, WorldItem, WorldOpened } from './world-api';
import { nameProblem, searchWorld } from './world-edits';
import { WorldTab, chestSaveLines, type ChestReport } from './WorldTab';
import { worldSource } from './WorldPicker';

afterEach(cleanup);

const cat = loadCatalog();
const byDebug = (name: string) => [...cat.items.values()].find((d) => d.debugName === name)!;
const stack = [...cat.items.values()].find((d) => d.maxStack >= 100 && !d.levelMax)!;
const leveled = [...cat.items.values()].find((d) => (d.levelMax ?? 0) > 5 && d.maxStack === 1 && !d.tpl)!;
const chestDef = byDebug('Prop_Storage_72_T6_Magic');
const box24 = byDebug('Prop_Storage_24_T1_Box');
const box32 = byDebug('Prop_Storage_32_T2_Box');
const box40 = byDebug('Prop_Storage_40_T3_Box');
const fenrig = byDebug('NPC_Assistant_Crafter_Farmer_01_Fenrig');

// магические сундуки (id предметов): 24, 32, 40, 56
const [M24, M32, M40, M56] = [4044650321, 2463706463, 3681207826, 4157937420];
const rec =(slot: number, id: number, count: number, level: number | null = null): KnownItem =>
  ({ slot, id, count, level, durability: null, pair: null, color: null, upgrades: null, gem: null, rest: '' });
const item = (r: KnownItem): WorldItem => ({ slot: r.slot, id: r.id, count: r.count, flags: r.level !== null ? 1 : 0, level: r.level, item: r });

const chests: WorldChest[] = [
  { at: 100, prefab: chestDef.id, capacity: 72, readOnly: null, upgrades: [], enchant: null, items: [item(rec(0, stack.id, 10)), item(rec(3, leveled.id, 1, 2)), item(rec(9, stack.id, 0))] },
  { at: 300, prefab: chestDef.id, capacity: 72, readOnly: 'пересечение', upgrades: [], enchant: null, items: [item(rec(1, stack.id, 5))] },
  { at: 500, prefab: chestDef.id, capacity: 72, readOnly: null, upgrades: [], enchant: null, items: [item(rec(0, fenrig.id, 1))] },
  { at: 700, prefab: box24.id, capacity: 24, readOnly: null, items: [item(rec(2, leveled.id, 1, 2))],
    upgrades: [{ prefab: box32.id, capacity: 32 }, { prefab: box40.id, capacity: 40 }],
    enchant: { prefab: M24, capacity: 24, upgrades: [{ prefab: M32, capacity: 32 }, { prefab: M40, capacity: 40 }, { prefab: M56, capacity: 56 }, { prefab: chestDef.id, capacity: 72 }] } },
];
const opened: WorldOpened = { sha256: 'abc', name: 'SR', chests, problem: null };

function api(): WorldApi {
  return { chests: vi.fn(async () => opened), writeSlot: vi.fn() };
}

describe('сундук как инвентарь', () => {
  it('житель в записи — это посох призыва (как молот с чертежом)', () => {
    expect(shownItem(cat, fenrig.id)).toEqual({ id: SUMMONER_ID, held: { kind: 'summon', id: fenrig.id } });
    expect(shownItem(cat, stack.id)).toEqual({ id: stack.id });
  });
  it('правка — те же функции, что у инвентаря; список правок — содержимое целиком', () => {
    const base = chestEntries(chests[0], cat);
    let e = applyChestAction(base, 72, { type: 'itemEdit', key: 'main:0', count: 20 }, cat);
    e = applyChestAction(e, 72, { type: 'itemMove', from: 'main:3', to: 'main:71' }, cat);
    e = applyChestAction(e, 72, { type: 'itemAdd', key: 'main:5', itemId: stack.id, count: 7 }, cat);
    // запись с количеством 0 — пустая ячейка (как в инвентаре), но сама запись сохраняется
    expect(applyChestAction(e, 72, { type: 'itemRemove', key: 'main:9' }, cat)).toBe(e);
    // вне сундука не кладём
    expect(applyChestAction(e, 72, { type: 'itemAdd', key: 'main:72', itemId: stack.id, count: 1 }, cat)).toBe(e);
    const edits = editsOf(chests, { 100: e }, cat, null, 'SR');
    expect(edits).toEqual([{
      kind: 'chest', chest: 100, prefab: chestDef.id, before: chests[0].items.map((i) => i.item),
      after: [rec(0, stack.id, 20), rec(5, stack.id, 7), rec(9, stack.id, 0), rec(71, leveled.id, 1, 2)],
    }]);
    // вернули как было — правки нет
    expect(editsOf(chests, { 100: base }, cat, 'SR', 'SR')).toEqual([]);
  });
  it('имя мира', () => {
    expect(nameProblem('SR')).toBeNull();
    expect(nameProblem('')).toBe('empty');
    expect(nameProblem(' a')).toBe('spaces');
    expect(nameProblem('я'.repeat(16))).toBe('long');
    expect(nameProblem('a\tb')).toBe('control');
  });
  it('поиск по всем сундукам, без пустых записей', () => {
    const hits = searchWorld(chests, stack.debugName.toLowerCase(), () => '', cat);
    expect(hits.map((h) => [h.index, h.item.slot])).toEqual([[0, 0], [1, 1]]);
  });
});

describe('WorldTab', () => {
  let last: ChestReport | null = null;
  const show = (a: WorldApi, extra: Partial<Parameters<typeof WorldTab>[0]> = {}) =>
    render(<WorldTab worldPath="w/world0.ksd" cat={cat} lang="ru" busy={false} reloadKey="k" onEdits={(r) => { last = r; }} api={a} {...extra} />);
  const cell = (n: number) => document.querySelector(`[data-testid="chest"] [data-cell="main:${n}"]`) as HTMLElement;
  const edits = () => last?.edits ?? [];

  it('сетка по вместимости, своей кнопки записи нет, переименование — правкой наверх', async () => {
    show(api());
    await waitFor(() => screen.getByText('Сундук 1'));
    expect(screen.queryByText(/Сундуков: /)).toBeNull();
    expect(screen.queryByRole('button', { name: 'Записать в мир' })).toBeNull();
    expect(document.querySelectorAll('[data-testid="chest"] [data-cell]').length).toBe(72);
    expect(cell(0).dataset.filled).toBe('true');
    expect(cell(9).dataset.filled).toBe('false');
    expect(edits()).toEqual([]);
    fireEvent.change(screen.getByLabelText('Новое имя мира'), { target: { value: 'Тест' } });
    expect(edits()).toEqual([{ kind: 'rename', name: 'Тест' }]);
    expect(last).toMatchObject({ path: 'w/world0.ksd', sha: 'abc', badName: false, rename: { a: 'SR', b: 'Тест' } });
    expect(chestSaveLines(last!, 'ru')).toEqual(['Имя мира: «SR» → «Тест»']);
    fireEvent.change(screen.getByLabelText('Новое имя мира'), { target: { value: ' плохое' } });
    expect(last!.badName).toBe(true);
  });

  it('значок мира — по его папке: локальный мир у персонажа Steam помечен как локальный', () => {
    expect(worldSource('C:\\Users\\u\\Saved Games\\keen games\\Enshrouded\\default\\world1.ksd', 'steam')).toBe('local');
    expect(worldSource('C:\\Steam\\userdata\\42\\1203620\\remote\\world0.ksd', 'local')).toBe('steam');
    expect(worldSource('D:\\копия\\world0.ksd', 'manual')).toBe('manual');
  });

  it('С2: часть сундуков не прочитана — заметка с числом; нет таких — заметки нет', async () => {
    const withUnread: WorldApi = { chests: vi.fn(async () => ({ ...opened, unread: 2 })), writeSlot: vi.fn() };
    show(withUnread);
    await waitFor(() => screen.getByText('Сундук 1'));
    expect(screen.getByTestId('world-unread').textContent).toBe('Часть сундуков не прочитана: 2. Программа их не показывает и не меняет.');
    cleanup();
    show(api());
    await waitFor(() => screen.getByText('Сундук 1'));
    expect(screen.queryByTestId('world-unread')).toBeNull();
  });

  it('меню правой кнопки: удалить предмет -> правка сундука целиком', async () => {
    show(api());
    await waitFor(() => screen.getByText('Сундук 1'));
    fireEvent.contextMenu(cell(0), { clientX: 10, clientY: 10 });
    fireEvent.click(within(screen.getByRole('menu')).getByText('Удалить'));
    expect(cell(0).dataset.filled).toBe('false');
    expect(screen.getByText('Изменений: 1')).toBeTruthy();
    expect(chestSaveLines(last!, 'ru')).toEqual(['Сундуков изменено: 1']);
    expect(edits()).toEqual([{ kind: 'chest', chest: 100, prefab: chestDef.id, before: chests[0].items.map((i) => i.item),
      after: [rec(3, leveled.id, 1, 2), rec(9, stack.id, 0)] }]);
  });

  it('щелчок по предмету — окно «Предмет», по пустой ячейке — выбор предмета', async () => {
    show(api());
    await waitFor(() => screen.getByText('Сундук 1'));
    fireEvent.click(cell(0));
    expect(screen.getByRole('dialog')).toBeTruthy();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    cleanup();
    show(api());
    await waitFor(() => screen.getByText('Сундук 1'));
    fireEvent.click(cell(1));
    expect(screen.getByRole('dialog')).toBeTruthy();
  });

  it('идёт запись — ячейки без правки', async () => {
    show(api(), { busy: true });
    await waitFor(() => screen.getByText('Сундук 1'));
    expect(cell(1).tagName).toBe('DIV');
  });

  it('новый reloadKey — мир перечитывается, правки сброшены', async () => {
    const a = api();
    const r = show(a);
    await waitFor(() => screen.getByText('Сундук 1'));
    fireEvent.change(screen.getByLabelText('Новое имя мира'), { target: { value: 'Тест' } });
    expect(edits().length).toBe(1);
    r.rerender(<WorldTab worldPath="w/world0.ksd" cat={cat} lang="ru" busy={false} reloadKey="k2" onEdits={(x) => { last = x; }} api={a} />);
    await waitFor(() => expect(edits()).toEqual([]));
    expect(a.chests).toHaveBeenCalledTimes(2);
  });

  it('сундук «только для чтения» — ячейки без правки', async () => {
    show(api());
    await waitFor(() => screen.getByText('Сундук 2'));
    fireEvent.click(screen.getByText('Сундук 2'));
    expect(screen.getByText('Только просмотр')).toBeTruthy();
    expect(cell(1).tagName).toBe('DIV');
  });

  it('посох призыва в сундуке показан посохом, житель — подписью', async () => {
    show(api());
    await waitFor(() => screen.getByText('Сундук 3'));
    fireEvent.click(screen.getByText('Сундук 3'));
    const label = cell(0).getAttribute('aria-label') ?? '';
    expect(label).toMatch(/^Посох призыва — /);
    expect(label).toContain(cat.text(fenrig.nameKey!, 'ru'));
  });

  it('улучшение сундука: золотая «+» после последней ячейки, сразу новые ячейки, правки — улучшение и содержимое', async () => {
    show(api());
    await waitFor(() => screen.getByText('Сундук 4'));
    expect(screen.queryByRole('button', { name: 'Улучшить сундук' })).toBeNull();
    fireEvent.click(screen.getByText('Сундук 4'));
    const grid = document.querySelector('[data-testid="chest"]')!;
    expect(grid.querySelectorAll('[data-cell]').length).toBe(24);
    const plus = screen.getByRole('button', { name: 'Улучшить сундук' });
    expect(grid.lastElementChild!.contains(plus)).toBe(true);
    fireEvent.click(plus);
    expect(grid.querySelectorAll('[data-cell]').length).toBe(32);
    expect(cell(2).dataset.filled).toBe('true');
    fireEvent.click(screen.getByRole('button', { name: 'Улучшить сундук' }));
    expect(grid.querySelectorAll('[data-cell]').length).toBe(40);
    expect(screen.queryByRole('button', { name: 'Улучшить сундук' })).toBeNull();
    fireEvent.contextMenu(cell(2), { clientX: 10, clientY: 10 });
    fireEvent.click(within(screen.getByRole('menu')).getByText('Удалить'));
    expect(chestSaveLines(last!, 'ru')).toContain('Сундуков улучшено: 1');
    expect(edits()).toEqual([
      { kind: 'upgrade', chest: 700, prefab: box24.id, to: box40.id },
      { kind: 'chest', chest: 700, prefab: box24.id, before: [rec(2, leveled.id, 1, 2)], after: [] },
    ]);
  });

  it('«Максимальный стак»: складываемые предметы сундука — до максимума, пустые записи и нескладываемые не трогает', async () => {
    show(api());
    await waitFor(() => screen.getByText('Сундук 1'));
    const btn = screen.getByRole('button', { name: 'Максимальный стак' });
    expect(btn.getAttribute('title')).toBe('Все предметы сундука, что складываются, — до максимального стака');
    fireEvent.click(btn);
    expect(edits()).toEqual([{ kind: 'chest', chest: 100, prefab: chestDef.id, before: chests[0].items.map((i) => i.item),
      after: [rec(0, stack.id, stack.maxStack), rec(3, leveled.id, 1, 2), rec(9, stack.id, 0)] }]);
    // всё уже на максимуме — кнопка закрыта
    expect((screen.getByRole('button', { name: 'Максимальный стак' }) as HTMLButtonElement).disabled).toBe(true);
    // сундук только для просмотра — кнопки нет
    fireEvent.click(screen.getByText('Сундук 2'));
    expect(screen.queryByRole('button', { name: 'Максимальный стак' })).toBeNull();
  });

  it('зачарование: кнопка только у обычного сундука; вид магический того же размера, предметы остаются', async () => {
    show(api());
    await waitFor(() => screen.getByText('Сундук 4'));
    // у магического (сундук 1) кнопки нет
    expect(screen.queryByRole('button', { name: 'Зачаровать' })).toBeNull();
    fireEvent.click(screen.getByText('Сундук 4'));
    const btn = screen.getByRole('button', { name: 'Зачаровать' });
    expect(btn.getAttribute('title')).toBe('Зачаровать сундук: станет магическим, предметы останутся');
    fireEvent.click(btn);
    expect(screen.queryByRole('button', { name: 'Зачаровать' })).toBeNull();
    expect(document.querySelectorAll('[data-testid="chest"] [data-cell]').length).toBe(24);
    expect(cell(2).dataset.filled).toBe('true');
    expect(edits()).toEqual([{ kind: 'upgrade', chest: 700, prefab: box24.id, to: M24 }]);
    expect(chestSaveLines(last!, 'ru')).toContain('Сундуков улучшено: 1');
    expect(screen.getByText('Сундук 4').closest('button')!.classList.contains('is-changed')).toBe(true);
  });

  it('зачаровать и увеличить: «+» идёт по магической цепочке, одна правка с конечным видом', async () => {
    show(api());
    await waitFor(() => screen.getByText('Сундук 4'));
    fireEvent.click(screen.getByText('Сундук 4'));
    fireEvent.click(screen.getByRole('button', { name: 'Зачаровать' }));
    fireEvent.click(screen.getByRole('button', { name: 'Улучшить сундук' }));
    expect(document.querySelectorAll('[data-testid="chest"] [data-cell]').length).toBe(32);
    expect(edits()).toEqual([{ kind: 'upgrade', chest: 700, prefab: box24.id, to: M32 }]);
    for (let i = 0; i < 3; i++) fireEvent.click(screen.getByRole('button', { name: 'Улучшить сундук' }));
    expect(document.querySelectorAll('[data-testid="chest"] [data-cell]').length).toBe(72);
    expect(screen.queryByRole('button', { name: 'Улучшить сундук' })).toBeNull();
    expect(edits()).toEqual([{ kind: 'upgrade', chest: 700, prefab: box24.id, to: chestDef.id }]);
    // «Отменить изменения» снимает и зачарование, и размер
    fireEvent.click(screen.getByRole('button', { name: 'Отменить изменения' }));
    expect(document.querySelectorAll('[data-testid="chest"] [data-cell]').length).toBe(24);
    expect(screen.getByRole('button', { name: 'Зачаровать' })).toBeTruthy();
    expect(edits()).toEqual([]);
  });

  it('улучшил, потом зачаровал: размер сохраняется, цель — магический того же размера', async () => {
    show(api());
    await waitFor(() => screen.getByText('Сундук 4'));
    fireEvent.click(screen.getByText('Сундук 4'));
    fireEvent.click(screen.getByRole('button', { name: 'Улучшить сундук' }));
    fireEvent.click(screen.getByRole('button', { name: 'Зачаровать' }));
    expect(document.querySelectorAll('[data-testid="chest"] [data-cell]').length).toBe(32);
    expect(edits()).toEqual([{ kind: 'upgrade', chest: 700, prefab: box24.id, to: M32 }]);
  });

  it('«Отменить изменения» возвращает прежний размер сундука', async () => {
    show(api());
    await waitFor(() => screen.getByText('Сундук 4'));
    fireEvent.click(screen.getByText('Сундук 4'));
    fireEvent.click(screen.getByRole('button', { name: 'Улучшить сундук' }));
    expect(document.querySelectorAll('[data-testid="chest"] [data-cell]').length).toBe(32);
    fireEvent.click(screen.getByRole('button', { name: 'Отменить изменения' }));
    expect(document.querySelectorAll('[data-testid="chest"] [data-cell]').length).toBe(24);
    expect(edits()).toEqual([]);
  });

  it('подсветка «изменён» — по сравнению с исходным: удалил и вернул тот же предмет — не подсвечен', async () => {
    show(api());
    await waitFor(() => screen.getByText('Сундук 1'));
    const btn = () => screen.getByText('Сундук 1').closest('button')!;
    const menu = (label: string) => {
      fireEvent.contextMenu(cell(0), { clientX: 10, clientY: 10 });
      fireEvent.click(within(screen.getByRole('menu')).getByText(label));
    };
    menu('Копировать');
    menu('Удалить');
    expect(btn().classList.contains('is-changed')).toBe(true);
    menu('Вставить');
    expect(edits()).toEqual([]);
    expect(btn().classList.contains('is-changed')).toBe(false);
  });

  it('название сундука из игры — в списке и в заголовке окна сундука', async () => {
    const named = { ...opened, chests: chests.map((c, i) => (i === 2 ? { ...c, name: 'Еда' } : c)) };
    show({ chests: vi.fn(async () => named), writeSlot: vi.fn() });
    await waitFor(() => screen.getByText('Сундук 3 · Еда'));
    expect(screen.getByText('Сундук 1')).toBeTruthy();
    fireEvent.click(screen.getByText('Сундук 3 · Еда'));
    expect(screen.getAllByText((_, el) => !!el?.textContent?.startsWith('Сундук 3 · Еда —')).length).toBeGreaterThan(0);
  });

  it('поиск: заголовок «Найти предмет», в поле — подсказка бегущей строкой', async () => {
    show(api());
    await waitFor(() => screen.getByText('Сундук 1'));
    const field = screen.getByLabelText('Найти предмет') as HTMLInputElement;
    expect(screen.getByText('Поиск по названию (рус., англ.)')).toBeTruthy();
    fireEvent.change(field, { target: { value: stack.debugName } });
    expect(screen.getByText('Найдено в сундуках: 2, всего 15 шт.')).toBeTruthy();
  });
});

describe('сундук: выделение нескольких ячеек и отмена', () => {
  let last: ChestReport | null = null;
  const undo = { current: null as ((redo: boolean) => void) | null };
  const show = (extra: Partial<Parameters<typeof WorldTab>[0]> = {}) =>
    render(<WorldTab worldPath="w/world0.ksd" cat={cat} lang="ru" busy={false} reloadKey="k" onEdits={(r) => { last = r; }} api={api()} undoRef={undo} {...extra} />);
  const cell = (n: number) => document.querySelector(`[data-testid="chest"] [data-cell="main:${n}"]`) as HTMLElement;
  const bar = () => screen.queryByTestId('selbar');
  const after = () => (last?.edits.find((e) => e.kind === 'chest') as { after: KnownItem[] } | undefined)?.after;

  it('Shift — ряд по предметам сундука; «Удалить» с «ОК»; один шаг отмены и возврат', async () => {
    show();
    await waitFor(() => screen.getByText('Сундук 1'));
    fireEvent.click(cell(0), { ctrlKey: true });
    fireEvent.click(cell(5), { shiftKey: true });
    // пустые ячейки 1, 2, 4, 5 и пустая запись 9 не выбираются
    expect(within(bar()!).getByText('Выбрано: 2')).toBeTruthy();
    expect(cell(3).dataset.selected).toBe('true');
    fireEvent.click(within(bar()!).getByText('Удалить'));
    fireEvent.click(within(screen.getByRole('dialog')).getByText('ОК'));
    expect(cell(0).dataset.filled).toBe('false');
    expect(cell(3).dataset.filled).toBe('false');
    expect(after()).toEqual([rec(9, stack.id, 0)]);
    act(() => undo.current!(false));
    expect(cell(0).dataset.filled).toBe('true');
    expect(cell(3).dataset.filled).toBe('true');
    expect(last!.edits).toEqual([]);
    act(() => undo.current!(true));
    expect(cell(0).dataset.filled).toBe('false');
  });

  it('«Макс. стак» и «Дублировать» по выбранным — одной правкой сундука', async () => {
    show();
    await waitFor(() => screen.getByText('Сундук 1'));
    fireEvent.click(cell(0), { ctrlKey: true });
    fireEvent.click(cell(3), { ctrlKey: true });
    fireEvent.click(within(bar()!).getByText('Макс. стак'));
    expect(after()).toEqual([rec(0, stack.id, stack.maxStack), rec(3, leveled.id, 1, 2), rec(9, stack.id, 0)]);
    fireEvent.click(within(bar()!).getByText('Дублировать'));
    // копии — в первые свободные ячейки (1 и 2)
    expect(cell(1).dataset.filled).toBe('true');
    expect(cell(2).dataset.filled).toBe('true');
    act(() => undo.current!(false));
    expect(cell(1).dataset.filled).toBe('false');
    expect(after()).toEqual([rec(0, stack.id, stack.maxStack), rec(3, leveled.id, 1, 2), rec(9, stack.id, 0)]);
  });

  it('сундук «только просмотр» — выделения нет', async () => {
    show();
    await waitFor(() => screen.getByText('Сундук 2'));
    fireEvent.click(screen.getByText('Сундук 2'));
    fireEvent.click(document.querySelector('[data-testid="chest"] [data-cell="main:1"]') as HTMLElement, { ctrlKey: true });
    expect(bar()).toBeNull();
    expect((document.querySelector('[data-testid="chest"] [data-cell="main:1"]') as HTMLElement).dataset.selected).toBeUndefined();
  });
});
