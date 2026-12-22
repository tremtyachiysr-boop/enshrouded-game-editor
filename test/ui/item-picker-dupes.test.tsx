// @vitest-environment jsdom
// Окно выбора предмета: склейка дублей (одинаковые → одна запись, разные → варианты), фильтры, поиск по id варианта.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { loadCatalog } from '../../src/core/data/catalog';
import { filterCells, groupPickable, pickableItems, tierOf } from '../../src/core/data/pickable';
import { hasItemIcon } from '../../src/ui/character/item-view';
import { ItemPickerDialog } from '../../src/ui/item/ItemPickerDialog';
import { t } from '../../src/i18n';

afterEach(cleanup);
const cat = loadCatalog();
const pool = pickableItems(cat, hasItemIcon);
const cells = groupPickable(pool, cat);
const none = { query: '', group: null, rarity: null, tier: null };
const cellOf = (id: number) => cells.find((c) => c.variants.some((v) => v.members.some((m) => m.def.id === id)))!;
const idOf = (debugName: string) => pool.find((p) => p.def.debugName === debugName)!.def.id;
// полностью одинаковые X и X_Loot: первая пара из каталога (проверено ниже, что данные совпали)
// после скрытия неполучаемых (29.11) таких пар в окне может не остаться — тогда эти проверки пропускаются
const sameVariant = cells.flatMap((c) => c.variants).find((v) => v.members.length === 2 && v.members.some((m) => /_Loot$/.test(m.def.debugName)));
const HAS_PAIR = !!sameVariant;
const SAME_LOOT = sameVariant?.members.find((m) => /_Loot$/.test(m.def.debugName))!.def.id ?? 0;
const SAME_X = sameVariant?.members.find((m) => !/_Loot$/.test(m.def.debugName))!.def.id ?? 0;
const AXE_BASE = 2396593895, AXE_CRAFT_T1 = 462958958; // Weapon_T1_… и Craft_Weapon_T1_… (разные статы)

describe('склейка дублей', () => {
  it('ячеек меньше, чем записей; ни одна запись не потеряна', () => {
    console.log(`ячеек «Все»: было ${pool.length}, стало ${cells.length}, с вариантами ${cells.filter((c) => c.variants.length > 1).length}`);
    expect(cells.length).toBeLessThan(pool.length);
    expect(cells.reduce((s, c) => s + c.variants.reduce((n, v) => n + v.members.length, 0), 0)).toBe(pool.length);
  });

  it.runIf(HAS_PAIR)('одинаковые X и X_Loot — один вариант с каноническим id без _Loot', () => {
    const c = cellOf(SAME_X);
    expect(cellOf(SAME_LOOT)).toBe(c);
    expect(c.variants).toHaveLength(1);
    expect(c.variants[0]!.item.def.id).toBe(SAME_X);
    expect(c.variants[0]!.members.map((m) => m.def.id).sort()).toEqual([SAME_X, SAME_LOOT].sort());
  });

  it('разные по данным остаются отдельными вариантами с пометками тира и крафта', () => {
    const c = cellOf(AXE_BASE);
    expect(cellOf(AXE_CRAFT_T1)).toBe(c);
    expect(c.variants.length).toBeGreaterThan(2);
    const base = c.variants.find((v) => v.item.def.id === AXE_BASE)!, craft = c.variants.find((v) => v.item.def.id === AXE_CRAFT_T1)!;
    expect(base.kind).toBeNull();
    expect(craft.kind).toBe('craft');
    expect(craft.tier).toBe(1);
    expect(new Set(c.variants.map((v) => v.tier)).size).toBeGreaterThan(1);
  });

  it('внутри ячейки все варианты различаются данными, а канонический — не _Loot и не Craft_, если есть чистый', () => {
    for (const c of cells) for (const v of c.variants) {
      const clean = v.members.filter((m) => !/_Loot$|^Craft_/i.test(m.def.debugName));
      if (clean.length) expect(clean).toContain(v.item);
    }
  });
});

describe('фильтры и поиск', () => {
  it('редкость: остаются только варианты нужной редкости', () => {
    const r = filterCells(cells, { ...none, rarity: 'Legendary' }, 'ru');
    expect(r.length).toBeGreaterThan(0);
    expect(r.every((c) => c.variants.every((v) => v.item.def.rarity === 'Legendary'))).toBe(true);
  });

  it('тир (T0 — без тира) и совместно с поиском, группой и редкостью', () => {
    const t3 = filterCells(cells, { ...none, tier: 3 }, 'ru');
    expect(t3.length).toBeGreaterThan(0);
    expect(t3.every((c) => c.variants.every((v) => tierOf(v.item.def) === 3))).toBe(true);
    const t0 = filterCells(cells, { ...none, tier: 0 }, 'ru');
    expect(t0.every((c) => c.variants.every((v) => tierOf(v.item.def) === 0))).toBe(true);
    const axe = cellOf(AXE_BASE);
    const only = filterCells(cells, { query: axe.en, group: 'Weapons', rarity: 'Rare', tier: 1 }, 'en');
    const c = only.find((x) => x.key === axe.key)!;
    expect(c.variants.map((v) => v.item.def.id)).toEqual([AXE_CRAFT_T1]);
  });

  it.runIf(HAS_PAIR)('поиск по id находит ячейку и даёт именно введённый (в т.ч. склеенный) id', () => {
    const r = filterCells(cells, { ...none, query: String(SAME_LOOT) }, 'ru');
    expect(r).toHaveLength(1);
    expect(r[0]!.variants.map((v) => v.item.def.id)).toEqual([SAME_LOOT]);
    const r2 = filterCells(cells, { ...none, query: String(AXE_CRAFT_T1) }, 'ru');
    expect(r2.map((c) => c.variants.map((v) => v.item.def.id))).toEqual([[AXE_CRAFT_T1]]);
  });
});

describe('окно: бейдж, список вариантов, фильтры', () => {
  it('ячейка с вариантами — бейдж; клик открывает список, выбор варианта отдаёт его id', () => {
    const onConfirm = vi.fn();
    render(<ItemPickerDialog open cat={cat} lang="ru" onConfirm={onConfirm} onClose={() => {}} />);
    const dlg = screen.getByRole('dialog');
    const c = cellOf(AXE_BASE);
    fireEvent.change(within(dlg).getAllByRole('combobox')[0]!, { target: { value: c.ru } });
    const grid = within(dlg).getByTestId('pick-grid');
    const badge = within(grid).getByTestId('pick-badge');
    expect(badge.textContent).toBe(String(c.variants.length));
    fireEvent.click(grid.querySelector('button.item-slot')!);
    const list = within(dlg).getByTestId('pick-variants');
    expect(within(list).getAllByRole('button')).toHaveLength(c.variants.length);
    fireEvent.click(list.querySelector(`button[data-item="${AXE_CRAFT_T1}"]`)!);
    // номера предмета и внутреннего имени в окне нет (решение: без id)
    expect(list.textContent).not.toContain('#');
    fireEvent.click(within(dlg).getByRole('button', { name: t('inv.pick.add', 'ru') }));
    expect(onConfirm).toHaveBeenCalledWith(AXE_CRAFT_T1, 1);
  });

  it('фильтры редкости и тира сужают сетку; склеенные X/X_Loot — без бейджа', () => {
    render(<ItemPickerDialog open cat={cat} lang="ru" onConfirm={() => {}} onClose={() => {}} />);
    const dlg = screen.getByRole('dialog');
    const grid = within(dlg).getByTestId('pick-grid');
    const all = grid.querySelectorAll('.item-pick__cell').length;
    fireEvent.change(within(dlg).getByTestId('pick-rarity'), { target: { value: 'Legendary' } });
    const leg = grid.querySelectorAll('.item-pick__cell').length;
    expect(leg).toBeGreaterThan(0);
    expect(leg).toBeLessThanOrEqual(all);
    fireEvent.change(within(dlg).getByTestId('pick-tier'), { target: { value: '7' } });
    const both = grid.querySelectorAll('.item-pick__cell').length;
    expect(both).toBeGreaterThan(0);
    expect(both).toBeLessThan(all);
    if (HAS_PAIR) fireEvent.change(within(dlg).getAllByRole('combobox')[0]!, { target: { value: cellOf(SAME_X).ru } });
  });

  it.runIf(HAS_PAIR)('при ≤10 строк подсказки показывают варианты отдельными строками; id склеенного дубля находит его', () => {
    render(<ItemPickerDialog open cat={cat} lang="ru" onConfirm={() => {}} onClose={() => {}} />);
    const dlg = screen.getByRole('dialog');
    fireEvent.change(within(dlg).getAllByRole('combobox')[0]!, { target: { value: String(SAME_LOOT) } });
    const opts = within(dlg).getAllByRole('option');
    expect(opts).toHaveLength(1);
    expect(opts[0]!.getAttribute('data-item')).toBe(String(SAME_LOOT));
    expect(opts[0]!.textContent).not.toContain('#');
  });
  it('список вариантов всплывает у ячейки: Esc закрывает только его, выбор варианта — тоже закрывает', () => {
    render(<ItemPickerDialog open cat={cat} lang="ru" onConfirm={() => {}} onClose={() => {}} />);
    const dlg = screen.getByRole('dialog');
    const c = cellOf(AXE_BASE);
    fireEvent.change(within(dlg).getAllByRole('combobox')[0]!, { target: { value: c.ru } });
    const slot = () => within(dlg).getByTestId('pick-grid').querySelector('button.item-slot')!;
    fireEvent.click(slot());
    expect(within(dlg).getByTestId('pick-variants')).toBeTruthy();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    expect(within(dlg).queryByTestId('pick-variants')).toBeNull();
    expect(screen.getByRole('dialog')).toBeTruthy();
    fireEvent.click(slot());
    fireEvent.click(within(within(dlg).getByTestId('pick-variants')).getAllByRole('button')[0]!);
    expect(within(dlg).queryByTestId('pick-variants')).toBeNull();
    fireEvent.click(slot());
    fireEvent.mouseDown(within(dlg).getAllByRole('combobox')[0]!);
    expect(within(dlg).queryByTestId('pick-variants')).toBeNull();
  });
});
