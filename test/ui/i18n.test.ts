import { describe, expect, it } from 'vitest';
import { ru } from '../../src/i18n/ru';
import { en } from '../../src/i18n/en';
import { t } from '../../src/i18n';

describe('i18n', () => {
  it('ru и en имеют одинаковый набор ключей', () => {
    expect(Object.keys(en).sort()).toEqual(Object.keys(ru).sort());
  });
  it('заголовок приложения непустой', () => {
    expect(t('app.title', 'ru').length).toBeGreaterThan(0);
    expect(t('app.title', 'en').length).toBeGreaterThan(0);
  });
  it('подстановка {n} работает', () => {
    expect(t('app.points', 'ru', { n: 7 })).toContain('7');
    expect(t('app.points', 'en', { n: 7 })).toContain('7');
    expect(t('app.points', 'ru', { n: 7 })).not.toContain('{n}');
  });
});
