import { describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { noticeText } from '../../src/ui/trainer/TrainerPage';

const cat = loadCatalog();

describe('уведомления трейнера простыми словами', () => {
  it('значение не вернулось — просим перезайти в мир', () => {
    const ru = noticeText('runSpeed: не возвращено', cat, 'ru')!;
    expect(ru).toMatch(/перезайдите в мир/i);
    expect(ru).not.toContain('runSpeed');
    expect(noticeText('runSpeed: не возвращено', cat, 'en')).toContain('Re-enter the world');
  });

  it('выключено по пределам — прежний текст', () => {
    expect(noticeText('runSpeed: выключено — BadRange', cat, 'ru')).toContain('безопасные пределы');
  });
});
