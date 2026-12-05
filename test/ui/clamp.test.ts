import { describe, expect, it } from 'vitest';
import { clampInput } from '../../src/ui/kit/clamp';

describe('clampInput', () => {
  it('сверх максимума → максимум', () => expect(clampInput('999', 9, 1, 50)).toBe(50));
  it('ниже минимума → минимум', () => expect(clampInput('0', 9, 1, 50)).toBe(1));
  it('не число → прежнее значение', () => {
    expect(clampInput('abc', 9, 1, 50)).toBe(9);
    expect(clampInput('', 9, 1, 50)).toBe(9);
    expect(clampInput('  ', 9, 1, 50)).toBe(9);
  });
  it('дробное отбрасывается к целому', () => {
    expect(clampInput('12.7', 9, 1, 50)).toBe(12);
    expect(clampInput('-3.5', 9, -10, 50)).toBe(-3);
  });
  it('значение в диапазоне не меняется', () => expect(clampInput('25', 9, 1, 50)).toBe(25));
});
