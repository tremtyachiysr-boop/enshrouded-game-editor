// @vitest-environment jsdom
import { readFileSync } from 'node:fs';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../../src/ui/App';
import { StatusBar } from '../../src/ui/shell/StatusBar';
import { previewPlatform } from '../../src/platform/preview';

vi.unmock('../../src/ui/shell/HomePage');

const store = new Map<string, string>();
beforeEach(() => {
  store.clear();
  store.set('lang', 'ru');
  vi.stubGlobal('localStorage', {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => { store.set(k, v); },
  });
});
afterEach(cleanup);

const bytes = new Uint8Array(readFileSync('test/fixtures/preview-character.ksd'));
const platform = () => previewPlatform({ fixture: bytes });

describe('«Что умеет»', () => {
  it('приветствие при запуске, без кнопок; режим — из шапки', async () => {
    render(<App platform={platform()} />);
    const page = await screen.findByTestId('home-page');
    for (const m of ['editor', 'map', 'trainer']) expect(screen.getByTestId(`home-${m}`)).toBeTruthy();
    expect(page.querySelector('button')).toBeNull();
    // ни один режим в шапке не выбран, в строке состояния ссылки нет
    expect(screen.getByTestId('mode-editor').getAttribute('aria-pressed')).toBe('false');
    expect(screen.queryByText('Что умеет')).toBeNull();
    fireEvent.click(screen.getByTestId('mode-editor'));
    await waitFor(() => expect(screen.queryByTestId('home-page')).toBeNull());
    expect(screen.getByTestId('mode-editor').getAttribute('aria-pressed')).toBe('true');
  });
});

describe('«Больше не показывать»', () => {
  it('по умолчанию снята; отмечена — при следующем запуске приветствия нет', async () => {
    render(<App platform={platform()} />);
    const box = (await screen.findByTestId('home-page')).querySelector('input[type="checkbox"]') as HTMLInputElement;
    expect(box.checked).toBe(false);
    fireEvent.click(box);
    expect(store.get('home.atStart')).toBe('0');
    cleanup();
    render(<App platform={platform()} />);
    await screen.findByTestId('mode-editor');
    expect(screen.queryByTestId('home-page')).toBeNull();
  });
});

describe('строка состояния', () => {
  it('состояние трейнера: выкл / активен / с числом функций', () => {
    const { rerender } = render(<StatusBar lang="ru" onLang={() => {}} message={null} />);
    expect(screen.getByTestId('trainer-status').textContent).toBe('Трейнер выкл');
    rerender(<StatusBar lang="ru" onLang={() => {}} message={null} trainer={{ armed: true, holds: 0 }} />);
    expect(screen.getByTestId('trainer-status').textContent).toBe('Трейнер активен');
    rerender(<StatusBar lang="en" onLang={() => {}} message={null} trainer={{ armed: true, holds: 3 }} />);
    expect(screen.getByTestId('trainer-status').textContent).toBe('Trainer active · functions: 3');
  });
});
