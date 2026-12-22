// @vitest-environment jsdom
// Части данных игры, пропущенные при подготовке (`skipped` манифеста), показываются окном при запуске.
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { SkippedNotice, skippedParts } from './SkippedNotice';

beforeEach(() => {
  const store = new Map<string, string>();
  vi.stubGlobal('localStorage', {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => void store.set(k, v),
    removeItem: (k: string) => void store.delete(k),
  });
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('SkippedNotice', () => {
  it('знакомые части — по порядку, без повторов; незнакомые не показываются', () => {
    expect(skippedParts(['ui', 'map', 'map', 'что-то-новое'])).toEqual(['map', 'ui']);
    expect(skippedParts(undefined)).toEqual([]);
  });
  it('показывает, что не подготовлено и на что влияет; закрывается по «ОК»', () => {
    render(<SkippedNotice lang="ru" parts={['map', 'trainer-ground', 'trainer-stacks', 'ui']} />);
    const box = screen.getByTestId('skipped-notice');
    expect(box.textContent).toContain('Карта показывается без рисунка местности и значков мест.');
    expect(box.textContent).toContain('Телепорт по карте не работает.');
    expect(box.textContent).toContain('Кнопка «Максимальный стак» в трейнере не меняет количество предметов.');
    expect(box.textContent).toContain('Часть картинок интерфейса и навыков не показывается');
    expect(box.textContent).toContain('Сейвы открываются и сохраняются как обычно.');
    fireEvent.click(screen.getByRole('button', { name: 'ОК' }));
    expect(screen.queryByTestId('skipped-notice')).toBeNull();
  });
  it('ничего не пропущено — окна нет', () => {
    render(<SkippedNotice lang="ru" parts={[]} />);
    expect(screen.queryByTestId('skipped-notice')).toBeNull();
  });
  it('после «ОК» тот же список при следующем запуске не показывается; другой список — показывается', () => {
    render(<SkippedNotice lang="ru" parts={['map']} />);
    fireEvent.click(screen.getByRole('button', { name: 'ОК' }));
    cleanup();
    render(<SkippedNotice lang="ru" parts={['map']} />);
    expect(screen.queryByTestId('skipped-notice')).toBeNull();
    cleanup();
    render(<SkippedNotice lang="ru" parts={['map', 'ui']} />);
    expect(screen.getByTestId('skipped-notice')).toBeTruthy();
  });
  it('пропуски исчезли и появились снова — окно показывается опять', () => {
    render(<SkippedNotice lang="ru" parts={['map']} />);
    fireEvent.click(screen.getByRole('button', { name: 'ОК' }));
    cleanup();
    render(<SkippedNotice lang="ru" parts={[]} />);
    cleanup();
    render(<SkippedNotice lang="ru" parts={['map']} />);
    expect(screen.getByTestId('skipped-notice')).toBeTruthy();
  });
  it('окно закрыли не кнопкой «ОК» до ответа — без «ОК» список не запоминается', () => {
    render(<SkippedNotice lang="ru" parts={['map']} />);
    cleanup();
    render(<SkippedNotice lang="ru" parts={['map']} />);
    expect(screen.getByTestId('skipped-notice')).toBeTruthy();
  });
  it('на другом языке — свои тексты', () => {
    render(<SkippedNotice lang="de" parts={['trainer-stacks']} />);
    expect(screen.getByTestId('skipped-notice').textContent).toContain('„Max. Stapel“');
  });
});
