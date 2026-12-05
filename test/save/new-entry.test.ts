import { describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { allowedRarities, durabilityMaxOf, levelBounds, rarityIndex } from '../../src/core/rules/item-rarity';
import { newEntry } from '../../src/core/save/new-entry';
import type { ItemDef } from '../../src/core/data/types';

const cat = loadCatalog();
const defs = [...cat.items.values()];
const named = (n: string): ItemDef => {
  const d = defs.find((x) => x.debugName === n);
  if (!d) throw new Error(`нет предмета ${n}`);
  return d;
};
const bytesZero = (b?: Uint8Array) => !!b && b.length === 5 && b.every((x) => x === 0);
const mk = (n: string, charLevel = 25) => newEntry(named(n).id, 3, 1, charLevel, cat);

describe('newEntry: форма записи по правилам игры (research.md 29.11)', () => {
  it('факел: уровень и прочность (0x03), без улучшений и гнезда; прочность 82', () => {
    const e = mk('Tool_Torch02_Resin');
    expect(e).toMatchObject({ slot: 3, count: 1, flags: 0x03, level: 2, durability: 82, durabilityMax: 82 });
    expect(e.upgradesMax).toBeUndefined();
    expect(e.gem).toBeUndefined();
  });

  it('кирка: уровень, прочность, улучшения (0x13); Uncommon, максимум 245,9 -> 246 при ур. 12', () => {
    const d = named('Tool_T2_Pickaxe_Copper_Deepwoods');
    const e = mk(d.debugName);
    expect(e.flags).toBe(0x13);
    expect(e).toMatchObject({ level: 10, upgradesMax: 2, upgradesApplied: 0 });
    expect(e.durabilityMax).toBe(durabilityMaxOf(d, 10, 1));
    expect(durabilityMaxOf(d, 12, 1)).toBe(246);
  });

  it('ключ и планер без шаблона записи — флаги 0', () => {
    expect(mk('Key_Skeleton_Bone_Dungeon02').flags).toBe(0);
    expect(mk('Tool_Glider_T4_REWARD').flags).toBe(0);
  });

  it('броня T0 (диапазон 0–0, перков нет) — флаги 0; броня T7 — уровень и улучшения (0x11)', () => {
    expect(mk('Armor_T0_Starter_Legs').flags).toBe(0);
    const e = mk('Armor_T7_Ranger_Assassin_Chest');
    expect(e).toMatchObject({ flags: 0x11, level: 45, upgradesMax: 3, upgradesApplied: 0 }); // каталожная Rare
  });

  it('фляга: жидкость 0 из 1280 (0x04); лейка и шланг — по шаблону', () => {
    expect(mk('Tool_Water_Pouch_Refillable')).toMatchObject({ flags: 0x04, liquid: 0, liquidMax: 1280 });
    expect(mk('Tool_T1_WateringCan')).toMatchObject({ flags: 0x04, liquidMax: 6400 });
    expect(mk('Tool_T3_Channelled_Water_Hose_Tool')).toMatchObject({ flags: 0x05, liquidMax: 32000, level: 40 });
  });

  it('оружие: гнездо — только при gemSlotOverride (или Legendary); посох без прочности', () => {
    const ov = defs.find((d) => d.category === 'Weapons' && d.tpl === 'dur' && d.gemOverride && !d.genRarity)!;
    const e = newEntry(ov.id, 0, 1, 30, cat);
    expect(e.flags & 0x20).toBe(0x20);
    expect(bytesZero(e.gem)).toBe(true);
    const plain = named('Weapon_T3_1H_Mace_01'); // generateRarity, Common разрешён: гнезда нет
    expect(newEntry(plain.id, 0, 1, 30, cat)).toMatchObject({ flags: 0x13, upgradesMax: 1 });
    expect(newEntry(plain.id, 0, 1, 30, cat).gem).toBeUndefined();
    const staff = named('Weapon_T7_2H_Staff_02');
    expect(newEntry(staff.id, 0, 1, 30, cat).durability).toBeUndefined();
  });

  it('редкость по умолчанию: каталожная (ею предмет подсвечен в окне выбора), если игра её допускает', () => {
    const lore = defs.find((d) => d.category === 'Weapons' && d.tpl === 'dur' && !d.genRarity && d.rarity === 'Legendary' && d.levelMax! >= 50)!;
    expect(newEntry(lore.id, 0, 1, 30, cat).upgradesMax).toBe(5);
    // generateRarity: раньше всегда младшая (Common) — пользователь получал «обычное» вместо выбранного «эпического»
    const sword = named('Weapon_T7_1H_SwordEpic_02');
    expect(newEntry(sword.id, 0, 1, 30, cat).upgradesMax).toBe(rarityIndex(sword.rarity) + 1);
  });

  it('редкость из фильтра окна выбора — если допустима; недопустимая — по умолчанию', () => {
    const sword = named('Weapon_T7_1H_SwordEpic_02');
    const allowed = allowedRarities(sword);
    for (const r of allowed) expect(newEntry(sword.id, 0, 1, 30, cat, r).upgradesMax).toBe(r + 1);
    const lore = defs.find((d) => d.category === 'Weapons' && d.tpl === 'dur' && !d.genRarity && d.rarity === 'Legendary' && d.levelMax! >= 50)!;
    expect(newEntry(lore.id, 0, 1, 30, cat, 0).upgradesMax).toBe(5); // лорное — только Legendary, фильтр «Обычное» не применяется
  });

  it('уровень: уровень персонажа, зажатый в [min..max]', () => {
    const d = named('Weapon_T7_1H_SwordEpic_02'); // 1–55
    const r = levelBounds(d)!;
    expect(newEntry(d.id, 0, 1, 30, cat).level).toBe(30);
    expect(newEntry(d.id, 0, 1, 999, cat).level).toBe(r.max - newEntry(d.id, 0, 1, 1, cat).upgradesMax!); // база + редкость ≤ 55
    expect(newEntry(d.id, 0, 1, 0, cat).level).toBe(r.min);
    expect(newEntry(d.id, 0, 1, undefined, cat).level).toBe(r.min);
  });

  it('камень оружия: только уровень; стрелы-стопки и материалы — только количество', () => {
    const gem = defs.find((x) => x.category === 'WeaponGem')!;
    const g = newEntry(gem.id, 0, 5, 30, cat);
    expect(g.count).toBe(1);
    expect(g.level).toBeDefined();
    const stack = defs.find((x) => x.category === 'Ammunition' && x.maxStack > 1)!;
    expect(newEntry(stack.id, 2, 10_000, 40, cat)).toMatchObject({ count: stack.maxStack, flags: 0 });
    const d = defs.find((x) => x.category === 'Materials' && x.maxStack >= 50)!;
    expect(newEntry(d.id, 0, 7, 1, cat)).toMatchObject({ count: 7, flags: 0 });
    expect(newEntry(d.id, 0, 0, 1, cat).count).toBe(1);
    expect(newEntry(d.id, 0, 99999, 1, cat).count).toBe(d.maxStack);
  });

  it('формула прочности: четыре точки из сейвов (510, 246, 144, 82)', () => {
    expect(durabilityMaxOf(named('Weapon_T7_1H_SwordEpic_02'), 55, 4)).toBe(510);
    expect(durabilityMaxOf(named('Tool_T2_Axe_Copper_Deepwoods'), 12, 1)).toBe(246);
    expect(durabilityMaxOf(named('Shield_T7_Tank'), 50, 4)).toBe(144);
    expect(durabilityMaxOf(named('Tool_Torch02_Resin'), 2, 0)).toBe(82);
  });

  it('предмета нет в каталоге — ошибка', () => {
    expect(() => newEntry(12345, 0, 1, 1, cat)).toThrow();
  });
});
