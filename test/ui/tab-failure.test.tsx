// @vitest-environment jsdom
// С7 (стресс-тесты 06.12): после патча игры в данных может не оказаться нужного числа — вкладка
// не должна превращать окно в белое. Опыт до уровня тогда не показывается, а сбой вкладки — сообщение.
import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { xpNeed } from '../../src/core/rules/character-stats';
import { ErrorBoundary } from '../../src/ui/kit';

afterEach(() => { cleanup(); vi.restoreAllMocks(); });

describe('сбой данных игры не роняет окно', () => {
  it('xpNeed: нет числа в данных — null, а не исключение', () => {
    const cat = loadCatalog();
    expect(xpNeed(20, cat)).toBeGreaterThan(0);
    const balancing = { ...cat.stats.balancing };
    delete (balancing as Record<string, unknown>).xpSeedEnemy;
    const broken = { ...cat, stats: { ...cat.stats, balancing } } as typeof cat;
    expect(xpNeed(20, broken)).toBeNull();
  });

  it('вкладка упала при отрисовке — сообщение вместо неё, соседнее содержимое на месте', () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const Boom = () => { throw new Error('stats.balancing.x: нет числа'); };
    render(
      <div>
        <p>шапка</p>
        <ErrorBoundary fallback={<p role="alert">вкладка не показана</p>}><Boom /></ErrorBoundary>
      </div>,
    );
    expect(screen.getByRole('alert').textContent).toBe('вкладка не показана');
    expect(screen.getByText('шапка')).toBeTruthy();
  });
});
