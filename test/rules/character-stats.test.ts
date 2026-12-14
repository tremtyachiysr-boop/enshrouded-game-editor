import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { type CharacterDocument } from '../../src/core/save/document';
import { computeStats, flameLevelOf, freezeSeconds, maxFlameLevel, withFlameLevel, xpNeed, type StatsOptions } from '../../src/core/rules/character-stats';
import { openCharacter } from '../open-save';

const cat = loadCatalog();
// Копия локального слота «Тест» (ур. 9, Пламя 6, экипировка T7 Воин, меч в слоте 16) — эталон скриншота пользователя.
const FIXTURE = resolve(__dirname, '..', 'fixtures', 'stats-test-slot.ksd');
const OPTS: StatsOptions = { preset: 'Hard', rested: true, heatSource: 4, weaponSlot: 16 };
let doc: CharacterDocument;

beforeAll(async () => {
  doc = await openCharacter(new Uint8Array(readFileSync(FIXTURE)), cat);
});

const stats = (o: Partial<StatsOptions> = {}, character = doc.character) =>
  computeStats(character, doc.knowledge, cat, { ...OPTS, ...o });

describe('экран «Характеристики»: эталон скриншота (слот «Тест», Hard, Отдых, у огня 4, меч в руке)', () => {
  it('левая колонка', () => {
    const s = stats().summary;
    expect(s).toMatchObject({
      level: 9, xp: 6029, xpNeed: 7325, flameLevel: 6, attrBonusFromFlame: 5,
      health: 1438, mana: 216, stamina: 292,
      meleeDmgPct: 25, rangedDmgPct: 25, magicDmgPct: 25,
      oxygen: 27, fogResistanceLevel: 6, fogSeconds: 600,
    });
  });

  it('основы', () => {
    const b = stats().basics;
    expect(b.attributes).toEqual({ constitution: 5, spirit: 5, endurance: 5, strength: 5, dexterity: 5, intelligence: 5 });
    expect(b.regen).toEqual({ health: 105, healthDelaySec: 0, mana: 5, manaDelaySec: 0.5, stamina: 86, staminaDelaySec: 0.5 });
    expect(b.misc).toEqual({
      healingPct: 0, reviveSeconds: 6, reviveHealPct: 10, freezeBuildupPct: 0,
      frostResistance: 16, frostResistSeconds: 1540, wetSeconds: 570,
    });
  });

  it('повреждения', () => {
    const d = stats().damage;
    expect(d).toMatchObject({
      critDamagePct: 167, critChancePct: 12, critMeleePct: 14, critMagicPct: 0, critRangedPct: 0,
      sneakPct: 900, mercilessPct: 500, backstabPct: 10, skillShotPct: 0,
    });
    expect(d.vsEnemyPct).toEqual({ magical: 0, melee: 4, ranged: 0, flying: 0, undead: 0, drak: 0, fell: 0, scavenger: 0, vukah: 0, wildlife: 0 });
    expect(d.weaponPct).toEqual({ oneHand: 15, twoHand: 0, greatsword: 0, staff: 0, wand: 0, bow: 0, dagger: 0, throwable: 0, unarmed: 0 });
    expect(d.typePct).toEqual({ blunt: 0, cut: 0, pierce: 0, fire: 0, ice: 0, lightning: 0, fog: 0 });
  });

  it('защита', () => {
    const f = stats().defense;
    expect(f.block).toBe(50);
    expect(f.parry).toBe(390);
    expect(f.armorPhysical).toEqual({ total: 579, cut: 78, pierce: 88, blunt: 87 });
    expect(f.armorMagical).toEqual({ total: 290, fire: 0, ice: 0, lightning: 0, fog: 15 });
    expect(Object.values(f.resistPct).every((v) => v === 0)).toBe(true);
    // разбивка по вещам складывается в итог
    const sum = (k: 'physical' | 'magical' | 'cut' | 'pierce' | 'blunt' | 'fog') => f.byItem.reduce((a, i) => a + i[k], 0);
    expect([sum('physical'), sum('magical'), sum('cut'), sum('pierce'), sum('blunt'), sum('fog')]).toEqual([579, 290, 78, 88, 87, 15]);
    expect(f.byItem.map((i) => i.slot)).toEqual([...f.byItem.map((i) => i.slot)].sort((a, b) => a - b));
  });
});

describe('частные случаи', () => {
  it('xpNeed: уровни 1..5 из таблицы, дальше формула', () => {
    expect([1, 2, 3, 4, 5].map((l) => xpNeed(l, cat))).toEqual([1000, 2023, 3046, 4069, 5092]);
    expect(xpNeed(9, cat)).toBe(7325);
    expect(xpNeed(49, cat)).toBe(11825);
    expect(xpNeed(6, cat)).toBe(6987);
  });

  it('уровень Пламени = 1 + флаги Flame_Level_* со значением 2', () => {
    expect(cat.stats.flameFlags).toHaveLength(10);
    expect(flameLevelOf(doc.knowledge, cat)).toBe(6);
    const none = { ...doc.knowledge, entries: doc.knowledge.entries.filter((e) => !cat.stats.flameFlags.includes(e.id)) };
    expect(flameLevelOf(none, cat)).toBe(1);
    const three = { ...none, entries: [...none.entries, ...cat.stats.flameFlags.slice(0, 3).map((id) => ({ id, value: 2 })), { id: cat.stats.flameFlags[3]!, value: 1 }] };
    expect(flameLevelOf(three, cat)).toBe(4);
  });

  it('смена уровня Пламени: ступени по порядку, чужие записи не трогаются, тот же блок без изменений', () => {
    const k = doc.knowledge;
    expect(maxFlameLevel(cat)).toBe(11);
    expect(withFlameLevel(k, cat, 6)).toBe(k);
    for (const lvl of [1, 3, 11]) {
      const n = withFlameLevel(k, cat, lvl);
      expect(flameLevelOf(n, cat)).toBe(lvl);
      expect(cat.stats.flameFlags.map((id) => n.entries.find((e) => e.id === id)?.value ?? 0))
        .toEqual(cat.stats.flameFlags.map((_, i) => (i < lvl - 1 ? 2 : 0)));
      const others = (b: typeof k) => b.entries.filter((e) => !cat.stats.flameFlags.includes(e.id));
      expect(others(n)).toEqual(others(k));
    }
    // за пределами — к границам
    expect(flameLevelOf(withFlameLevel(k, cat, 0), cat)).toBe(1);
    expect(flameLevelOf(withFlameLevel(k, cat, 99), cat)).toBe(11);
    // ступень со значением не 2 (не выполнена) при понижении остаётся как есть, при повышении — выполнена
    const odd = { ...k, entries: [...k.entries.filter((e) => e.id !== cat.stats.flameFlags[7]), { id: cat.stats.flameFlags[7]!, value: 1 }] };
    expect(withFlameLevel(odd, cat, 3).entries.find((e) => e.id === cat.stats.flameFlags[7])?.value).toBe(1);
    expect(withFlameLevel(odd, cat, 11).entries.find((e) => e.id === cat.stats.flameFlags[7])?.value).toBe(2);
  });

  it('узел Attribute с rank > 0: +1 к атрибуту, здоровье +50', () => {
    const node = [...cat.skillNodes.values()].find((n) => n.attribute === cat.stats.attributeGuids.constitution)!;
    const base = stats();
    const withNode = stats({}, { ...doc.character, skills: [...doc.character.skills, { id: node.id, rank: 1 }] });
    expect(withNode.basics.attributes.constitution).toBe(6);
    expect(withNode.summary.health - base.summary.health).toBe(50);
    // узел с rank 0 не считается
    const zero = stats({}, { ...doc.character, skills: [...doc.character.skills, { id: node.id, rank: 0 }] });
    expect(zero.basics.attributes.constitution).toBe(5);
  });

  it('пресет Default: кислород 30; Hard: 27', () => {
    expect(stats({ preset: 'Default' }).summary.oxygen).toBe(30);
    expect(stats().summary.oxygen).toBe(27);
  });

  it('без «Отдыха» выносливость 220 и регенерация 50', () => {
    const s = stats({ rested: false });
    expect(s.summary.stamina).toBe(220);
    expect(s.basics.regen.stamina).toBe(50);
  });

  it('без источника тепла мороз 12 и время 19:20; без оружия шанс крита 5%', () => {
    const s = stats({ heatSource: 0, weaponSlot: null });
    expect(s.basics.misc.frostResistance).toBe(12);
    expect(s.basics.misc.frostResistSeconds).toBe(1160);
    expect(s.damage.critChancePct).toBe(5);
    expect(freezeSeconds(16, 1, cat)).toBe(1540);
  });
});
