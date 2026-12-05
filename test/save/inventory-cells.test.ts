import { describe, expect, it } from 'vitest';
import type { ItemEntry } from '../../src/core/save/character-view';
import { entryAt, inventoryLayout, keyOf, replaceSlots, type InventoryModel } from '../../src/core/save/inventory-cells';

const e = (slot: number, itemId = 1, count = 1): ItemEntry => ({ slot, itemId, count, flags: 0 });
const model = (m: Partial<InventoryModel> = {}): InventoryModel => ({ equipment: [], main: [], extra: [], ...m });
const noType = () => undefined;

describe('ячейки', () => {
  it('раскладка: 40 ячеек основного, панель быстрого доступа (16..31) — в конце списка «all»', () => {
    const { bag, all } = inventoryLayout(model(), noType, noType);
    expect(bag).toHaveLength(24);
    expect(bag).not.toContain(keyOf('main', 16));
    expect(all).toHaveLength(40);
    expect(all.slice(-16)[0]).toBe('main:16');
  });

  it('рюкзак добавляет ячейки по вместимости, а занятая ячейка дальше — расширяет раскладку', () => {
    const m = model({ equipment: [e(4, 99)], extra: [e(29)], main: [e(44)] });
    const { bag } = inventoryLayout(m, (id) => (id === 99 ? 'Backpack' : undefined), () => 12);
    expect(bag.filter((k) => k.startsWith('extra:'))).toHaveLength(30);
    expect(bag).toContain('main:44');
  });

  it('entryAt: пустая ячейка и нулевое количество — null', () => {
    const m = model({ main: [e(3), e(4, 1, 0)] });
    expect(entryAt(m, 'main:3')).not.toBeNull();
    expect(entryAt(m, 'main:4')).toBeNull();
    expect(entryAt(m, 'extra:3')).toBeNull();
    expect(entryAt(m, null)).toBeNull();
  });

  it('replaceSlots: меняет только затронутые контейнеры и сортирует их', () => {
    const m = model({ main: [e(5), e(1)], extra: [e(0)] });
    const next = replaceSlots(m, [['main:3', e(0, 7)], ['main:5', null]]);
    expect(next.main.map((x) => [x.slot, x.itemId])).toEqual([[1, 1], [3, 7]]);
    expect(next.extra).toBe(m.extra);
    expect(next.equipment).toBe(m.equipment);
    expect(m.main.map((x) => x.slot)).toEqual([5, 1]);
  });
});
