import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import type { ItemDef } from '../../src/core/data/types';
import { type ItemEntry } from '../../src/core/save/character-view';
import { buildBytes } from '../../src/core/save/core';
import { saveCharacter, type CharacterDocument } from '../../src/core/save/document';
import { entryAt, layoutOf, type InventoryModel } from '../../src/core/save/inventory-cells';
import {
  addAt, changedCells, isPaintable, duplicateAt, duplicateMaxAt, moveItem, rarityOptions, refill, removeAt, repair, sameInventory, setCount, setFields,
} from '../../src/core/save/inventory-edit';
import { newEntry } from '../../src/core/save/new-entry';
import { durabilityMaxOf } from '../../src/core/rules/item-rarity';
import { gemOf } from '../../src/core/rules/item-info';
import { openCharacter } from '../open-save';

const cat = loadCatalog();
const FIX = join(__dirname, '..', 'fixtures', 'preview-character.ksd');
let bytes: Uint8Array;
let doc: CharacterDocument;
let model: InventoryModel;
let cells: Set<string>;

const material = [...cat.items.values()].find((d) => d.category === 'Materials' && d.maxStack >= 50)!;
const gemDef = [...cat.items.values()].find((d) => d.category === 'WeaponGem')!;
const SWORD = 'Weapon_T7_1H_SwordEpic_02';
const byName = (n: string) => [...cat.items.values()].find((d) => d.debugName === n)!;
const mat = (slot: number, count: number) => newEntry(material.id, slot, count, 1, cat);

beforeAll(async () => {
  bytes = new Uint8Array(readFileSync(FIX));
  doc = await openCharacter(bytes, cat);
  model = { equipment: doc.character.equipment, main: doc.character.main, extra: doc.character.extra };
  cells = new Set(layoutOf(model, cat).all);
});

describe('перенос, обмен, объединение', () => {
  it('раскладка фикстуры: 40 ячеек main + рюкзак; main:5 и extra:0 свободны', () => {
    expect(cells.has('main:39')).toBe(true);
    expect(cells.has('main:40')).toBe(false);
    expect(cells.has('extra:0')).toBe(true);
    expect(entryAt(model, 'main:5')).toBeNull();
    expect(entryAt(model, 'extra:0')).toBeNull();
  });

  it('в пустую ячейку — перенос (в том числе в рюкзак и в быстрый доступ)', () => {
    const sword = entryAt(model, 'main:16')!;
    const toBag = moveItem(model, 'main:16', 'extra:0', cat, cells);
    expect(entryAt(toBag, 'main:16')).toBeNull();
    expect(entryAt(toBag, 'extra:0')).toMatchObject({ itemId: sword.itemId, slot: 0, durability: sword.durability });
    const slotFree = moveItem(model, 'main:16', 'main:5', cat, cells);
    expect(entryAt(slotFree, 'main:5')!.itemId).toBe(sword.itemId);
    expect(entryAt(slotFree, 'main:5')!.slot).toBe(5);
    // из рюкзака обратно в быстрый доступ (слот 20 занят — обмен)
    const back = moveItem(toBag, 'extra:0', 'main:20', cat, cells);
    expect(entryAt(back, 'main:20')!.itemId).toBe(sword.itemId);
    expect(entryAt(back, 'extra:0')!.itemId).toBe(entryAt(model, 'main:20')!.itemId);
  });

  it('на занятую — обмен; экипировка не меняется', () => {
    const a = entryAt(model, 'main:16')!, b = entryAt(model, 'main:17')!;
    const m = moveItem(model, 'main:16', 'main:17', cat, cells);
    expect(entryAt(m, 'main:16')).toMatchObject({ itemId: b.itemId, slot: 16 });
    expect(entryAt(m, 'main:17')).toMatchObject({ itemId: a.itemId, slot: 17 });
    expect(m.equipment).toBe(model.equipment);
  });

  it('одинаковые складываемые: объединение до maxStack, остаток в исходной ячейке', () => {
    const max = material.maxStack;
    let m = addAt(model, 'main:5', mat(5, max - 10), cat, cells);
    m = addAt(m, 'main:6', mat(6, 25), cat, cells);
    const merged = moveItem(m, 'main:6', 'main:5', cat, cells);
    expect(entryAt(merged, 'main:5')!.count).toBe(max);
    expect(entryAt(merged, 'main:6')!.count).toBe(15);
    // помещается целиком — исходная опустошается
    let m2 = addAt(model, 'main:5', mat(5, 10), cat, cells);
    m2 = addAt(m2, 'main:6', mat(6, 5), cat, cells);
    const all = moveItem(m2, 'main:6', 'main:5', cat, cells);
    expect(entryAt(all, 'main:5')!.count).toBe(15);
    expect(entryAt(all, 'main:6')).toBeNull();
    // целевая стопка полная — ничего не меняется
    let full = addAt(model, 'main:5', mat(5, max), cat, cells);
    full = addAt(full, 'main:6', mat(6, 3), cat, cells);
    expect(moveItem(full, 'main:6', 'main:5', cat, cells)).toBe(full);
  });

  it('отказы: та же ячейка, пустой источник, вне раскладки', () => {
    expect(moveItem(model, 'main:16', 'main:16', cat, cells)).toBe(model);
    expect(moveItem(model, 'main:5', 'main:6', cat, cells)).toBe(model);
    expect(moveItem(model, 'main:16', 'main:40', cat, cells)).toBe(model);
    expect(moveItem(model, 'main:16', 'extra:99', cat, cells)).toBe(model);
  });

  it('неизвестные предметы нельзя двигать, заменять, править и удалять', () => {
    const unk: ItemEntry = { slot: 5, itemId: 0xdeadbeef, count: 3, flags: 0, unknown: true };
    const m = { ...model, main: [...model.main, unk].sort((a, b) => a.slot - b.slot) };
    expect(moveItem(m, 'main:5', 'main:6', cat, cells)).toBe(m); // двигать
    expect(moveItem(m, 'main:16', 'main:5', cat, cells)).toBe(m); // бросать на неё
    expect(setCount(m, 'main:5', 1, cat)).toBe(m);
    expect(setFields(m, 'main:5', { level: 3 }, cat)).toBe(m);
    expect(removeAt(m, 'main:5')).toBe(m);
    expect(addAt(m, 'main:5', mat(5, 1), cat, cells)).toBe(m);
  });
});

describe('пределы и правки', () => {
  it('количество: 1..maxStack, нескладываемым не меняется', () => {
    const m = addAt(model, 'main:5', mat(5, 10), cat, cells);
    expect(entryAt(setCount(m, 'main:5', 0, cat), 'main:5')!.count).toBe(1);
    expect(entryAt(setCount(m, 'main:5', 10 ** 6, cat), 'main:5')!.count).toBe(material.maxStack);
    expect(entryAt(setCount(m, 'main:5', 7.9, cat), 'main:5')!.count).toBe(7);
    expect(setCount(m, 'main:5', 10, cat)).toBe(m);
    expect(setCount(model, 'main:16', 5, cat)).toBe(model); // меч не складывается
  });

  it('уровень, прочность, улучшения зажимаются в пределы; лишние поля игнорируются', () => {
    const sword = entryAt(model, 'main:16')!;
    const def = cat.items.get(sword.itemId)!;
    const hi = entryAt(setFields(model, 'main:16', { level: 9999, durability: 9999, upgradesApplied: 99 }, cat), 'main:16')!;
    // улучшения не выше редкости и числа перков; уровень = база (не выше maxLevel) + улучшения
    expect(hi.upgradesApplied).toBeLessThanOrEqual(Math.max(sword.upgradesMax!, sword.upgradesApplied!));
    expect(hi.level! - hi.upgradesApplied! + hi.upgradesMax!).toBeLessThanOrEqual(55); // потолок игры itemLevelCap
    expect(hi.durability).toBe(hi.durabilityMax);
    const lo = entryAt(setFields(model, 'main:16', { level: -5, durability: -1, upgradesApplied: -1 }, cat), 'main:16')!;
    expect(lo.level).toBe(def.levelMin);
    expect(lo.durability).toBe(0);
    expect(lo.upgradesApplied).toBe(0);
    // факел без улучшений и гнезда: эти поля не появляются
    const torch = entryAt(setFields(model, 'main:17', { upgradesApplied: 3, gem: { itemId: gemDef.id, level: 5 } }, cat), 'main:17')!;
    expect(torch.upgradesApplied).toBeUndefined();
    expect(torch.gem).toBeUndefined();
  });

  it('самоцвет: вставка с зажатым уровнем, снятие; не-самоцвет даёт пустое гнездо', () => {
    const put = setFields(model, 'main:16', { gem: { itemId: gemDef.id, level: 9999 } }, cat);
    const g = gemOf(entryAt(put, 'main:16')!.gem)!;
    expect(g.itemId).toBe(gemDef.id);
    expect(g.level).toBe(gemDef.levelMax || 105);
    expect(entryAt(put, 'main:16')!.gem!.length).toBe(5);
    const off = setFields(put, 'main:16', { gem: null }, cat);
    expect(gemOf(entryAt(off, 'main:16')!.gem)).toBeNull();
    expect(gemOf(entryAt(setFields(model, 'main:16', { gem: { itemId: material.id, level: 1 } }, cat), 'main:16')!.gem)).toBeNull();
  });

  it('правка без изменений возвращает ту же модель', () => {
    const sword = entryAt(model, 'main:16')!;
    expect(setFields(model, 'main:16', { level: sword.level, durability: sword.durability }, cat)).toBe(model);
    expect(setFields(model, 'main:5', { level: 3 }, cat)).toBe(model);
  });

  it('удаление и добавление: ячейка должна быть из раскладки и пустой', () => {
    const removed = removeAt(model, 'main:16');
    expect(entryAt(removed, 'main:16')).toBeNull();
    expect(removeAt(model, 'main:5')).toBe(model);
    expect(addAt(model, 'main:16', mat(16, 1), cat, cells)).toBe(model); // занята
    expect(addAt(model, 'main:77', mat(77, 1), cat, cells)).toBe(model); // вне раскладки
    expect(addAt(model, 'extra:0', mat(0, 1), cat, cells)).not.toBe(model);
    const big = addAt(model, 'main:5', { ...mat(5, 1), count: 10 ** 6 }, cat, cells);
    expect(entryAt(big, 'main:5')!.count).toBe(material.maxStack);
  });

  it('сравнение инвентаря и счёт изменённых ячеек', () => {
    expect(sameInventory(model, { ...model })).toBe(true);
    const m = moveItem(model, 'main:16', 'main:17', cat, cells);
    expect(sameInventory(model, m)).toBe(false);
    expect(changedCells(model, m)).toBe(2);
    expect(changedCells(model, model)).toBe(0);
  });
});

describe('пересборка сейва', () => {
  const rebuilt = async (edit: (c: CharacterDocument['character']) => void) => {
    const d = await openCharacter(bytes, cat);
    edit(d.character);
    const out = buildBytes(bytes, saveCharacter(d, cat));
    const reopened = await openCharacter(out, cat);
    return { out, back: reopened.character, reopened };
  };

  it('без правок байты не меняются', async () => {
    const out = buildBytes(bytes, saveCharacter(doc, cat));
    expect(Buffer.from(out).equals(Buffer.from(bytes))).toBe(true);
  });

  it('добавленные предметы (оружие, броня, кольцо, стрелы, материал, фляга, самоцвет) читаются обратно и файл открывается', async () => {
    const pick = (f: (d: ItemDef) => boolean) => [...cat.items.values()].find(f)!;
    const items = [
      pick((d) => d.category === 'Weapons' && d.maxStack === 1 && (d.levelMin ?? 0) > 0),
      pick((d) => d.category === 'Equipment' && d.slot === 'Armour_UpperBody'),
      pick((d) => d.category === 'Equipment' && d.slot === 'Armour_Ring'),
      pick((d) => d.category === 'Ammunition' && d.maxStack > 1),
      material,
      pick((d) => d.category === 'Consumables' && d.maxStack === 1),
      gemDef,
    ];
    const slots = ['main:5', 'main:6', 'main:7', 'main:8', 'main:9', 'extra:0', 'extra:1'];
    const { back, reopened } = await rebuilt((c) => {
      let m: InventoryModel = { equipment: c.equipment, main: c.main, extra: c.extra };
      items.forEach((d, i) => { m = addAt(m, slots[i], newEntry(d.id, 0, 30, c.level, cat), cat, cells); });
      c.main = m.main; c.extra = m.extra;
    });
    expect(reopened.readOnly).toBeNull();
    const got = { equipment: back.equipment, main: back.main, extra: back.extra };
    items.forEach((d, i) => {
      const e = entryAt(got, slots[i])!;
      expect(e.itemId).toBe(d.id);
      expect(e.unknown).toBeUndefined();
      expect(e.count).toBe(d.maxStack > 1 ? Math.min(30, d.maxStack) : 1);
      expect(e.flags).toBe(newEntry(d.id, 0, 30, back.level, cat).flags);
    });
    expect(back.equipment).toEqual(doc.character.equipment);
  });

  it('перенос и правка полей сохраняются', async () => {
    const { back } = await rebuilt((c) => {
      let m: InventoryModel = { equipment: c.equipment, main: c.main, extra: c.extra };
      m = moveItem(m, 'main:16', 'extra:2', cat, cells);
      m = setFields(m, 'extra:2', { level: 40, upgradesApplied: 2, gem: { itemId: gemDef.id, level: 10 } }, cat);
      c.main = m.main; c.extra = m.extra;
    });
    const e = entryAt({ equipment: back.equipment, main: back.main, extra: back.extra }, 'extra:2')!;
    expect(e).toMatchObject({ level: 40, upgradesApplied: 2 });
    expect(gemOf(e.gem)).toEqual({ itemId: gemDef.id, level: 10 });
    expect(back.main.some((x) => x.slot === 16 && x.count > 0)).toBe(false);
  });

  it('saveCharacter ловит подмену неизвестных записей', async () => {
    const d = await openCharacter(bytes, cat);
    // известная запись превращена в «неизвестную» по id — сохранение отказывает
    d.character.main = d.character.main.map((e) => (e.slot === 20 ? { ...e, itemId: 0xdeadbeef } : e));
    expect(() => saveCharacter(d, cat)).toThrow();
  });

  it('пересборка сейва: изменённый предмет читается обратно', async () => {
    const { back } = await rebuilt((c) => {
      let m: InventoryModel = { equipment: c.equipment, main: c.main, extra: c.extra };
      m = addAt(m, 'main:5', newEntry(byName(SWORD).id, 0, 1, 30, cat), cat, cells);
      m = setFields(m, 'main:5', { rarity: 4 }, cat);
      m = setFields(m, 'main:5', { upgradesApplied: 3 }, cat);
      m = duplicateAt(m, 'main:5', layoutOf(m, cat).bag);
      c.main = m.main; c.extra = m.extra;
    });
    const e = entryAt({ equipment: back.equipment, main: back.main, extra: back.extra }, 'main:5')!;
    expect(e).toMatchObject({ upgradesMax: 5, upgradesApplied: 3, level: 33, flags: 0x33 });
    expect(e.durabilityMax).toBe(durabilityMaxOf(byName(SWORD), 33, 4));
    expect(back.main.filter((x) => x.itemId === e.itemId && x.count > 0).length).toBeGreaterThanOrEqual(2);
  });
});

describe('редкость, улучшения, уровень, прочность', () => {
  const put = (name: string, key = 'main:5', charLevel = 30, patch?: Parameters<typeof setFields>[2]) => {
    // создаём с младшей допустимой редкостью (Common, если разрешён): тесты меняют редкость от неё
    const m = addAt(model, key, newEntry(byName(name).id, 0, 1, charLevel, cat, 0), cat, cells);
    return patch ? setFields(m, key, patch, cat) : m;
  };
  const get = (m: InventoryModel, key = 'main:5') => entryAt(m, key)!;


  it('редкость: допустимые кнопки; меч (generateRarity) — любая, Common по умолчанию', () => {
    const m = put(SWORD);
    expect(get(m)).toMatchObject({ upgradesMax: 1, level: 30 });
    expect(rarityOptions(get(m), cat).every((o) => o.enabled)).toBe(true);
    expect(rarityOptions(get(m), cat).find((o) => o.selected)!.rarity).toBe(0);
    // щит без generateRarity — только каталожная
    const shield = put('Shield_T7_Tank');
    expect(rarityOptions(get(shield), cat).filter((o) => o.enabled).map((o) => o.rarity)).toEqual([2]);
    // ключ — без шаблона: ничего нельзя
    expect(rarityOptions({ slot: 0, itemId: byName('Key_Skeleton_Bone_Dungeon02').id, count: 1, flags: 0 }, cat).some((o) => o.enabled)).toBe(false);
  });

  it('смена редкости на Legendary: upgradesMax 5, гнездо, прочность пересчитана; доля прочности сохраняется', () => {
    let m = put(SWORD, 'main:5', 55); // Common: база ≤ 55 − 1 = 54
    expect(get(m).durabilityMax).toBe(durabilityMaxOf(byName(SWORD), get(m).level, 0));
    m = setFields(m, 'main:5', { durability: Math.floor(get(m).durabilityMax! / 2) }, cat);
    const share = get(m).durability! / get(m).durabilityMax!;
    m = setFields(m, 'main:5', { rarity: 4 }, cat);
    const e = get(m);
    // база + редкость не выше 55 (проверено в игре 29.11): 55 → база 50
    const max = durabilityMaxOf(byName(SWORD), 50, 4);
    expect(e).toMatchObject({ upgradesMax: 5, upgradesApplied: 0, level: 50, durabilityMax: max, flags: 0x33 });
    expect(e.gem!.length).toBe(5);
    expect(e.durability).toBe(Math.round(max * share));
  });

  it('улучшения сдвигают уровень; понижение редкости срезает улучшения', () => {
    let m = put(SWORD, 'main:5', 30, { rarity: 4 });
    m = setFields(m, 'main:5', { upgradesApplied: 5 }, cat);
    expect(get(m)).toMatchObject({ upgradesApplied: 5, level: 35 });
    expect(get(m).durabilityMax).toBe(durabilityMaxOf(byName(SWORD), 35, 4));
    m = setFields(m, 'main:5', { rarity: 1 }, cat);
    expect(get(m)).toMatchObject({ upgradesMax: 2, upgradesApplied: 2, level: 32 });
    expect(get(m).durabilityMax).toBe(durabilityMaxOf(byName(SWORD), 32, 1));
  });

  it('уровень: база зажата в [min..max] и база + редкость ≤ 55; пишется база + улучшения', () => {
    let m = put(SWORD, 'main:5', 30, { rarity: 4 });
    m = setFields(m, 'main:5', { upgradesApplied: 5 }, cat);
    expect(get(setFields(m, 'main:5', { level: 9999 }, cat)).level).toBe(55); // база 50 + 5: игра опустила 60 до 55/55 (проверено в игре 29.11)
    expect(get(setFields(m, 'main:5', { level: 1 }, cat)).level).toBe(6); // 1 + 5
    expect(get(setFields(m, 'main:5', { level: 40 }, cat)).level).toBe(40);
  });

  it('щит с записанной «чужой» редкостью (5/5, как в сейве) остаётся выбранным', () => {
    const e = { ...newEntry(byName('Shield_T7_Tank').id, 0, 1, 50, cat), upgradesMax: 5, upgradesApplied: 5, level: 50 };
    expect(rarityOptions(e, cat).find((o) => o.selected)!.rarity).toBe(4);
  });

  it('«Починить», «Наполнить», «Дублировать»', () => {
    let m = put(SWORD, 'main:5', 30, { durability: 1 });
    expect(get(repair(m, 'main:5')).durability).toBe(get(m).durabilityMax);
    expect(repair(repair(m, 'main:5'), 'main:5').main).toEqual(repair(m, 'main:5').main);
    const flask = put('Tool_Water_Pouch_Refillable', 'main:6');
    expect(get(refill(flask, 'main:6', cat), 'main:6')).toMatchObject({ liquid: 1280, liquidMax: 1280 });
    expect(get(setFields(flask, 'main:6', { liquid: 99999 }, cat), 'main:6').liquid).toBe(1280);
    // копия — в первую свободную ячейку того же контейнера, не затрагивая оригинал
    m = put(SWORD, 'main:5', 30, { rarity: 4 });
    const d = duplicateAt(m, 'main:5', layoutOf(m, cat).bag);
    const free = layoutOf(m, cat).bag.find((c) => c.startsWith('main:') && !entryAt(m, c))!;
    expect(get(d, free)).toMatchObject({ itemId: get(m).itemId, upgradesMax: 5 });
    expect(get(d, free).gem).not.toBe(get(m).gem);
    expect(get(d)).toEqual(get(m));
    expect(duplicateAt(m, 'main:39', layoutOf(m, cat).bag)).toBe(m); // пустая ячейка
  });
});

describe('«Дублировать» из меню: копия с максимальным стаком', () => {
  const bagOf = (m: InventoryModel) => layoutOf(m, cat).bag;
  const freeMain = (m: InventoryModel) => bagOf(m).find((c) => c.startsWith('main:') && !entryAt(m, c))!;

  it('стакаемый: копия всех полей, стопка — maxStack; оригинал не меняется', () => {
    const m = addAt(model, 'main:5', mat(5, 3), cat, cells);
    const free = freeMain(m);
    const d = duplicateMaxAt(m, 'main:5', bagOf(m), cat);
    const copy = entryAt(d, free)!;
    expect({ ...copy, slot: 0, count: 0 }).toEqual({ ...entryAt(m, 'main:5')!, slot: 0, count: 0 });
    expect(copy.count).toBe(material.maxStack);
    expect(entryAt(d, 'main:5')!.count).toBe(3);
  });

  it('нестакаемый: точная копия (редкость, улучшения, самоцвет, прочность)', () => {
    let m = addAt(model, 'main:5', newEntry(byName(SWORD).id, 5, 1, 30, cat), cat, cells);
    m = setFields(m, 'main:5', { rarity: 4 }, cat);
    m = setFields(m, 'main:5', { upgradesApplied: 3 }, cat);
    m = setFields(m, 'main:5', { durability: 7, gem: { itemId: gemDef.id, level: 1 } }, cat);
    const free = freeMain(m);
    const d = duplicateMaxAt(m, 'main:5', bagOf(m), cat);
    const src = entryAt(m, 'main:5')!;
    const copy = entryAt(d, free)!;
    expect({ ...copy, slot: 0 }).toEqual({ ...src, slot: 0 });
    expect(copy.count).toBe(1);
    expect(copy.gem).toBeDefined();
    expect(copy.gem).not.toBe(src.gem);
  });

  it('инвентарь полон — копия уходит в рюкзак, и наоборот', () => {
    let m = addAt(model, 'main:5', mat(5, 3), cat, cells);
    for (const c of bagOf(m)) if (c.startsWith('main:') && !entryAt(m, c)) m = addAt(m, c, mat(0, 1), cat, cells);
    const freeExtra = bagOf(m).find((c) => c.startsWith('extra:') && !entryAt(m, c));
    expect(freeExtra).toBeDefined(); // у тестового персонажа есть рюкзак со свободными ячейками
    const d = duplicateMaxAt(m, 'main:5', bagOf(m), cat);
    expect(entryAt(d, freeExtra!)).toMatchObject({ itemId: entryAt(m, 'main:5')!.itemId, count: material.maxStack });
    // из рюкзака при полном рюкзаке — в инвентарь
    let r = addAt(model, freeExtra!, mat(0, 3), cat, cells);
    for (const c of bagOf(r)) if (c.startsWith('extra:') && !entryAt(r, c)) r = addAt(r, c, mat(0, 1), cat, cells);
    const d2 = duplicateMaxAt(r, freeExtra!, bagOf(r), cat);
    expect(changedCells(r, d2)).toBe(1);
    expect(bagOf(r).find((c) => !entryAt(r, c) && entryAt(d2, c))).toMatch(/^main:/);
  });

  it('нет свободной ячейки нигде — модель без изменений', () => {
    let m = addAt(model, 'main:5', mat(5, 3), cat, cells);
    for (const c of bagOf(m)) if (!entryAt(m, c)) m = addAt(m, c, mat(0, 1), cat, cells);
    expect(duplicateMaxAt(m, 'main:5', bagOf(m), cat)).toBe(m);
    const empty = freeMain(model);
    expect(duplicateMaxAt(model, empty, bagOf(model), cat)).toBe(model); // пустая ячейка
  });
});

describe('краска брони и вещей внешнего вида', () => {
  const vanity = [...cat.items.values()].find((d) => d.debugName.startsWith('Vanity_') && d.category === 'Equipment' && d.paint)!;
  const palette = [...cat.items.values()].find((d) => d.category === 'ColorPalette')!;

  it('красится броня пяти слотов — и вещи внешнего вида, и обычная; кольца и оружие нет', () => {
    const defs = [...cat.items.values()];
    expect(isPaintable(vanity)).toBe(true);
    expect(isPaintable(defs.find((d) => d.debugName.startsWith('Armor_') && d.slot === 'Armour_LowerBody' && d.paint))).toBe(true);
    // броня без своей раскраски — игра пишет «Этот предмет нельзя окрасить»
    const bare = defs.find((d) => d.category === 'Equipment' && d.slot === 'Armour_Feet' && !d.paint);
    expect(bare).toBeDefined();
    expect(isPaintable(bare)).toBe(false);
    // явный запрет игры IsNonTintable (маска ныряльщика): раскраска есть, но красить нельзя
    expect(isPaintable(defs.find((d) => d.debugName === 'Armor_T6_Unique_Water_DivingMask_Helmet'))).toBe(false);
    expect(isPaintable(defs.find((d) => d.slot === 'Armour_Ring'))).toBe(false);
    expect(isPaintable(palette)).toBe(false);
  });

  it('ставится и снимается у брони, переживает сохранение', async () => {
    const free = [...cells].find((c) => c.startsWith('main:') && !entryAt(model, c))!;
    const m0 = addAt(model, free, newEntry(vanity.id, 0, 1, 1, cat), cat, cells);
    const painted = setFields(m0, free, { color: palette.id }, cat);
    const e = entryAt(painted, free)!;
    expect(e.color).toBe(palette.id);
    expect(e.flags & 0x08).toBe(0x08);
    // не палитра — краска не ставится
    expect(entryAt(setFields(m0, free, { color: material.id }, cat), free)!.color).toBeUndefined();
    // не броня — поле не появляется
    const plain = [...cells].find((c) => { const x = entryAt(model, c); return !!x && !isPaintable(cat.items.get(x.itemId)) && x.color === undefined; })!;
    expect(entryAt(setFields(model, plain, { color: palette.id }, cat), plain)!.color).toBeUndefined();
    const off = entryAt(setFields(painted, free, { color: null }, cat), free)!;
    expect(off.color).toBeUndefined();
    expect(off.flags & 0x08).toBe(0);

    const d = await openCharacter(bytes, cat);
    d.character.main = painted.main; d.character.extra = painted.extra; d.character.equipment = painted.equipment;
    const back = await openCharacter(buildBytes(bytes, saveCharacter(d, cat)), cat);
    expect(entryAt({ equipment: back.character.equipment, main: back.character.main, extra: back.character.extra }, free)!.color).toBe(palette.id);
  });
});
