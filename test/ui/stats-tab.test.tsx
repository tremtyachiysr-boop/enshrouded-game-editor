// @vitest-environment jsdom
import { readFileSync } from 'node:fs';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../../src/ui/App';
import { previewPlatform } from '../../src/platform/preview';

const store = new Map<string, string>();
beforeEach(() => {
  store.clear();
  store.set('lang', 'ru'); // тесты на русских текстах; по умолчанию программа на английском
  vi.stubGlobal('localStorage', { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v); } });
});
afterEach(cleanup);

const bytes = new Uint8Array(readFileSync('test/fixtures/stats-test-slot.ksd'));

async function openStats() {
  const platform = previewPlatform({ fixture: bytes });
  render(<App platform={platform} />);
  fireEvent.click(await screen.findByRole('tab', { name: 'Характеристики' }, { timeout: 5000 }));
}

/** Значение строки по её подписи (dt -> dd). */
const rowValue = (name: string) => {
  const dt = screen.getAllByText(name).find((e) => e.tagName === 'DT');
  if (!dt) throw new Error(`нет строки «${name}»`);
  return dt.nextElementSibling!.textContent;
};

describe('вкладка «Характеристики»', () => {
  it('числа только из сейва (без «Отдыха», огня рядом и оружия в руке, сложность «Обычная»)', async () => {
    await openStats();
    await screen.findByTestId('stats-level');
    expect(screen.getByTestId('stats-level').textContent).toBe('9');
    expect(screen.getByTestId('stats-xp').textContent).toContain('6029 / 7325');
    expect(screen.getByTestId('stats-flame').textContent).toBe('6');
    expect(rowValue('Здоровье')).toBe('1438');
    expect(rowValue('Мана')).toBe('216');
    expect(rowValue('Выносливость')).toBe('220');
    expect(rowValue('Урон в ближнем бою')).toBe('+25%');
    expect(rowValue('Время пребывания в Пелене')).toBe('10:00');
    expect(rowValue('Сопротивление морозу')).toBe('12');
    expect(screen.queryByText(/Благословение Пламени/)).toBeNull();
    expect(screen.queryByText('Условия')).toBeNull();
  });
  it('подвкладки: Основные -> Урон -> Защита', async () => {
    await openStats();
    await screen.findByTestId('stats-level');
    // «Телосложение» есть и на скрытой вкладке «Персонаж» (кольцо дерева) — ищем только строки панели (DT)
    const statRow = (name: string) => screen.queryAllByText(name).find((e) => e.tagName === 'DT');
    expect(statRow('Телосложение')).toBeTruthy();
    expect(rowValue('Телосложение')).toBe('5');
    fireEvent.click(screen.getByRole('tab', { name: 'Урон' }));
    expect(statRow('Телосложение')).toBeUndefined();
    expect(rowValue('Критический урон')).toBe('+167%');
    expect(screen.getByText('Урон от оружия')).toBeTruthy();
    fireEvent.click(screen.getByRole('tab', { name: 'Защита' }));
    expect(screen.getByText('Блок')).toBeTruthy();
    const [table, byItem] = screen.getAllByRole('table');
    // разбивка брони по вещам: щит пламенного свода есть в списке
    expect(within(byItem!).getByText('Щит пламенного свода')).toBeTruthy();
    expect(within(table).getByText('Физическая защита')).toBeTruthy();
    expect(within(table).getByText('Сопротивление яду')).toBeTruthy();
    fireEvent.click(screen.getByRole('tab', { name: 'Основные' }));
    expect(statRow('Телосложение')).toBeTruthy();
  });

  it('верхние вкладки переключаются', async () => {
    await openStats();
    await screen.findByTestId('stats-level');
    fireEvent.click(screen.getByRole('tab', { name: 'Персонаж' }));
    expect(screen.queryByTestId('stats-level')).toBeNull();
    fireEvent.click(screen.getByRole('tab', { name: 'Характеристики' }));
    await waitFor(() => expect(rowValue('Здоровье')).toBe('1438'));
  });
});
