// Тексты ошибок: код ядра -> понятный текст на языке интерфейса; неизвестное -> общий текст, без технических слов.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ERROR_CODES, chestReadOnlyText, errorCode, errorText, errorTexts } from '../../src/i18n/errors';

const BAD = /байт|блок|запис[ьи]\b|формат|смещени|\bid\b|json|@|player_|world_|block|byte|offset|record|0x/i;

afterEach(() => vi.restoreAllMocks());

describe('тексты ошибок', () => {
  it('код и код с подробностями переводятся на оба языка', () => {
    expect(errorCode('game-running')).toBe('game-running');
    expect(errorCode(new Error('write-failed|Не записать: Отказано в доступе (os error 5)'))).toBe('write-failed');
    expect(errorText('game-running', 'ru', 'save')).toMatch(/Игра запущена/);
    expect(errorText('game-running', 'en', 'save')).toMatch(/game is running/);
    expect(errorText('changed', 'ru', 'save')).toMatch(/Откройте слот заново/);
    expect(errorText('name-too-long|x', 'ru', 'worldSave')).toMatch(/Слишком длинное название/);
    expect(errorText(new Error('chest-changed'), 'en', 'worldSave')).toMatch(/Open the world again/);
  });

  it('у каждого кода есть русский и английский текст без технических слов', () => {
    expect(Object.keys(errorTexts('en')).sort()).toEqual(Object.keys(errorTexts('ru')).sort());
    for (const lang of ['ru', 'en'] as const) {
      for (const code of ERROR_CODES) {
        const text = errorText(code, lang, 'save');
        expect(text, `${lang}:${code}`).toBeTruthy();
        expect(text, `${lang}:${code}`).not.toMatch(BAD);
      }
    }
  });

  it('неизвестная ошибка — общий текст места; исходный текст уходит в консоль', () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const raw = 'Проверка записи не прошла: байты не совпали @12345 player_character';
    expect(errorText(new Error(raw), 'ru', 'save')).toBe('Не получилось. Сейв не изменён.');
    expect(errorText(raw, 'en', 'save')).toBe('Something went wrong. The save was not changed.');
    expect(errorText(new Error('Windows: код 5'), 'en', 'open')).toMatch(/Could not read the save/);
    expect(errorText('unknown-code|x', 'ru', 'worldSave')).toBe('Не получилось. Мир не изменён.');
    expect(warn).toHaveBeenCalledWith('[ошибка]', raw);
    for (const lang of ['ru', 'en'] as const) {
      for (const ctx of ['open', 'save', 'world', 'worldSave', 'backups', 'restore', 'map', 'folder'] as const) {
        expect(errorText('нет такого', lang, ctx)).not.toMatch(BAD);
      }
    }
  });

  it('причина «только чтение» у сундука — простыми словами', () => {
    for (const lang of ['ru', 'en'] as const) {
      for (const code of ['chest-overlap', 'chest-odd', 'chest-big-stack', 'что-то новое']) {
        expect(chestReadOnlyText(code, lang)).not.toMatch(BAD);
      }
    }
    expect(chestReadOnlyText('chest-big-stack', 'ru')).toMatch(/стопка/);
  });
});
