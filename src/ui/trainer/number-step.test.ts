// Множители трейнера: кнопки +/− — целыми ×1 (лук — 0,1), вручную — до десятых.
import { describe, expect, it } from 'vitest';
import { SECTIONS, type Num } from './sections';
import { numText, parseNum, stepNum } from './TrainerPage';

const num = (id: string): Num => {
  const c = SECTIONS.flatMap((s) => s.rows).find((r) => r.id === id)!.control;
  if (c.kind !== 'number') throw new Error(id);
  return c;
};

describe('множители трейнера', () => {
  it('кнопки +/− у множителей — целыми, у лука — 0,1', () => {
    for (const id of ['critDamage', 'damageMelee', 'damageRanged', 'damageSpell', 'runSpeed', 'xpMultiplier']) {
      expect([num(id).step, num(id).input], id).toEqual([1, 0.1]);
    }
    expect([num('bowDraw').step, num('bowDraw').input]).toEqual([0.1, undefined]);
  });

  it('шаг кнопки — к следующему целому, в пределах', () => {
    const dmg = num('damageMelee'); // 0,1…50
    expect(stepNum(0.1, 1, dmg)).toBe(1);
    expect(stepNum(1, 1, dmg)).toBe(2);
    expect(stepNum(1.5, 1, dmg)).toBe(2);
    expect(stepNum(1.5, -1, dmg)).toBe(1);
    expect(stepNum(1, -1, dmg)).toBe(0.1);
    expect(stepNum(50, 1, dmg)).toBe(50);
    const run = num('runSpeed'); // 1…3
    expect(stepNum(1.5, 1, run)).toBe(2);
    expect(stepNum(2.7, 1, run)).toBe(3);
    const bow = num('bowDraw'); // 0,1…1 по 0,1
    expect(stepNum(0.5, 1, bow)).toBe(0.6);
    expect(stepNum(0.5, -1, bow)).toBe(0.4);
    expect(stepNum(0.1, -1, bow)).toBe(0.1);
  });

  it('ручной ввод — любое значение до десятых, в пределах', () => {
    const dmg = num('damageMelee');
    expect(parseNum('×2,5', 2, dmg)).toBe(2.5);
    expect(parseNum('3.14', 2, dmg)).toBe(3.1);
    expect(parseNum('0,05', 2, dmg)).toBe(0.1);
    expect(parseNum('99', 2, dmg)).toBe(50);
    expect(parseNum('abc', 2, dmg)).toBe(2);
    expect(parseNum('1,7', 2, num('xpMultiplier'))).toBe(1.7);
    expect(parseNum('0,9', 2, num('critDamage'))).toBe(1);
    expect(parseNum('0,55', 0.5, num('bowDraw'))).toBe(0.6);
    // не множители — как раньше, по шагу
    const comfort = SECTIONS.flatMap((s) => s.rows).find((r) => r.id === 'comfort')!.control as Num;
    expect(parseNum('30,6', 30, comfort)).toBe(31);
  });
  it('показ числа по языку: RU — запятая и пробел перед %, EN — точка и без пробела', () => {
    const x = num('bowDraw');
    expect(numText(0.5, x, 'ru')).toBe('×0,5');
    expect(numText(0.5, x, 'en')).toBe('×0.5');
    const pct = { ...x, unit: '%' } as Num;
    expect(numText(50, pct, 'ru')).toBe('50 %');
    expect(numText(50, pct, 'en')).toBe('50%');
  });
});
