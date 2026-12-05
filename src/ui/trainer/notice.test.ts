import { describe, expect, it } from 'vitest';
import { loadCatalog } from '../../core/data/catalog';
import { noticeText } from './TrainerPage';

describe('автоотключение «держать»: текст по настоящей причине', () => {
  const cat = loadCatalog();
  it('нет значения, пределы, смена атрибута, прочее', () => {
    expect(noticeText('critDamage: выключено — NoComponent', cat, 'ru')).toContain('нет этого значения');
    expect(noticeText('critDamage: выключено — BadRange', cat, 'ru')).toContain('безопасные пределы');
    expect(noticeText('health: выключено — RootChanged', cat, 'ru')).toContain('потеряла персонажа');
    expect(noticeText('critChance: выключено — Inactive', cat, 'ru')).toContain('не дала держать');
    expect(noticeText('critChance: выключено — Inactive', cat, 'ru')).not.toContain('потеряла персонажа');
  });
  it('время суток: игра не показала новое время — не «ничего не изменено»', () => {
    const text = noticeText('timeOfDay: не применено — игра не приняла время', cat, 'ru') ?? '';
    expect(text).toContain('Время суток');
    expect(text).toContain('не показала новое время');
    expect(text).not.toContain('Ничего не изменено');
    expect(noticeText('timeOfDay: не применено — у игры своя скорость', cat, 'ru')).toContain('спите в кровати');
    expect(noticeText('timeOfDay: не применено — у игры своя скорость', cat, 'en')).toContain('sleeping');
    expect(noticeText('timeOfDay: недоступно на этой версии игры', cat, 'en')).toContain('Time of day');
  });
  it('функция недоступна на этой версии игры: понятный текст без технических слов', () => {
    for (const id of ['stacks', 'durability', 'addXp']) {
      const text = noticeText(`${id}: недоступно на этой версии игры`, cat, 'ru') ?? '';
      expect(text).toContain('недоступно на этой версии игры');
      expect(text).not.toContain('не проверена');
    }
    expect(noticeText('stacks: недоступно на этой версии игры', cat, 'en')).toContain('not available on this game version');
  });
});
