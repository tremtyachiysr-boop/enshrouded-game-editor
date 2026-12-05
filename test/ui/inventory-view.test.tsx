// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import type { CharacterData } from '../../src/core/save/character-view';
import { ActionBar } from '../../src/ui/character/ActionBar';
import { EquipmentColumn } from '../../src/ui/character/EquipmentColumn';
import { InventoryGrid } from '../../src/ui/character/InventoryGrid';
import { ItemSlot } from '../../src/ui/character/ItemSlot';
import { t } from '../../src/i18n';
import { backpackCapacity } from '../../src/ui/character/item-view';
import { openCharacter } from '../open-save';

afterEach(cleanup);
const cat = loadCatalog();
let ch: CharacterData;

beforeAll(async () => {
  const doc = await openCharacter(new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'preview-character.ksd'))), cat);
  ch = doc.character;
});

const filled = (c: Element) => c.querySelectorAll('[data-filled="true"]').length;
// Обе страницы быстрого доступа есть в разметке; при узкой колонке CSS показывает только активную
const activePage = (c: HTMLElement) => c.querySelector('.actionbar__group[data-active="true"]')!;

describe('быстрый доступ', () => {
  it('на странице 1 столько непустых ячеек, сколько записей main в слотах 16–23', () => {
    const { container } = render(<ActionBar character={ch} cat={cat} lang="ru" />);
    expect(container.querySelectorAll('[data-cell]')).toHaveLength(16); // обе страницы — для широкого ряда
    expect(activePage(container).querySelectorAll('[data-cell]')).toHaveLength(8);
    expect(activePage(container).getAttribute('data-page')).toBe('1');
    expect(filled(activePage(container))).toBe(ch.main.filter((e) => e.slot >= 16 && e.slot < 24 && e.count > 0).length);
  });

  it('переключатель страниц показывает слоты 24–31', () => {
    const { container } = render(<ActionBar character={ch} cat={cat} lang="ru" />);
    fireEvent.click(screen.getByRole('button', { name: t('actionbar.page', 'ru', { n: 2 }) }));
    expect(activePage(container).querySelector('[data-cell="main:24"]')).not.toBeNull();
    expect(activePage(container).getAttribute('data-page')).toBe('2');
    expect(filled(activePage(container))).toBe(ch.main.filter((e) => e.slot >= 24 && e.slot < 32 && e.count > 0).length);
  });

  it('чертёж блока в слоте (28 = «Колонна») показан как «Строительный молот» с подписью блока', () => {
    const { container } = render(<ActionBar character={ch} cat={cat} lang="ru" />);
    const cell = container.querySelector('[data-cell="main:28"]')!;
    expect(cell.getAttribute('aria-label')).toBe('Строительный молот — Колонна');
    expect(cell.querySelector('.item-slot__caption')!.textContent).toBe('Строительный молот');
    expect(cell.querySelector('.item-slot__icon')!.getAttribute('src')).toMatch(/693164685.*\.webp/);
    expect(cell.querySelectorAll('img')).toHaveLength(1); // только молот, без значка блока
    fireEvent.mouseEnter(cell.parentElement!);
    expect(screen.getByText(t('item.blueprint', 'ru', { name: 'Колонна' }))).toBeTruthy();
  });
});

describe('инвентарь', () => {
  it('одна сетка: 24 ячейки main вне 16–31, непустых столько, сколько записей; ячейки рюкзака (extra) в той же сетке', () => {
    const { container } = render(<InventoryGrid character={ch} cat={cat} lang="ru" />);
    const grid = container.querySelector('[data-testid="bag"]') as HTMLElement;
    const mainCells = grid.querySelectorAll('[data-cell^="main:"]');
    expect(mainCells).toHaveLength(24);
    expect([...mainCells].filter((c) => c.getAttribute('data-filled') === 'true')).toHaveLength(
      ch.main.filter((e) => (e.slot < 16 || e.slot >= 32) && e.count > 0).length);
    expect(container.querySelectorAll('[data-testid="bag"]')).toHaveLength(1);
    expect(grid.querySelectorAll('[data-cell^="extra:"]').length).toBe(grid.querySelectorAll('[data-from="backpack"]').length);
  });

  it('надетый рюкзак добавляет в сетку столько ячеек, сколько в нём мест (не меньше занятых)', () => {
    const bp = ch.equipment.find((e) => cat.items.get(e.itemId)?.slot === 'Backpack' && e.count > 0)!;
    const cap = backpackCapacity(cat, bp.itemId)!;
    expect(cap).toBeGreaterThan(0);
    const { container } = render(<InventoryGrid character={ch} cat={cat} lang="ru" />);
    const extent = Math.max(0, ...ch.extra.map((e) => e.slot + 1));
    expect(container.querySelectorAll('[data-cell^="extra:"]')).toHaveLength(Math.max(cap, extent));
  });

  it('у Ultimate Health Potion видно количество 20 (быстрый доступ)', () => {
    const { container } = render(<ActionBar character={ch} cat={cat} lang="ru" />);
    const cell = container.querySelector('[data-cell="main:23"]') as HTMLElement;
    expect(within(cell).getByText('20')).toBeTruthy();
  });
});

describe('экипировка', () => {
  it('11 надетых слотов и ряд «Внешний вид» из 5; предметы из записей equipment', () => {
    const { container } = render(<EquipmentColumn character={ch} cat={cat} lang="ru" />);
    expect(container.querySelectorAll('[data-worn]')).toHaveLength(11);
    // «Броня» — 5–9 и щит 12, «Аксессуары» — кольца 10–11, «Снаряжение» — 13–15
    const slotsOf = (g: string) => [...container.querySelectorAll(`[data-group="${g}"] [data-worn]`)].map((e) => Number(e.getAttribute('data-worn')));
    expect(slotsOf('armor')).toEqual([5, 6, 7, 8, 9, 12]);
    expect(slotsOf('jewelry')).toEqual([10, 11]);
    expect(slotsOf('gear')).toEqual([13, 14, 15]);
    expect(container.querySelectorAll('[data-vanity]')).toHaveLength(5);
    expect(filled(container)).toBe(16);
  });

  it('пустой слот — силуэт, без предмета', () => {
    const empty = { ...ch, equipment: ch.equipment.filter((e) => e.slot !== 12) };
    const { container } = render(<EquipmentColumn character={empty} cat={cat} lang="ru" />);
    const shield = container.querySelector('[data-worn="12"]') as HTMLElement;
    expect(shield.querySelector('[data-filled="false"]')).not.toBeNull();
    expect(shield.querySelector('img')).not.toBeNull();
  });
});

describe('ItemSlot', () => {
  it('неизвестный предмет помечен, подсказка называет id', () => {
    const { container } = render(<ItemSlot entry={{ slot: 0, itemId: 12345, count: 3, flags: 0 }} cat={cat} lang="ru" size={48} />);
    expect(container.querySelector('[data-unknown="true"]')).not.toBeNull();
    fireEvent.mouseEnter(container.querySelector('[data-cell], [data-filled]')!.parentElement!);
    expect(screen.getByRole('tooltip').textContent).toContain('12345');
  });

  it('подсказка: название, количество, уровень', () => {
    const e = ch.main.find((x) => x.itemId === 1138406068)!;
    const { container } = render(<ItemSlot entry={e} cat={cat} lang="ru" size={48} />);
    fireEvent.mouseEnter(container.querySelector('.kit-tooltip')!);
    const tip = screen.getByRole('tooltip').textContent!;
    expect(tip).toContain(cat.text(cat.items.get(1138406068)!.nameKey!, 'ru')!);
    expect(tip).toContain('55');
  });

  it('подсказка: у нескладываемых (стак 1) количество не пишется, у складываемых — даже 1', () => {
    const tip = (itemId: number) => {
      cleanup();
      const r = render(<ItemSlot entry={{ slot: 0, itemId, count: 1, flags: 0 }} cat={cat} lang="ru" size={48} />);
      fireEvent.mouseEnter(r.container.querySelector('.kit-tooltip')!);
      return screen.getByRole('tooltip').textContent!;
    };
    expect(cat.items.get(3372205)!.maxStack).toBe(1); // нагрудник
    expect(tip(3372205)).not.toContain('Количество');
    expect(cat.items.get(3087876)!.maxStack).toBeGreaterThan(1); // зелье маны
    expect(tip(3087876)).toContain('Количество: 1');
  });
});
