// @vitest-environment jsdom
import { readFileSync } from 'node:fs';
import { cleanup, render, screen, waitFor, fireEvent } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../../src/ui/App';
import { previewPlatform } from '../../src/platform/preview';
import { sha256Hex } from '../../src/platform/sha';
import { openBytes } from '../../src/core/save/core';
import { bodyOf } from '../../src/core/save/model-access';

// Память вместо localStorage: в этой связке Node/jsdom глобальный localStorage бывает не определён
const store = new Map<string, string>();
beforeEach(() => {
  store.clear();
  store.set('lang', 'ru'); // тесты на русских текстах; по умолчанию программа на английском
  vi.stubGlobal('localStorage', {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => { store.set(k, v); },
  });
});
afterEach(cleanup);

const bytes = new Uint8Array(readFileSync('test/fixtures/preview-character.ksd'));
const nameOf = async () => bodyOf((await openBytes(bytes)).model!, 'character_data', 'characterData')!.name;

/** Выбрать язык в выпадающем списке строки состояния по его названию. */
function pickLang(name: string) {
  fireEvent.click(screen.getByTestId('lang-button'));
  fireEvent.click(screen.getByRole('option', { name: new RegExp(name) }));
}

describe('App', () => {
  it('показывает имя персонажа из фикстуры', async () => {
    const name = (await nameOf());
    const platform = previewPlatform({ fixture: bytes });
    render(<App platform={platform} />);
    await waitFor(() => expect(screen.getAllByText(name, { exact: false }).length).toBeGreaterThan(0));
  });

  it('переключатель языка меняет заголовок и запоминается', async () => {
    const platform = previewPlatform({ fixture: bytes });
    render(<App platform={platform} />);
    const ruTitle = await screen.findByTestId('mode-editor');
    const before = ruTitle.textContent;
    pickLang('English');
    await waitFor(() => expect(screen.getByTestId('mode-editor').textContent).not.toBe(before));
    expect(localStorage.getItem('lang')).toBe('en');
  });

  it('игра не запущена: редактор, «Трейнер» неактивен; выбор сохранения — над экипировкой', async () => {
    const platform = previewPlatform({ fixture: bytes });
    render(<App platform={platform} />);
    await waitFor(() => expect(screen.getByTestId('save-block').closest('.char-tab__left')).toBeTruthy());
    expect(screen.getByTestId('mode-editor').getAttribute('aria-pressed')).toBe('true');
    expect((screen.getByTestId('mode-trainer') as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(screen.getByTestId('mode-trainer'));
    expect(screen.queryByTestId('trainer-page')).toBeNull();
    expect(screen.getByRole('tab', { name: 'Персонаж' })).toBeTruthy();
  });

  it('игра запущена: сразу «Трейнер», «Редактор сейвов» неактивен', async () => {
    const platform = { ...previewPlatform({ fixture: bytes }), gameRunning: async () => true };
    render(<App platform={platform} />);
    await waitFor(() => expect(screen.getByTestId('trainer-page')).toBeTruthy());
    expect(screen.getByTestId('mode-trainer').getAttribute('aria-pressed')).toBe('true');
    expect((screen.getByTestId('mode-editor') as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByTestId('mode-map') as HTMLButtonElement).disabled).toBe(false);
  });

  it('программа открыта при запущенной игре: игру закрыли — первый сейв открывается сам', async () => {
    const name = (await nameOf());
    const base = previewPlatform({ fixture: bytes });
    let running = true;
    const platform = {
      ...base,
      gameRunning: async () => running,
      // как в Tauri: пока игра запущена, слоты приходят с причиной и не открываются
      listSaves: async () => (await base.listSaves()).map((s) => (running ? { ...s, problem: 'Игра запущена' } : s)),
    };
    render(<App platform={platform} />);
    await waitFor(() => expect(screen.getByTestId('trainer-page')).toBeTruthy());
    expect(screen.queryAllByText(name, { exact: false }).length).toBe(0);
    running = false; // GameGate заметит за ≤2 с
    await waitFor(() => expect(screen.getAllByText(name, { exact: false }).length).toBeGreaterThan(0), { timeout: 6000 });
  }, 10000);

  it('по умолчанию — английский; выбранный язык запоминается', async () => {
    store.delete('lang');
    const platform = previewPlatform({ fixture: bytes });
    const first = render(<App platform={platform} />);
    await waitFor(() => expect(screen.getByTestId('lang-button').textContent).toBe('EN'));
    pickLang('Deutsch');
    expect(localStorage.getItem('lang')).toBe('de');
    expect(screen.queryByTestId('lang-list')).toBeNull();
    first.unmount();
    render(<App platform={platform} />);
    await waitFor(() => expect(screen.getByTestId('lang-button').textContent).toBe('DE'));
  });

  it('«О программе»: открывается по версии в строке состояния, Ko-fi — через платформу', async () => {
    const base = previewPlatform({ fixture: bytes });
    const openDonate = vi.fn(async () => {});
    render(<App platform={{ ...base, openDonate }} />);
    fireEvent.click(await screen.findByTestId('editor-version'));
    const dialog = await screen.findByTestId('about-dialog');
    expect(dialog.textContent).toContain('SergeiRomanovi4');
    expect(dialog.textContent).toContain('MIT');
    fireEvent.click(screen.getByRole('button', { name: 'Поддержать на Ko-fi' }));
    expect(openDonate).toHaveBeenCalledTimes(1);
  });

  it('предпросмотр: gameRunning=false, writeSave пишет в память, без правок файл не трогает', async () => {
    const platform = previewPlatform({ fixture: bytes });
    expect(await platform.gameRunning()).toBe(false);
    const slots = await platform.listSaves();
    expect(slots).toHaveLength(1);
    const opened = await platform.openSave(slots[0].path);
    // модель без правок: файл не меняется, бэкапа нет, отпечаток прежний
    const same = await platform.writeSave(slots[0].path, opened.sha256, opened.model!);
    expect(same).toMatchObject({ backup: '', sha256: opened.sha256 });
    // правка уровня: файл меняется, бэкап создаётся, отпечаток новый
    const ch = bodyOf(opened.model!, 'player_character', 'character')!;
    const model = { ...opened.model!, blocks: opened.model!.blocks.map((b) => (b.name === 'player_character' ? { ...b, body: { ...ch, level: ch.level - 1 } } : b)) };
    const res = await platform.writeSave(slots[0].path, opened.sha256, model);
    expect(res.backup).not.toBe('');
    expect(res.sha256).not.toBe(opened.sha256);
    expect(bodyOf((await platform.openSave(slots[0].path)).model!, 'player_character', 'character')!.level).toBe(ch.level - 1);
    // файл с тех пор изменился (игра сохранила) — старый отпечаток не подходит
    await expect(platform.writeSave(slots[0].path, opened.sha256, model)).rejects.toThrow();
  });
});
