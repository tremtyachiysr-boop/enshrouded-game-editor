// @vitest-environment jsdom
// Группа «Сеты» в окне выбора: сборка сетов из брони, склейка ключей, фильтры, отрисовка.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { loadCatalog } from '../../src/core/data/catalog';
import { SET_SLOTS, buildSets, filterSets, groupPickable, pickableItems } from '../../src/core/data/pickable';
import { hasItemIcon } from '../../src/ui/character/item-view';
import { ItemPickerDialog } from '../../src/ui/item/ItemPickerDialog';
import { t } from '../../src/i18n';
import { RARITY_NAMES } from '../../src/core/rules/item-rarity';

afterEach(cleanup);
const cat = loadCatalog();
const cells = groupPickable(pickableItems(cat, hasItemIcon), cat);
const sets = buildSets(cells);
const byRu = (ru: string, tier: number) => sets.find((s) => s.ru === ru && s.tier === tier)!;
const slotOf = (c: (typeof cells)[number]) => c.variants[0]!.item.def.slot;
const none = { query: '', rarities: [], tiers: [] };
/** Открывает список «Вид» и выбирает пункт по его надписи. */
const pickGroup = (dlg: HTMLElement, label: string) => {
  fireEvent.click(within(dlg).getByTestId('pick-category'));
  fireEvent.click(within(screen.getByRole('listbox')).getByRole('option', { name: label }));
};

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
    const t4 = filterSets(sets, { ...none, tiers: [4] }, 'ru');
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
    pickGroup(dlg, 'Сеты');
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
    // (в сете ячейка ограничена вариантами его редкости — список бывает не всегда)
    const variants = within(dlg).queryByTestId('pick-variants');
    if (variants) fireEvent.click(within(variants).getAllByRole('button')[0]!);
    fireEvent.click(within(dlg).getByRole('button', { name: t('inv.pick.add', 'ru') }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
    const [id, count, rarity] = onConfirm.mock.calls[0]!;
    expect(part.variants.map((v) => v.item.def.id)).toContain(id);
    expect(count).toBe(1);
    expect(one.getAttribute('data-rarity')).toBe(RARITY_NAMES[rarity]);
  });

  it('англ. заголовок «… set»; фильтр тира сужает список', () => {
    render(<ItemPickerDialog open cat={cat} lang="en" onConfirm={() => {}} onClose={() => {}} />);
    const dlg = screen.getByRole('dialog');
    pickGroup(dlg, 'Sets');
    const all = within(dlg).getAllByTestId('pick-set').length;
    expect(within(dlg).getAllByTestId('pick-set').some((b) => b.textContent?.includes('Warlock set'))).toBe(true);
    fireEvent.click(within(dlg).getByTestId('pick-tier'));
    fireEvent.click(within(screen.getByRole('group', { name: 'Tier' })).getByRole('button', { name: 'T7' }));
    const t7 = within(dlg).getAllByTestId('pick-set').length;
    expect(t7).toBeGreaterThan(0);
    expect(t7).toBeLessThan(all);
  });
});
