// Экипировка: строгий фильтр по слоту предмета, кольца, рюкзак; правка через хранилище и запись в сейв.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { pickableItems } from '../../src/core/data/pickable';
import type { ItemDef } from '../../src/core/data/types';
import { buildBytes } from '../../src/core/save/core';
import { saveCharacter, type CharacterDocument } from '../../src/core/save/document';
import { bodyOf } from '../../src/core/save/model-access';
import { DOLL_SLOT_TYPE, EQUIP_KEYS, dollSlotOf, equipmentChangeAllowed, fitsDollSlot, pickFilterFor } from '../../src/core/save/equipment';
import { backpackCapacity, entryAt, type InventoryModel } from '../../src/core/save/inventory-cells';
import { newEntry } from '../../src/core/save/new-entry';
import { initialState, reducer, type Action, type EditorState } from '../../src/ui/state/document-store';
import type { SaveSlot } from '../../src/platform/types';
import { openCharacter } from '../open-save';

const cat = loadCatalog();
const slot: SaveSlot = { path: 'x', source: 'manual', slot: 0, name: 'T', level: 1, modified: 0 };
const byName = (n: string): ItemDef => [...cat.items.values()].find((d) => d.debugName === n)!;
const HELMET = byName('Armor_T7_Warrior_DPS_Helmet'), CHEST = byName('Armor_T7_Warrior_DPS_Chest_Loot');
const RING_A = byName('Ring_T1_Ring_of_Mana'), SMALL_BP = byName('Backpack_T0'), GLIDER = byName('Tool_Glider_T1');
let doc: CharacterDocument;
let bytes: Uint8Array;
const load = (d: CharacterDocument) => reducer(initialState, { type: 'loaded', doc: d, slot }, cat);
const run = (s: EditorState, ...as: Action[]) => as.reduce((st, a) => reducer(st, a, cat), s);
const inv = (s: EditorState): InventoryModel => ({ equipment: s.doc!.character.equipment, main: s.doc!.character.main, extra: s.doc!.character.extra });
const at = (s: EditorState, key: string) => entryAt(inv(s), key);
const MAT = [...cat.items.values()].find((d) => d.category === 'Materials' && d.maxStack >= 50)!;
/** Фикстура (рюкзак на 32) с вещью в 21-й ячейке рюкзака. */
const withFarItem = () => run(load(doc), { type: 'itemAdd', key: 'extra:20', itemId: MAT.id, count: 5 });

beforeAll(async () => {
  bytes = new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'preview-character.ksd')));
  doc = await openCharacter(bytes, cat);
});

describe('фильтр слотов', () => {
  it('ячейки куклы: тип слота предмета по ячейке', () => {
    expect(DOLL_SLOT_TYPE).toHaveLength(16);
    expect(EQUIP_KEYS[5]).toBe('equipment:5');
    expect(dollSlotOf('equipment:15')).toBe(15);
    expect(dollSlotOf('main:5')).toBeUndefined();
    expect(dollSlotOf('equipment:16')).toBeUndefined();
  });

  it('в шлем — только шлемы, в нагрудник — только нагрудники, в кольцо — только кольца …', () => {
    expect(fitsDollSlot(HELMET, 5)).toBe(true);
    expect(fitsDollSlot(HELMET, 6)).toBe(false);
    expect(fitsDollSlot(CHEST, 6)).toBe(true);
    expect(fitsDollSlot(CHEST, 5)).toBe(false);
    expect(fitsDollSlot(RING_A, 10)).toBe(true);
    expect(fitsDollSlot(RING_A, 11)).toBe(true);
    expect(fitsDollSlot(RING_A, 12)).toBe(false);
    expect(fitsDollSlot(GLIDER, 14)).toBe(true);
    expect(fitsDollSlot(GLIDER, 13)).toBe(false);
    expect(fitsDollSlot(SMALL_BP, 15)).toBe(true);
    // внешний вид (0–4) — та же броня по частям тела
    expect(fitsDollSlot(HELMET, 0)).toBe(true);
    expect(fitsDollSlot(HELMET, 1)).toBe(false);
    expect(fitsDollSlot(undefined, 5)).toBe(false);
  });

  it('фильтр окна выбора: у каждой ячейки все предметы — ровно её слота; оружия и прочего нет', () => {
    const pool = pickableItems(cat, () => true);
    for (let s = 0; s < 16; s++) {
      const fit = pool.filter((p) => pickFilterFor(inv(load(doc)), s, cat)(p.def));
      expect(fit.length, `ячейка ${s}`).toBeGreaterThan(0);
      expect(fit.every((p) => p.def.slot === DOLL_SLOT_TYPE[s])).toBe(true);
    }
  });

  it('кольцо: то, что надето во втором кольце, в выборе не показывается (бонус не складывается)', () => {
    const m = inv(load(doc));
    const other = entryAt(m, 'equipment:11')!.itemId;
    expect(pickFilterFor(m, 10, cat)(cat.items.get(other)!)).toBe(false);
    expect(pickFilterFor(m, 10, cat)(RING_A)).toBe(true);
  });

  it('рюкзак: в выборе любой (при замене на меньший не влезшее удаляется)', () => {
    const m = inv(withFarItem());
    expect(pickFilterFor(m, 15, cat)(SMALL_BP)).toBe(true);
    expect(pickFilterFor(m, 15, cat)(byName('Backpack_T2_NEW'))).toBe(true);
  });
});

describe('правка экипировки в хранилище', () => {
  it('снять (удалить) шлем и надеть другой; чужой слот — отказ', () => {
    const empty = run(load(doc), { type: 'itemRemove', key: 'equipment:5' });
    expect(at(empty, 'equipment:5')).toBeNull();
    expect(empty.dirty).toBe(true);
    const wrong = run(empty, { type: 'itemAdd', key: 'equipment:5', itemId: CHEST.id, count: 1 });
    expect(wrong).toBe(empty);
    const ok = run(empty, { type: 'itemAdd', key: 'equipment:5', itemId: HELMET.id, count: 1 });
    expect(at(ok, 'equipment:5')).toMatchObject({ itemId: HELMET.id, count: 1 });
    expect(at(ok, 'equipment:5')!.level).toBeGreaterThan(0);
  });

  it('два одинаковых кольца — отказ (и добавлением, и переносом)', () => {
    const ringB = at(load(doc), 'equipment:11')!.itemId;
    const s = run(load(doc), { type: 'itemRemove', key: 'equipment:10' });
    expect(run(s, { type: 'itemAdd', key: 'equipment:10', itemId: ringB, count: 1 })).toBe(s);
    // перенос второго кольца в первое — можно (во втором становится пусто); обмен колец — тоже
    const moved = run(s, { type: 'itemMove', from: 'equipment:11', to: 'equipment:10' });
    expect(at(moved, 'equipment:10')!.itemId).toBe(ringB);
    const swapped = run(load(doc), { type: 'itemMove', from: 'equipment:10', to: 'equipment:11' });
    expect(at(swapped, 'equipment:11')!.itemId).toBe(at(load(doc), 'equipment:10')!.itemId);
    // кольцо из инвентаря, такое же как во втором кольце, в первое не встаёт
    const inBag = run(load(doc), { type: 'itemAdd', key: 'main:5', itemId: ringB, count: 1 });
    expect(run(inBag, { type: 'itemMove', from: 'main:5', to: 'equipment:10' })).toBe(inBag);
  });

  it('перенос из инвентаря: подходящее — надевается (обмен с надетым), неподходящее — отказ', () => {
    const s = run(load(doc), { type: 'itemAdd', key: 'main:5', itemId: HELMET.id, count: 1 });
    const was = at(s, 'equipment:5')!;
    const worn = run(s, { type: 'itemMove', from: 'main:5', to: 'equipment:5' });
    expect(at(worn, 'equipment:5')!.itemId).toBe(HELMET.id);
    expect(at(worn, 'main:5')!.itemId).toBe(was.itemId);
    expect(run(s, { type: 'itemMove', from: 'main:5', to: 'equipment:6' })).toBe(s);
    // надетое на занятую ячейку инвентаря с неподходящим предметом — отказ (обмен вернул бы его в шлем)
    const mat = [...cat.items.values()].find((d) => d.category === 'Materials' && d.maxStack >= 50)!;
    const m2 = run(load(doc), { type: 'itemAdd', key: 'main:5', itemId: mat.id, count: 3 });
    expect(run(m2, { type: 'itemMove', from: 'equipment:5', to: 'main:5' })).toBe(m2);
    // в пустую ячейку инвентаря — снимается
    const off = run(load(doc), { type: 'itemMove', from: 'equipment:5', to: 'main:5' });
    expect(at(off, 'equipment:5')).toBeNull();
    expect(at(off, 'main:5')!.itemId).toBe(was.itemId);
  });

  it('«Снять»: в первую свободную ячейку инвентаря; рюкзак с вещами не снимается', () => {
    const s = run(load(doc), { type: 'itemUnequip', key: 'equipment:12' });
    expect(at(s, 'equipment:12')).toBeNull();
    const first = ['main:0', 'main:1', 'main:2', 'main:3', 'main:4', 'main:5'].find((k) => !at(load(doc), k))!;
    expect(at(s, first)!.itemId).toBe(at(load(doc), 'equipment:12')!.itemId);
    const bp = withFarItem();
    expect(run(bp, { type: 'itemUnequip', key: 'equipment:15' })).toBe(bp);
    expect(run(bp, { type: 'itemMove', from: 'equipment:15', to: 'main:5' })).toBe(bp);
    const big = run(bp, { type: 'itemAdd', key: 'main:5', itemId: byName('Backpack_T2_NEW').id, count: 1 }, { type: 'itemMove', from: 'main:5', to: 'equipment:15' });
    expect(cat.items.get(at(big, 'equipment:15')!.itemId)!.debugName).toBe('Backpack_T2_NEW');
    // пустой рюкзак снимается
    const plain = run(load(doc), ...doc.character.extra.map((e): Action => ({ type: 'itemRemove', key: `extra:${e.slot}` })), { type: 'itemUnequip', key: 'equipment:15' });
    expect(at(plain, 'equipment:15')).toBeNull();
  });

  it('рюкзак удалён — его содержимое удалено; заменён на меньший — удалено то, что не влезло (Ctrl+Z возвращает)', () => {
    const bp = withFarItem();
    expect(bp.doc!.character.extra.length).toBeGreaterThan(1);
    const gone = run(bp, { type: 'itemRemove', key: 'equipment:15' });
    expect(at(gone, 'equipment:15')).toBeNull();
    expect(gone.doc!.character.extra).toEqual([]);
    expect(run(gone, { type: 'undo' }).doc!.character.extra).toEqual(bp.doc!.character.extra);
    const cap = backpackCapacity(cat, SMALL_BP.id)!;
    const keep = (s: EditorState) => s.doc!.character.extra.filter((e) => e.slot < cap);
    // «Заменить» на маленький
    const rep = run(bp, { type: 'itemReplace', key: 'equipment:15', itemId: SMALL_BP.id });
    expect(at(rep, 'equipment:15')!.itemId).toBe(SMALL_BP.id);
    expect(rep.doc!.character.extra).toEqual(keep(bp));
    expect(at(rep, 'extra:20')).toBeNull();
    // перетаскиванием из инвентаря: прежний рюкзак встаёт в ячейку инвентаря, лишнее удалено
    const old = at(bp, 'equipment:15')!.itemId;
    const moved = run(bp, { type: 'itemAdd', key: 'main:5', itemId: SMALL_BP.id, count: 1 }, { type: 'itemMove', from: 'main:5', to: 'equipment:15' });
    expect(at(moved, 'equipment:15')!.itemId).toBe(SMALL_BP.id);
    expect(at(moved, 'main:5')!.itemId).toBe(old);
    expect(at(moved, 'extra:20')).toBeNull();
    // из ячейки рюкзака, которая не влезет в новый, — отказ (прежний рюкзак встал бы туда и пропал)
    const far = run(bp, { type: 'itemRemove', key: 'extra:20' }, { type: 'itemAdd', key: 'extra:20', itemId: SMALL_BP.id, count: 1 });
    expect(at(far, 'extra:20')!.itemId).toBe(SMALL_BP.id);
    expect(run(far, { type: 'itemMove', from: 'extra:20', to: 'equipment:15' })).toBe(far);
  });

  it('уровень, редкость, прочность надетого правятся как в инвентаре', () => {
    const s = run(load(doc), { type: 'itemEdit', key: 'equipment:12', patch: { durability: 10 } });
    expect(at(s, 'equipment:12')!.durability).toBe(10);
    // внешний вид-шлем (3 улучшения доступно, 0 применено): улучшения поднимают уровень (база + улучшения)
    const helm = at(load(doc), 'equipment:0')!;
    const up = run(load(doc), { type: 'itemEdit', key: 'equipment:0', patch: { upgradesApplied: 2 } });
    expect(at(up, 'equipment:0')).toMatchObject({ upgradesApplied: 2, level: helm.level! + 2 });
    const r = run(s, { type: 'itemRepair', key: 'equipment:12' });
    expect(at(r, 'equipment:12')!.durability).toBe(at(r, 'equipment:12')!.durabilityMax);
  });

  it('отмена возвращает экипировку; без правок — не dirty', () => {
    const s = run(load(doc), { type: 'itemRemove', key: 'equipment:5' }, { type: 'undo' });
    expect(at(s, 'equipment:5')).not.toBeNull();
    expect(s.dirty).toBe(false);
  });

  it('проверка правил смотрит только изменившиеся ячейки', () => {
    const m = inv(load(doc));
    const helmet = newEntry(HELMET.id, 5, 1, 50, cat);
    const twoSame = { ...m, equipment: m.equipment.map((e) => (e.slot === 11 ? { ...entryAt(m, 'equipment:10')!, slot: 11 } : e)) };
    // исходно одинаковые кольца (странный сейв) не мешают сменить шлем
    const next = { ...twoSame, equipment: twoSame.equipment.map((e) => (e.slot === 5 ? helmet : e)) };
    expect(equipmentChangeAllowed(twoSame, next, cat)).toBe(true);
    expect(equipmentChangeAllowed(m, twoSame, cat)).toBe(false);
  });
});

describe('запись в сейв', () => {
  it('снятый шлем и новое кольцо: сейв перечитывается, ячейки и маска на месте, руки не тронуты', async () => {
    const ringOther = at(load(doc), 'equipment:11')!.itemId;
    const ring = [...cat.items.values()].find((d) => d.slot === 'Armour_Ring' && d.id !== ringOther && d.id !== at(load(doc), 'equipment:10')!.itemId)!;
    const s = run(load(doc),
      { type: 'itemUnequip', key: 'equipment:5' },
      { type: 'itemRemove', key: 'equipment:10' },
      { type: 'itemAdd', key: 'equipment:10', itemId: ring.id, count: 1 });
    const out = buildBytes(bytes, saveCharacter(s.doc!, cat));
    const back = await openCharacter(out, cat);
    expect(back.readOnly).toBeNull();
    expect(back.character._equipDoll).toBe(true);
    expect(back.character.equipment.map((e) => e.slot)).toEqual([0, 1, 2, 3, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);
    expect(entryAt(back.character, 'equipment:10')!.itemId).toBe(ring.id);
    const was = bodyOf(doc.model, 'player_character', 'character')!;
    const now = bodyOf(back.model, 'player_character', 'character')!;
    expect(now.equipMask).toBe((was.equipMask & ~(1 << 5)) >>> 0);
    // руки (старшие биты маски), каталог контейнеров и хвост блока не тронуты
    expect(now.equipMask >>> 16).toBe(was.equipMask >>> 16);
    expect(now.directory).toEqual(was.directory);
    expect(now.tail).toBe(was.tail);
  });
});
