// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { useState } from 'react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { filterPickable, pickableItems } from '../../src/core/data/pickable';
import type { CharacterData, ItemEntry } from '../../src/core/save/character-view';
import { entryAt } from '../../src/core/save/inventory-cells';
import { newEntry } from '../../src/core/save/new-entry';
import { t } from '../../src/i18n';
import { useCellDrag } from '../../src/ui/character/cell-drag';
import { InventoryGrid } from '../../src/ui/character/InventoryGrid';
import { hasItemIcon } from '../../src/ui/character/item-view';
import { ItemEditDialog } from '../../src/ui/item/ItemEditDialog';
import { ItemPickerDialog } from '../../src/ui/item/ItemPickerDialog';
import { openCharacter } from '../open-save';

afterEach(cleanup);
const cat = loadCatalog();
let ch: CharacterData;

beforeAll(async () => {
  const doc = await openCharacter(new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'preview-character.ksd'))), cat);
  ch = doc.character;
});

describe('список для выбора предмета', () => {
  const pool = pickableItems(cat, hasItemIcon);
  it('служебные, безымянные и без иконки скрыты', () => {
    expect(pool.length).toBeGreaterThan(500);
    expect(pool.every((p) => !/CHEAT|DEPRECATED/i.test(p.def.debugName))).toBe(true);
    expect(pool.every((p) => p.ru && p.en && hasItemIcon(p.def.id))).toBe(true);
    expect(pool.some((p) => ['Customization', 'ColorPalette'].includes(p.def.category))).toBe(false);
    const cheats = [...cat.items.values()].filter((d) => /CHEAT|DEPRECATED/i.test(d.debugName));
    expect(cheats.length).toBeGreaterThan(0);
    expect(cheats.some((d) => pool.some((p) => p.def.id === d.id))).toBe(false);
  });

  it('поиск по русскому и английскому имени, фильтр категории', () => {
    const sample = pool.find((p) => p.def.category === 'Materials' && p.ru.length > 4)!;
    expect(filterPickable(pool, sample.ru.slice(0, 5).toUpperCase(), null, 'ru').some((p) => p.def.id === sample.def.id)).toBe(true);
    expect(filterPickable(pool, sample.en, null, 'en').some((p) => p.def.id === sample.def.id)).toBe(true);
    // самоцветы (WeaponGem) — в группе «Оружие» (структура окна 29.11)
    const weapons = filterPickable(pool, '', 'Weapons', 'ru');
    expect(weapons.some((p) => p.def.category === 'WeaponGem')).toBe(true);
    expect(weapons.every((p) => ['Weapons', 'WeaponGem'].includes(p.def.category))).toBe(true);
    expect(filterPickable(pool, 'zzzzzzнетТакого', null, 'ru')).toEqual([]);
  });
});

describe('окно выбора предмета', () => {
  it('поиск сужает сетку, «Добавить» отдаёт id и количество', () => {
    const onConfirm = vi.fn();
    render(<ItemPickerDialog open cat={cat} lang="ru" onConfirm={onConfirm} onClose={() => {}} />);
    const dlg = screen.getByRole('dialog');
    const add = within(dlg).getByRole('button', { name: t('inv.pick.add', 'ru') });
    expect(add.hasAttribute('disabled')).toBe(true);
    const mat = pickableItems(cat, hasItemIcon).find((p) => p.def.category === 'Materials' && p.def.maxStack >= 50)!;
    fireEvent.change(within(dlg).getAllByRole('combobox')[0]!, { target: { value: mat.ru } });
    const grid = within(dlg).getByTestId('pick-grid');
    fireEvent.click(grid.querySelector('button.item-slot')!);
    expect(add.hasAttribute('disabled')).toBe(false);
    const input = within(dlg).getByLabelText(t('inv.pick.count', 'ru'));
    fireEvent.change(input, { target: { value: '25' } });
    fireEvent.blur(input);
    fireEvent.click(add);
    expect(onConfirm).toHaveBeenCalledTimes(1);
    const [id, count] = onConfirm.mock.calls[0]!;
    expect(cat.items.get(id)!.maxStack).toBeGreaterThanOrEqual(25);
    expect(count).toBe(25);
  }, 30_000);
});

describe('окно «Предмет»', () => {
  const edit = (entry: ItemEntry, onEdit = vi.fn(), onRemove = vi.fn()) => {
    render(<ItemEditDialog open entry={entry} cat={cat} lang="ru" onEdit={onEdit} onAction={vi.fn()} onRemove={onRemove} onClose={() => {}} />);
    return { onEdit, onRemove, dlg: screen.getByRole('dialog') };
  };

  it('оружие: уровень, прочность, улучшения, самоцвет; без количества', () => {
    const { dlg } = edit(entryAt(ch, 'main:16')!);
    for (const k of ['inv.edit.level', 'inv.edit.durability', 'inv.edit.upgrades', 'inv.edit.gemLevel'] as const) {
      expect(within(dlg).getByLabelText(t(k, 'ru'))).toBeTruthy();
    }
    expect(within(dlg).queryByLabelText(t('inv.edit.count', 'ru'))).toBeNull();
    expect(within(dlg).getByLabelText(t('inv.edit.gem', 'ru'))).toBeTruthy();
  });

  it('стопка: только количество; правка уходит в onEdit', () => {
    const { dlg, onEdit } = edit(entryAt(ch, 'main:30')!);
    expect(within(dlg).queryByLabelText(t('inv.edit.level', 'ru'))).toBeNull();
    const input = within(dlg).getByLabelText(t('inv.edit.count', 'ru'));
    fireEvent.change(input, { target: { value: '7' } });
    fireEvent.blur(input);
    expect(onEdit).toHaveBeenCalledWith({ count: 7 });
  });

  it('редкость: список с недоступными пунктами; одна возможная редкость или нет улучшений — строки нет', () => {
    const sword = [...cat.items.values()].find((d) => d.debugName === 'Weapon_T7_1H_SwordEpic_02')!;
    const { dlg, onEdit } = edit(newEntry(sword.id, 0, 1, 30, cat));
    fireEvent.click(within(dlg).getByLabelText(t('inv.edit.rarity', 'ru')));
    const opts = within(screen.getByRole('listbox')).getAllByRole('option');
    expect(opts.length).toBe(5);
    expect(opts[4]!.getAttribute('aria-selected')).toBe('true');
    fireEvent.click(opts[4]!); // та же редкость — правки нет
    expect(onEdit).not.toHaveBeenCalled();
    fireEvent.click(within(dlg).getByLabelText(t('inv.edit.rarity', 'ru')));
    fireEvent.click(within(screen.getByRole('listbox')).getAllByRole('option')[2]!);
    expect(onEdit).toHaveBeenCalledWith({ patch: { rarity: 2 } });
    cleanup();
    const shield = [...cat.items.values()].find((d) => d.debugName === 'Shield_T7_Tank')!;
    const second = edit(newEntry(shield.id, 0, 1, 50, cat)); // только каталожная
    expect(within(second.dlg).queryByLabelText(t('inv.edit.rarity', 'ru'))).toBeNull();
  });

  it('удаление — сразу, без окна подтверждения (отмена — Ctrl+Z)', () => {
    const { dlg, onRemove } = edit(entryAt(ch, 'main:30')!);
    fireEvent.click(within(dlg).getByRole('button', { name: t('inv.edit.remove', 'ru') }));
    expect(onRemove).toHaveBeenCalledTimes(1);
  });

  it('выбор самоцвета отправляет патч gem', () => {
    const { dlg, onEdit } = edit(entryAt(ch, 'main:16')!);
    const gem = [...cat.items.values()].find((d) => d.category === 'WeaponGem' && cat.text(d.nameKey!, 'ru'))!;
    fireEvent.click(within(dlg).getByLabelText(t('inv.edit.gem', 'ru')));
    fireEvent.click(within(screen.getByRole('listbox')).getAllByRole('option', { name: cat.text(gem.nameKey!, 'ru')! })[0]!);
    expect(onEdit).toHaveBeenCalledWith({ patch: { gem: { itemId: gem.id, level: expect.any(Number) } } });
  });
});

describe('перетаскивание в сетке', () => {
  function Harness({ onMove }: { onMove: (a: string, b: string) => void }) {
    const [model] = useState(() => {
      const unknown: ItemEntry = { slot: 6, itemId: 0xdeadbeef, count: 1, flags: 0, unknown: true };
      const plank = [...cat.items.values()].find((d) => d.category === 'Materials')!;
      return { ...ch, main: [...ch.main, newEntry(plank.id, 7, 3, 1, cat), unknown].sort((a, b) => a.slot - b.slot) };
    });
    const drag = useCellDrag(onMove, (k) => !!entryAt(model, k) && !entryAt(model, k)!.unknown, (_, k) => !entryAt(model, k)?.unknown);
    return (
      <>
        <InventoryGrid character={model} cat={cat} lang="ru" edit={{ open: () => {}, drag, label: 'add' }} />
        {drag.ghost}
      </>
    );
  }
  const cell = (c: HTMLElement, key: string) => c.querySelector<HTMLElement>(`[data-cell="${key}"]`)!;
  const drag = (c: HTMLElement, from: string, to: string | null) => {
    const target = to ? cell(c, to) : null;
    (document as unknown as { elementFromPoint: unknown }).elementFromPoint = () => target;
    fireEvent.pointerDown(cell(c, from), { button: 0, clientX: 10, clientY: 10 });
    fireEvent.pointerMove(document, { clientX: 40, clientY: 40 });
    fireEvent.pointerUp(document, { clientX: 40, clientY: 40 });
  };

  it('перенос на пустую и на занятую ячейку вызывает onMove; клик без сдвига — нет', () => {
    const onMove = vi.fn();
    const { container } = render(<Harness onMove={onMove} />);
    drag(container, 'main:7', 'main:5');
    expect(onMove).toHaveBeenCalledWith('main:7', 'main:5');
    drag(container, 'main:7', 'main:8');
    expect(onMove).toHaveBeenCalledTimes(2);
    onMove.mockClear();
    (document as unknown as { elementFromPoint: unknown }).elementFromPoint = () => cell(container, 'main:5');
    fireEvent.pointerDown(cell(container, 'main:7'), { button: 0, clientX: 10, clientY: 10 });
    fireEvent.pointerUp(document, { clientX: 11, clientY: 11 });
    expect(onMove).not.toHaveBeenCalled();
  });

  it('неизвестный предмет не тащится и не принимает; пустая ячейка не источник', () => {
    const onMove = vi.fn();
    const { container } = render(<Harness onMove={onMove} />);
    drag(container, 'main:6', 'main:5');
    drag(container, 'main:7', 'main:6');
    drag(container, 'main:5', 'main:7');
    drag(container, 'main:7', null);
    expect(onMove).not.toHaveBeenCalled();
    act(() => { /* сброс подсветки */ });
    expect(container.querySelector('[data-drop]')).toBeNull();
  });
});
