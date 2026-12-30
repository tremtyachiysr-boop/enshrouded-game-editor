// @vitest-environment jsdom
// Меню правой кнопки у ячеек инвентаря, рюкзака и быстрого доступа: Добавить, Копировать, Вставить, Максимальный стак, Удалить.
import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { useReducer } from 'react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { type CharacterDocument } from '../../src/core/save/document';
import { entryAt, layoutOf } from '../../src/core/save/inventory-cells';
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
let send: (a: Action) => void;

beforeAll(async () => {
  doc = await openCharacter(new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'preview-character.ksd'))), cat);
});

function Harness() {
  const [state, dispatch] = useReducer((s: EditorState, a: Action) => reducer(s, a, cat), reducer(initialState, { type: 'loaded', doc, slot }, cat));
  last = state;
  send = (a) => act(() => dispatch(a));
  return <CharacterTab state={state} dispatch={dispatch} cat={cat} lang="ru" />;
}

const cell = (key: string) => document.querySelector(`[data-cell="${key}"]`) as HTMLElement;
const ch = () => last.doc!.character;
const bag = () => layoutOf(ch(), cat).bag;
const emptyBag = () => bag().find((k) => !entryAt(ch(), k))!;
const menu = () => screen.queryByRole('menu');
const item = (name: string) => within(screen.getByRole('menu')).getByRole('menuitem', { name: t(name as never, 'ru') });
const openMenu = (key: string) => fireEvent.contextMenu(cell(key), { clientX: 100, clientY: 100 });
/** Ячейка инвентаря со складываемым предметом (не неизвестным). */
const stackable = () => bag().find((k) => {
  const e = entryAt(ch(), k);
  return e && !e.unknown && (cat.items.get(e.itemId)?.maxStack ?? 1) > 1;
});

describe('меню ячейки', () => {
  it('пустая ячейка: «Добавить» открывает выбор, «Вставить» без буфера неактивна', () => {
    render(<Harness />);
    openMenu(emptyBag());
    const names = within(menu()!).getAllByRole('menuitem').map((b) => b.textContent);
    expect(names).toEqual([t('inv.menu.add', 'ru'), t('inv.menu.addMany', 'ru'), t('inv.menu.paste', 'ru')]);
    expect(item('inv.menu.paste').hasAttribute('disabled')).toBe(true);
    fireEvent.click(item('inv.menu.add'));
    expect(menu()).toBeNull();
    screen.getByText(t('inv.pick.title', 'ru'));
  });

  it('«Копировать» → «Вставить» в пустую ячейку кладёт ту же запись; на занятой вставка неактивна', () => {
    render(<Harness />);
    const src = bag().find((k) => { const e = entryAt(ch(), k); return e && !e.unknown; })!;
    const orig = entryAt(ch(), src)!;
    openMenu(src);
    expect(item('inv.menu.paste').hasAttribute('disabled')).toBe(true);
    fireEvent.click(item('inv.menu.copy'));
    const to = emptyBag();
    openMenu(to);
    fireEvent.click(item('inv.menu.paste'));
    const got = entryAt(ch(), to)!;
    expect({ ...got, slot: 0 }).toEqual({ ...orig, slot: 0 });
    if (orig.gem) expect(got.gem).not.toBe(orig.gem); // копия, не общий массив
    // буфер остаётся: вставка ещё раз
    const to2 = emptyBag();
    openMenu(to2);
    fireEvent.click(item('inv.menu.paste'));
    expect(entryAt(ch(), to2)?.itemId).toBe(orig.itemId);
    // Ctrl+Z (undo) отменяет вставку
    send({ type: 'undo' });
    expect(entryAt(ch(), to2)).toBeFalsy();
  });

  it('«Максимальный стак» ставит максимум и неактивен на полной стопке', () => {
    render(<Harness />);
    let key = stackable();
    if (!key) {
      // в сейве нет складываемого — кладём сами
      const id = [...cat.items.values()].find((d) => d.maxStack >= 20)!.id;
      key = emptyBag();
      send({ type: 'itemAdd', key, itemId: id, count: 1 });
    } else if (entryAt(ch(), key)!.count >= cat.items.get(entryAt(ch(), key)!.itemId)!.maxStack) {
      send({ type: 'itemEdit', key, count: 1 });
    }
    const max = cat.items.get(entryAt(ch(), key)!.itemId)!.maxStack;
    openMenu(key);
    fireEvent.click(item('inv.menu.maxStack'));
    expect(entryAt(ch(), key)!.count).toBe(max);
    openMenu(key);
    expect(item('inv.menu.maxStack').hasAttribute('disabled')).toBe(true);
  });

  it('«Дублировать»: копия с максимальным стаком в свободную ячейку, Ctrl+Z отменяет; нет места — неактивен', () => {
    render(<Harness />);
    const mat = [...cat.items.values()].find((d) => d.maxStack >= 20 && d.category === 'Materials')!;
    const src = emptyBag();
    send({ type: 'itemAdd', key: src, itemId: mat.id, count: 2 });
    const to = emptyBag();
    openMenu(src);
    fireEvent.click(item('inv.menu.duplicate'));
    expect(menu()).toBeNull();
    expect(entryAt(ch(), to)).toMatchObject({ itemId: mat.id, count: mat.maxStack });
    expect(entryAt(ch(), src)!.count).toBe(2);
    send({ type: 'undo' });
    expect(entryAt(ch(), to)).toBeFalsy();
    // свой контейнер полон — копия уходит в другой (инвентарь ↔ рюкзак)
    const prefix = `${src.split(':')[0]}:`;
    for (const k of bag().filter((k) => k.startsWith(prefix) && !entryAt(ch(), k))) send({ type: 'itemAdd', key: k, itemId: mat.id, count: 1 });
    const other = bag().find((k) => !k.startsWith(prefix) && !entryAt(ch(), k));
    if (other) {
      openMenu(src);
      fireEvent.click(item('inv.menu.duplicate'));
      expect(entryAt(ch(), other)).toMatchObject({ itemId: mat.id, count: mat.maxStack });
    }
    // заполняем все свободные ячейки инвентаря и рюкзака — пункт неактивен
    for (const k of bag().filter((k) => !entryAt(ch(), k))) send({ type: 'itemAdd', key: k, itemId: mat.id, count: 1 });
    openMenu(src);
    expect(item('inv.menu.duplicate').hasAttribute('disabled')).toBe(true);
  }, 30_000);

  it('«Удалить» убирает сразу, без окна подтверждения', () => {
    render(<Harness />);
    const key = bag().find((k) => { const e = entryAt(ch(), k); return e && !e.unknown; })!;
    openMenu(key);
    fireEvent.click(item('inv.menu.remove'));
    expect(entryAt(ch(), key)).toBeFalsy();
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('быстрый доступ — есть меню; экипировка — нет', () => {
    render(<Harness />);
    openMenu('main:16');
    expect(menu()).not.toBeNull();
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(menu()).toBeNull();
    const worn = ch().equipment[0]!;
    openMenu(`equipment:${worn.slot}`);
    expect(menu()).toBeNull();
  });

  it('закрывается кликом мимо и прокруткой', () => {
    render(<Harness />);
    openMenu(emptyBag());
    fireEvent.pointerDown(document.body);
    expect(menu()).toBeNull();
    openMenu(emptyBag());
    fireEvent.scroll(window);
    expect(menu()).toBeNull();
  });
});

describe('хранилище: itemPaste', () => {
  it('в занятую ячейку и в экипировку — без изменений', () => {
    const s = reducer(initialState, { type: 'loaded', doc, slot }, cat);
    const c = s.doc!.character;
    const busy = layoutOf(c, cat).bag.find((k) => { const e = entryAt(c, k); return e && !e.unknown; })!;
    const entry = entryAt(c, busy)!;
    expect(reducer(s, { type: 'itemPaste', key: busy, entry }, cat)).toBe(s);
    expect(reducer(s, { type: 'itemPaste', key: 'equipment:99', entry }, cat)).toBe(s);
  });
});

describe('«Добавить несколько»', () => {
  const dlg = () => screen.getByRole('dialog');
  const btn = (name: string) => within(dlg()).getByRole('button', { name });
  /** Ячейки окна выбора с одним вариантом (клик сразу выбирает). */
  const singles = () => [...dlg().querySelectorAll('.item-pick__cell')].filter((c) => !c.querySelector('[data-testid="pick-badge"]'))
    .map((c) => c.querySelector('button.item-slot') as HTMLElement);
  const fillBagLeaving = (free: number) => {
    const empty = bag().filter((k) => !entryAt(ch(), k));
    const id = [...cat.items.values()].find((d) => d.maxStack >= 20)!.id;
    for (const k of empty.slice(free)) send({ type: 'itemAdd', key: k, itemId: id, count: 1 });
  };

  it('мультивыбор: «Добавить: N», «Очистить»; кладёт с выбранной ячейки, складываемые — полной стопкой', () => {
    render(<Harness />);
    const start = emptyBag();
    openMenu(start);
    fireEvent.click(item('inv.menu.addMany'));
    within(dlg()).getByText(t('inv.pick.multiTitle', 'ru'));
    expect(btn(t('inv.pick.addN', 'ru', { n: 0 })).hasAttribute('disabled')).toBe(true);
    const [a, b, c] = singles();
    fireEvent.click(a!); fireEvent.click(b!); fireEvent.click(c!);
    fireEvent.click(c!); // повторный клик снимает выбор
    expect(btn(t('inv.pick.addN', 'ru', { n: 2 })).hasAttribute('disabled')).toBe(false);
    fireEvent.click(btn(t('inv.pick.clear', 'ru')));
    btn(t('inv.pick.addN', 'ru', { n: 0 }));
    fireEvent.click(a!); fireEvent.click(b!);
    const before = bag().filter((k) => entryAt(ch(), k)).length;
    fireEvent.click(btn(t('inv.pick.addN', 'ru', { n: 2 })));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(bag().filter((k) => entryAt(ch(), k)).length).toBe(before + 2);
    const first = entryAt(ch(), start)!;
    expect(first.count).toBe(cat.items.get(first.itemId)!.maxStack || 1);
    // одно действие — один Ctrl+Z
    send({ type: 'undo' });
    expect(bag().filter((k) => entryAt(ch(), k)).length).toBe(before);
  }, 30_000);

  it('больше свободных ячеек выбрать нельзя', () => {
    render(<Harness />);
    fillBagLeaving(2);
    openMenu(emptyBag());
    fireEvent.click(item('inv.menu.addMany'));
    const [a, b, c] = singles();
    fireEvent.click(a!); fireEvent.click(b!); fireEvent.click(c!);
    within(dlg()).getByText(new RegExp(t('inv.pick.multiFull', 'ru')));
    btn(t('inv.pick.addN', 'ru', { n: 2 }));
  }, 30_000);
});

describe('хранилище: itemAddMany с full и start', () => {
  it('полная стопка и начало с ячейки быстрого доступа', () => {
    const quick = 'main:16';
    const s = reducer(reducer(initialState, { type: 'loaded', doc, slot }, cat), { type: 'itemRemove', key: quick }, cat);
    expect(entryAt(s.doc!.character, quick)).toBeNull();
    const mat = [...cat.items.values()].find((d) => d.maxStack >= 20 && d.category === 'Materials')!;
    const n = reducer(s, { type: 'itemAddMany', items: [{ itemId: mat.id }], full: true, start: quick }, cat);
    expect(entryAt(n.doc!.character, quick)).toMatchObject({ itemId: mat.id, count: mat.maxStack });
    // в экипировку start не ведёт
    const e = reducer(s, { type: 'itemAddMany', items: [{ itemId: mat.id }], start: 'equipment:15' }, cat);
    expect(e.doc!.character.equipment).toEqual(s.doc!.character.equipment);
  });
});
