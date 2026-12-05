// Сет целиком и редкость вариантов «добыча» (отзыв теста 29.11: шлем-добыча вставал обычным, хотя окно писало «Редкий»).
import { describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { buildSets, groupPickable, pickableItems } from '../../src/core/data/pickable';
import type { ItemEntry } from '../../src/core/save/character-view';
import { entryAt, layoutOf, type InventoryModel } from '../../src/core/save/inventory-cells';
import { addMany, rarityOptions } from '../../src/core/save/inventory-edit';
import { newEntry } from '../../src/core/save/new-entry';
import { createdRarity, instanceRarity } from '../../src/core/rules/item-rarity';
import { rarityOfSet, setAllows, setPartIds, setToAdd } from '../../src/ui/item/ItemPickerDialog';

const cat = loadCatalog();
const HELM = 1783580935; // Armor_T7_Ranger_Assassin_Helmet — Rare
const HELM_LOOT = 533886859; // …_Helmet_Loot — Rare в каталоге, но игре запрещено делать её Rare

describe('редкость варианта «добыча»', () => {
  it('createdRarity = та, с которой предмет встанет; у добычи — не каталожная', () => {
    const plain = cat.items.get(HELM)!, loot = cat.items.get(HELM_LOOT)!;
    expect(createdRarity(plain)).toBe(2);
    expect(createdRarity(loot)).not.toBe(2);
    const e = newEntry(HELM_LOOT, 0, 1, 45, cat);
    expect(instanceRarity(loot, e.upgradesMax)).toBe(createdRarity(loot));
  });
  it('в окне предмета «Редкий» у добычи — недоступен', () => {
    const e = newEntry(HELM_LOOT, 0, 1, 45, cat);
    expect(rarityOptions(e, cat).find((o) => o.rarity === 2)!.enabled).toBe(false);
  });
});

describe('сет целиком', () => {
  const sets = buildSets(groupPickable(pickableItems(cat, () => true), cat));
  const ash = sets.find((s) => s.parts.some((c) => c.variants.some((v) => v.item.def.id === HELM)))!;

  it('крафт — части без пометки «добыча», добыча — варианты _Loot', () => {
    expect(ash).toBeTruthy();
    const craft = setPartIds(ash, 'craft');
    const loot = setPartIds(ash, 'loot');
    expect(craft).toHaveLength(ash.parts.length);
    expect(craft).toContain(HELM);
    expect(loot).toContain(HELM_LOOT);
    expect(craft.every((id) => !/_Loot$/.test(cat.items.get(id)!.debugName))).toBe(true);
  });

  it('редкий сет добавляется целиком редким; «добыча», которая не бывает редкой, не берётся', () => {
    expect(rarityOfSet(ash, cat)).toBe(2);
    // одна кнопка: вид выбирается сам — обычные части, редкие
    expect(setToAdd(ash, cat)).toEqual({ ids: setPartIds(ash, 'craft'), rarity: 2 });
    expect(setAllows(ash, 'craft', 2, cat)).toBe(true);
    expect(setAllows(ash, 'loot', 2, cat)).toBe(false);
    const parts = setPartIds(ash, 'craft').map((id) => newEntry(id, 0, 1, 45, cat, rarityOfSet(ash, cat)));
    expect(parts.every((e) => instanceRarity(cat.items.get(e.itemId), e.upgradesMax) === 2)).toBe(true);
  });

  it('кладёт по порядку в свободные ячейки инвентаря и рюкзака; что не влезло — не кладёт', () => {
    const filler = (slot: number): ItemEntry => newEntry(HELM, slot, 1, 45, cat);
    // инвентарь 40 ячеек, 16..31 — быстрая панель; заняты все ячейки сумки, кроме двух
    const main = Array.from({ length: 40 }, (_, s) => s).filter((s) => s !== 3 && s !== 35).map(filler);
    const model: InventoryModel = { equipment: [], main, extra: [] };
    const bag = layoutOf(model, cat).bag;
    expect(bag.some((k) => k === 'main:20')).toBe(false); // быстрая панель не участвует
    const ids = setPartIds(ash, 'craft');
    const entries = ids.map((id) => newEntry(id, 0, 1, 45, cat));
    const { model: next, added } = addMany(model, entries, cat, bag);
    expect(added).toBe(2);
    expect(entryAt(next, 'main:3')!.itemId).toBe(ids[0]);
    expect(entryAt(next, 'main:35')!.itemId).toBe(ids[1]);
  });
});
