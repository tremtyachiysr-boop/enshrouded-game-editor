import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { type CharacterDocument } from '../../src/core/save/document';
import type { ItemEntry } from '../../src/core/save/character-view';
import { computeStats } from '../../src/core/rules/character-stats';
import { describeItem, descriptionValues, formatInfoValue, gemOf } from '../../src/core/rules/item-info';
import { openCharacter } from '../open-save';

const cat = loadCatalog();
// Копия локального слота «Тест»: T7 Воин ур. 50 (улучшения 5/5), щит ур. 50, кольцо здоровья, меч ур. 55.
const FIXTURE = resolve(__dirname, '..', 'fixtures', 'stats-test-slot.ksd');
let doc: CharacterDocument;
const bySlot = (slot: number): ItemEntry => [...doc.character.equipment, ...doc.character.main].find((e) => e.slot === slot && e.count > 0)!;

beforeAll(async () => {
  doc = await openCharacter(new Uint8Array(readFileSync(FIXTURE)), cat);
});

describe('describeItem: броня', () => {
  const stats = () => computeStats(doc.character, doc.knowledge, cat, { preset: 'Default', rested: false, heatSource: 0, weaponSlot: null });

  it('шлем и нагрудник T7 ур. 50: броня совпадает с разбивкой defense.byItem', () => {
    const byItem = stats().defense.byItem;
    for (const slot of [5, 6]) {
      const e = bySlot(slot);
      const d = describeItem(e, cat);
      const row = byItem.find((r) => r.slot === slot)!;
      expect(e.level).toBe(50);
      expect(d.armor).not.toBeNull();
      for (const k of ['physical', 'magical', 'cut', 'pierce', 'blunt', 'fire', 'ice', 'lightning', 'fog'] as const) {
        expect(d.armor![k] ?? 0, `слот ${slot}, ${k}`).toBe(row[k]);
      }
    }
    // (23 + 15 × 50) × доля: шлем 124 / 62 — те же числа, что в таблице «Броня по предметам»
    expect(describeItem(bySlot(5), cat).armor).toMatchObject({ physical: 124, magical: 62 });
  });

  it('перки брони: броня считается на уровне своего улучшения, у неоткрытых не входит в итог', () => {
    const helm = bySlot(5);
    const full = describeItem(helm, cat);
    expect(full.perks.map((p) => p.armor.map((a) => a.type))).toEqual([['blunt'], ['pierce'], [], [], []]);
    // в сумме: перки позиций 0 и 1 открыты при 5/5; значения — округление по уровню 46 и 47
    expect(full.perks[0]!.level).toBe(46);
    expect(full.perks[1]!.level).toBe(47);
    expect(full.armor).toMatchObject({ blunt: full.perks[0]!.armor[0]!.value, pierce: full.perks[1]!.armor[0]!.value });

    // улучшено только на 1: перк 0 действует, 1..4 — нет (помечены неактивными, броня пронзающая не входит в итог)
    const part = describeItem({ ...helm, level: 46, upgradesApplied: 1 }, cat);
    expect(part.perks.map((p) => p.active)).toEqual([true, false, false, false, false]);
    expect(part.perks[1]!.unlockAt).toBe(2);
    expect(part.armor!.blunt).toBeGreaterThan(0);
    expect(part.armor!.pierce).toBeUndefined();
  });
});

describe('describeItem: щит, кольцо, оружие, навыки', () => {
  it('щит T7 ур. 50: блок 50 (как в эталоне панели), прочность и улучшения', () => {
    const e = bySlot(12);
    const d = describeItem(e, cat);
    expect(d.block).toBe(50);
    expect(d.durability).toEqual({ value: e.durability, max: e.durabilityMax });
    expect(d.upgrades).toEqual({ applied: 5, max: 5 });
    expect(d.count).toBeNull(); // щит не складывается
  });

  it('кольцо здоровья: прибавка к здоровью — и прямая, и строкой с подписью игры', () => {
    const d = describeItem(bySlot(10), cat);
    expect(d.direct.health).toBe(50);
    const row = d.rows.find((r) => cat.text(r.labelKey, 'ru') === 'Здоровье')!;
    expect(formatInfoValue(row, 'ru')).toBe('+50');
    expect(d.level).toBe(50);
  });

  it('перк «+N к навыку» ссылается на узел дерева; перк сверх применённых улучшений неактивен', () => {
    const ring = bySlot(10);
    const d = describeItem(ring, cat);
    const sk = d.perks.filter((p) => p.skill);
    expect(sk.length).toBeGreaterThan(0);
    for (const p of sk) expect(cat.skillNodes.has(p.skill!.nodeId)).toBe(true);
    const off = describeItem({ ...ring, upgradesApplied: 2 }, cat);
    expect(off.perks.map((p) => p.active)).toEqual([true, true, false, false, false]);
    // перк позиции 2 (навык) не действует, пока улучшений меньше 3
    expect(off.perks[2]!.skill).toBeDefined();
    expect(off.perks[2]!.active).toBe(false);
  });

  it('меч ур. 55 — как в игре (скриншот 28.11): «Урон 119,6», режущий 46 + 9,2, огонь 46 + 9,2 + 9,2', () => {
    const d = describeItem(bySlot(16), cat);
    // 10 × 1 × 1 × (1 + 0,15 × 55) = 92,5 → игра отбрасывает дробь: 46 + 46 = 92; перки — 10% от 92 = 9,2
    expect(d.damage!.base).toBe(92);
    expect(d.damage!.total).toBe(119.6);
    expect(d.damage!.power).toBe(false);
    expect(d.damage!.parts.map((p) => [p.type, p.value, p.extra])).toEqual([
      ['physicalCutDamage', 46, [9.2]], ['magicalFireDamage', 46, [9.2, 9.2]],
    ]);
    const heavy = d.perks.find((p) => p.damage.length)!;
    expect(heavy.damage[0]!.value).toBe(9.2);
    // у предмета без формулы урона (броня) блока урона нет
    expect(describeItem(bySlot(5), cat).damage).toBeNull();
  });

  it('лук ур. 55 — как в игре: «Сила 89,7», «Свойственный 69», огонь +6,9 + 6,9 + 6,9', () => {
    const d = describeItem(bySlot(31), cat);
    expect(d.damage).toMatchObject({ base: 69, total: 89.7, power: true });
    expect(d.damage!.parts.map((p) => [p.type, p.value, p.extra])).toEqual([['magicalFireDamage', 0, [6.9, 6.9, 6.9]]]);
  });

  it('самоцвет в оружии: «Самоцвет сожжения» ур. 55 — описание 7,1 с, 43 ед./с, раз в 5 с (скриншот игры)', () => {
    for (const slot of [16, 31]) {
      const g = describeItem(bySlot(slot), cat).gem!;
      expect(g).toMatchObject({ itemId: 3663511234, level: 55 });
      expect(descriptionValues(g.itemId, g.level, cat)!.map((v) => v.value)).toEqual([7100, 43, 5000]);
    }
    expect(gemOf(new Uint8Array([0xc2, 0xbe, 0x5c, 0xda, 0x37]))).toEqual({ itemId: 3663511234, level: 55 });
    expect(gemOf(undefined)).toBeNull();
  });

  it('«голый» предмет каталога: без уровня числа, зависящие от уровня, не показываются; имя и описание — есть', () => {
    const id = bySlot(5).itemId; // у шлема T7 уровень задан в каталоге (45)
    const d = describeItem({ itemId: id }, cat);
    expect(d.level).toBe(45);
    expect(d.armor).toMatchObject({ physical: 112 }); // (23 + 15 × 45) × 0,16 = 111,68
    expect(d.perks.every((p) => !p.active)).toBe(true);
    const sword = cat.items.get(306541910)!; // уровень 1..55 — без записи уровень неизвестен
    const s = describeItem({ itemId: sword.id }, cat);
    expect(s.level).toBeNull();
    expect(s.damage).toBeNull();
    expect(describeItem({ itemId: 1 }, cat).known).toBe(false);
  });

  it('количество — только у складываемых предметов', () => {
    const potion = bySlot(23); // Consumable_Potion_Health_T6
    expect(cat.items.get(potion.itemId)!.maxStack).toBeGreaterThan(1);
    expect(describeItem(potion, cat).count).toBe(potion.count);
  });
});

describe('formatInfoValue', () => {
  it('проценты, длительность и знак как в игре', () => {
    expect(formatInfoValue({ value: 24, fmt: 1, signed: true }, 'ru')).toBe('+24%');
    expect(formatInfoValue({ value: 600, fmt: 2, signed: false }, 'ru')).toBe('0,6 с');
    expect(formatInfoValue({ value: -500, fmt: 2, signed: true }, 'en')).toBe('-0.5 s');
    expect(formatInfoValue({ value: 90000, fmt: 2, signed: false }, 'ru')).toBe('1:30 м');
    expect(formatInfoValue({ value: 14, fmt: 0, signed: false }, 'ru')).toBe('14');
  });
});

describe('порядок строк подсказки', () => {
  it('у похожих предметов одинаковый: у всех зелий здоровья «+» сначала здоровье, потом лечение со временем', () => {
    const cat = loadCatalog();
    const keys = (id: number) => describeItem({ itemId: id }, cat).rows.map((r) => r.labelKey);
    // Целебное зелье + (T1) и Совершенное зелье здоровья + (T6): в данных игры порядок разный
    expect(keys(2949322768)).toEqual(keys(2461980355));
  });
});

describe('урон стрел', () => {
  it('Взрывная стрела IV ур. 50 — «Урон 42», урон от огня 42 (скриншот игры 28.11)', () => {
    const d = describeItem({ itemId: 4160116201 }, loadCatalog());
    expect(d.damage!.total).toBe(42);
    expect(d.damage!.parts.map((p) => [p.type, p.value])).toEqual([['magicalFireDamage', 42]]);
  });
});

describe('тип пищи (бафф слота Food)', () => {
  const cat = loadCatalog();
  const food = (id: number) => {
    const f = describeItem({ itemId: id }, cat).food;
    return f ? [cat.text(f.labelKey, 'ru'), cat.text(f.typeKey, 'ru')] : null;
  };
  it('Говяжье рагу — «Тип: Мясо», Черный кофе — «Тип: Жидкость»', () => {
    expect(food(2634459448)).toEqual(['Тип', 'Мясо']);
    expect(food(4208954912)).toEqual(['Тип', 'Жидкость']);
  });
  it('у зелья типа пищи нет', () => {
    expect(food(2949322768)).toBeNull();
  });
});
