// Окно отказа записи (решение 27.12.2026): фразы по кодам, общая фраза, служебный текст для буфера.
import { describe, expect, it } from 'vitest';
import { ERROR_CODES } from '../../src/i18n/errors';
import { REFUSAL_CODES, refusalLines, refusalReport } from '../../src/i18n/refusals';
import { LANGS } from '../../src/i18n';

describe('отказ записи', () => {
  it('у каждой своей фразы — известный код ошибки', () => {
    // server-running — не код ядра: тот же game-running, когда запущен выделенный сервер.
    for (const c of REFUSAL_CODES.filter((k) => k !== 'server-running' && k !== 'no-catalog')) expect(ERROR_CODES, c).toContain(c);
  });

  it('выделенный сервер и нет данных предметов — свои фразы (таблица ядра 1.5.5)', () => {
    expect(refusalLines(new Error('game-running|enshrouded_server.exe'), 'en')).toEqual([
      'The Enshrouded dedicated server is running. Close the server and save again. The save was not changed.',
    ]);
    expect(refusalLines(new Error('game-running|enshrouded.exe'), 'ru')[0]).toMatch(/^Игра запущена\./);
    expect(refusalLines(new Error('no-catalog|items'), 'ru')).toEqual([
      'Данные предметов игры ещё не загружены до конца. Дождитесь конца загрузки и сохраните ещё раз. Сейв не изменён.',
    ]);
  });

  it('понятная причина: одна строка, без подробностей после «|»', () => {
    expect(refusalLines(new Error('file-busy|C:\\x\\character0.ksd: os error 32'), 'ru')).toEqual([
      'Файл сейва занят другой программой. Закройте её и сохраните ещё раз. Сейв не изменён.',
    ]);
    expect(refusalLines(new Error('game-running'), 'en')).toEqual([
      'The game is running. Close Enshrouded and save again. The save was not changed.',
    ]);
  });

  it('технический или неизвестный отказ — общая фраза и подсказка «Скопировать»', () => {
    const general = ['The program stopped the write. The save was not changed.', 'To report this, press “Copy” and paste the copied text into your message.'];
    expect(refusalLines(new Error('build-failed|player_knowledge: key repeated'), 'en')).toEqual(general);
    expect(refusalLines(new Error('verify-failed|block 3'), 'en')).toEqual(general);
    expect(refusalLines(new Error('Странная длина строки: 99'), 'en')).toEqual(general);
  });

  it('на всех языках фразы есть и не пустые; «Скопировать» в подсказке — как на кнопке', async () => {
    const { t } = await import('../../src/i18n');
    for (const l of LANGS) {
      const lines = refusalLines(new Error('build-failed|x'), l.code);
      expect(lines, l.code).toHaveLength(2);
      for (const s of lines) expect(s.trim().length, l.code).toBeGreaterThan(0);
      expect(lines[1], l.code).toContain(t('refusal.copy', l.code));
      expect(lines.join(' '), l.code).not.toContain('build-failed');
    }
  });

  it('служебный текст: английский, код, подробности, что писалось, версии', () => {
    const r = refusalReport(new Error('build-failed|player_character: skill 0x12 repeated'), {
      app: '1.5.5', gameBuild: 21000000, madeFor: 'Steam 1, game 2', write: 'character+world', at: new Date('2026-12-27T10:00:00Z'),
    });
    expect(r.split('\n')).toEqual([
      'Enshrouded Game Editor 1.5.5',
      'Game build (Steam): 21000000',
      'Made for: Steam 1, game 2',
      'Write: character + world',
      'Code: build-failed',
      'Details: player_character: skill 0x12 repeated',
      'Time: 2026-12-27T10:00:00.000Z',
    ]);
    const raw = refusalReport(new Error('Странная длина строки: 99'), { app: '1', gameBuild: null, madeFor: '-', write: 'character' });
    expect(raw).toContain('Code: none');
    expect(raw).toContain('Details: Странная длина строки: 99');
    expect(raw).toContain('Game build (Steam): unknown');
  });
});
