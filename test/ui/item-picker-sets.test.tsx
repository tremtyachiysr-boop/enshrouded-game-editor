// @vitest-environment jsdom
// Группа «Сеты» в окне выбора: сборка сетов из брони, склейка ключей, фильтры, отрисовка.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { loadCatalog } from '../../src/core/data/catalog';
import { SET_SLOTS, buildSets, filterSets, groupPickable, pickableItems } from '../../src/core/data/pickable';
import { hasItemIcon } from '../../src/ui/character/item-view';
import { ItemPickerDialog } from '../../src/ui/item/ItemPickerDialog';
import { t } from '../../src/i18n';

afterEach(cleanup);
const cat = loadCatalog();
const cells = groupPickable(pickableItems(cat, hasItemIcon), cat);
const sets = buildSets(cells);
const byRu = (ru: string, tier: number) => sets.find((s) => s.ru === ru && s.tier === tier)!;
const slotOf = (c: (typeof cells)[number]) => c.variants[0]!.item.def.slot;
const none = { query: '', rarity: null, tier: null };

describe('сборка сетов', () => {
  it('сет колдуна: T4, маг, 5 частей в порядке шлем-нагрудник-перчатки-штаны-обувь', () => {
    const s = byRu('колдуна', 4);
    expect(s).toBeDefined();
    expect(s.en).toBe('Warlock');
    expect(s.classes).toEqual(['Mage']);
    expect(s.parts.map(slotOf)).toEqual([...SET_SLOTS]);
    expect(s.parts.map((c) => c.en)).toEqual(['Warlock Helmet', 'Warlock Shirt', 'Warlock Gloves', 'Warlock Pants', 'Warlock Boots']);
  });

  it('комплект Воргота склеен из нескольких ключей (Warrior/Ranger/Mage), классы объединены', () => {
    const s = byRu('душесвязи Воргота', 7);
    expect(s).toBeDefined();
    expect(s.en).toBe("Vorgoth's Soulbound");
    expect(s.classes).toEqual(expect.arrayContaining(['Warrior', 'Mage']));
    expect(s.parts.length).toBeGreaterThanOrEqual(3);
    expect(sets.filter((x) => x.ru === 'душесвязи Воргота')).toHaveLength(1);
  });

  it('уникальные вещи и сеты меньше 3 частей не попадают; тестовые тоже', () => {
    const names = sets.flatMap((s) => s.parts.map((c) => c.en));
    for (const bad of ['Greatsword Gauntlets', 'Diving Helmet', 'Swimfins', 'Miner Helmet', 'Frozen Gauntlets']) expect(names).not.toContain(bad);
    expect(sets.every((s) => new Set(s.parts.map(slotOf)).size >= 3)).toBe(true);
    console.log(`сетов: ${sets.length}`);
    expect(sets.length).toBeGreaterThan(55);
  });

  it('порядок: тир, затем класс (воин, следопыт, маг), затем название', () => {
    const rank = (c: string | undefined) => ['Warrior', 'Ranger', 'Mage', 'MultiClass'].indexOf(c ?? '');
    for (let i = 1; i < sets.length; i++) {
      const a = sets[i - 1]!, b = sets[i]!;
      expect(a.tier <= b.tier).toBe(true);
      if (a.tier === b.tier && a.classes[0] && b.classes[0]) expect(rank(a.classes[0]) <= rank(b.classes[0])).toBe(true);
    }
  });

  it('фильтры: тир и редкость оставляют подходящие части; поиск по названию сета оставляет все части, по части — только её', () => {
    const t4 = filterSets(sets, { ...none, tier: 4 }, 'ru');
    expect(t4.length).toBeGreaterThan(0);
    expect(t4.every((h) => h.parts.every((c) => c.variants.every((v) => v.tier === 4)))).toBe(true);
    const byName = filterSets(sets, { ...none, query: 'колдуна' }, 'ru').find((h) => h.set.en === 'Warlock')!;
    expect(byName.parts).toHaveLength(5);
    const byPart = filterSets(sets, { ...none, query: 'Warlock Helmet' }, 'en').find((h) => h.set.en === 'Warlock')!;
    expect(byPart.parts.map((c) => c.en)).toEqual(['Warlock Helmet']);
  });
});

describe('окно: группа «Сеты»', () => {
  it('кнопка категории, список сетов с заголовком и тиром/классом, клик по части выбирает предмет', () => {
    const onConfirm = vi.fn();
    render(<ItemPickerDialog open cat={cat} lang="ru" onConfirm={onConfirm} onClose={() => {}} />);
    const dlg = screen.getByRole('dialog');
    fireEvent.change(within(dlg).getByTestId('pick-category'), { target: { value: 'Sets' } });
    expect(within(dlg).queryByTestId('pick-grid')).toBeNull();
    const list = within(dlg).getByTestId('pick-sets');
    const blocks = within(list).getAllByTestId('pick-set');
    expect(blocks.length).toBe(sets.length);
    fireEvent.change(within(dlg).getAllByRole('combobox')[0]!, { target: { value: 'колдуна' } });
    const one = within(within(dlg).getByTestId('pick-sets')).getAllByTestId('pick-set').find((b) => b.textContent?.includes('Сет колдуна'))!;
    expect(one.textContent).toContain('T4 · Маг');
    const btns = one.querySelectorAll('button.item-slot');
    expect(btns).toHaveLength(5);
    const part = byRu('колдуна', 4).parts[0]!;
    fireEvent.click(btns[0]!);
    // у ячейки с вариантами клик открывает их список (как в обычной сетке), выбор — из списка
    if (part.variants.length > 1) fireEvent.click(within(within(dlg).getByTestId('pick-variants')).getAllByRole('button')[0]!);
    fireEvent.click(within(dlg).getByRole('button', { name: t('inv.pick.add', 'ru') }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
    expect(onConfirm).toHaveBeenCalledWith(part.variants[0]!.item.def.id, 1);
  });

  it('англ. заголовок «… set»; фильтр тира сужает список', () => {
    render(<ItemPickerDialog open cat={cat} lang="en" onConfirm={() => {}} onClose={() => {}} />);
    const dlg = screen.getByRole('dialog');
    fireEvent.change(within(dlg).getByTestId('pick-category'), { target: { value: 'Sets' } });
    const all = within(dlg).getAllByTestId('pick-set').length;
    expect(within(dlg).getAllByTestId('pick-set').some((b) => b.textContent?.includes('Warlock set'))).toBe(true);
    fireEvent.change(within(dlg).getByTestId('pick-tier'), { target: { value: '7' } });
    const t7 = within(dlg).getAllByTestId('pick-set').length;
    expect(t7).toBeGreaterThan(0);
    expect(t7).toBeLessThan(all);
  });
});
