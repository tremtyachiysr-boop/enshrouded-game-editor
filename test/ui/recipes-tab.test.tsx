// @vitest-environment jsdom
// Вкладка «Рецепты»: список, «Открыть все» → отмена/возврат → «Сохранить» пишет персонажа И мир.
import { readFileSync } from 'node:fs';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

// тяжёлые тесты (2485 рецептов, сборка двух файлов): запас по времени при параллельном прогоне всего набора
vi.setConfig({ testTimeout: 60000 });
const W = { timeout: 15000 };
import { App } from '../../src/ui/App';
import { loadCatalog } from '../../src/core/data/catalog';
import { flameLevelOf } from '../../src/core/rules/character-stats';
import { recipeData, recipeStates } from '../../src/core/rules/recipes';
import { buildBytes } from '../../src/core/save/core';
import { previewPlatform } from '../../src/platform/preview';
import type { Platform } from '../../src/platform/types';
import { openCharacter, openWorld } from '../open-save';

const store = new Map<string, string>();
beforeEach(() => {
  store.clear();
  store.set('lang', 'ru'); // тесты на русских текстах; по умолчанию программа на английском
  vi.stubGlobal('localStorage', { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v); } });
});
afterEach(cleanup);

const cat = loadCatalog();
const bytes = new Uint8Array(readFileSync('test/fixtures/preview-character.ksd'));
const worldBytes = new Uint8Array(readFileSync('test/fixtures/preview-world.ksd'));


function makePlatform(withWorld = true) {
  const base = previewPlatform({ fixture: bytes, worldFixture: withWorld ? worldBytes : undefined });
  const writeSave = vi.fn(base.writeSave);
  const writeSavePair = vi.fn(base.world!.writeSlot);
  return { platform: { ...base, writeSave, world: { ...base.world!, writeSlot: writeSavePair } } as Platform, writeSave, writeSavePair };
}
const saveBtn = () => screen.getByRole('button', { name: 'Сохранить' }) as HTMLButtonElement;

async function openTab(platform: Platform) {
  render(<App platform={platform} />);
  await waitFor(() => expect(screen.getByRole('tab', { name: 'Рецепты' })).toBeTruthy(), W);
  fireEvent.click(screen.getByRole('tab', { name: 'Рецепты' }));
  await waitFor(() => expect(screen.getByRole('button', { name: 'Открыть все рецепты' })).toBeTruthy(), W);
}

describe('вкладка «Рецепты»', () => {
  it('список: имя мира, станции, иконки ингредиентов с подсказкой', async () => {
    await openTab(makePlatform().platform);
    expect(document.querySelector('.recipes-world__name')?.textContent).toBeTruthy();
    expect(screen.getByRole('button', { name: /Кузнец/ })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /Кузнец/ }));
    const list = document.querySelector('.recipes-list')!;
    expect(list.querySelectorAll('.recipe-row').length).toBeGreaterThan(10);
    // подсказка предмета при наведении — та же, что у инвентаря
    const icon = list.querySelector('.recipe-row__inputs .recipe-icon')!;
    fireEvent.mouseEnter(icon.parentElement!);
    await waitFor(() => expect(document.querySelector('.itip-bubble')).toBeTruthy(), W);
  });

  it('«Открыть все» → Ctrl+Z возвращает → снова → «Сохранить» пишет персонажа и мир', async () => {
    const { platform, writeSave, writeSavePair } = makePlatform();
    await openTab(platform);
    expect(saveBtn().disabled).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Открыть все рецепты' }));
    let dlg = await screen.findByRole('dialog', {}, W);
    expect(within(dlg).getByText(/Отметок о рецептах: персонаж \+\d+, мир \+\d+/)).toBeTruthy();
    fireEvent.click(within(dlg).getByRole('button', { name: 'Открыть' }));
    await waitFor(() => expect(saveBtn().disabled).toBe(false), W);
    expect(screen.getByRole('button', { name: 'Открыть все рецепты' }).hasAttribute('disabled')).toBe(true);

    fireEvent.keyDown(document, { key: 'z', code: 'KeyZ', ctrlKey: true });
    await waitFor(() => expect(saveBtn().disabled).toBe(true), W);
    fireEvent.click(screen.getByRole('button', { name: 'Открыть все рецепты' }));
    fireEvent.click(within(await screen.findByRole('dialog', {}, W)).getByRole('button', { name: 'Открыть' }));
    await waitFor(() => expect(saveBtn().disabled).toBe(false), W);

    fireEvent.click(saveBtn());
    dlg = await screen.findByRole('dialog', {}, W);
    expect(within(dlg).getByText(/Рецепты: отметок у персонажа \+\d+, в мире \+\d+/)).toBeTruthy();
    expect(within(dlg).getByText(/Будет сохранён и файл мира: preview\/world0\.ksd/)).toBeTruthy();
    fireEvent.click(within(dlg).getByRole('button', { name: 'Сохранить' }));
    // персонаж и мир — одной записью
    await waitFor(() => expect(writeSavePair).toHaveBeenCalledTimes(1), W);
    expect(writeSave).not.toHaveBeenCalled();
    const [cFile, wFile] = writeSavePair.mock.calls[0];
    expect([cFile.path, wFile.path]).toEqual(['preview/character0.ksd', 'preview/world0.ksd']);

    // оба файла перечитываются, по ним закрытых рецептов нет
    const ch = await openCharacter(buildBytes(bytes, cFile.model), cat);
    expect(wFile.edits).toEqual([]);
    const w = await openWorld('w', buildBytes(worldBytes, wFile.model!));
    expect([ch.readOnly, w.readOnly]).toEqual([null, null]);
    const st = recipeStates(ch.knowledge, w.knowledge, { flame: flameLevelOf(ch.knowledge, cat), playerLevel: ch.character.level });
    expect(recipeData.recipes.filter((r) => st.get(r.id) === 'closed')).toHaveLength(0);
    await waitFor(() => expect(screen.getByText(/Сохранено \(персонаж и мир\)/)).toBeTruthy(), W);
    await waitFor(() => expect(saveBtn().disabled).toBe(true), W);
  });

  it('уровень Пламени: «+» и «−» у медальона, подпись «что изменится», «Сохранить» пишет ступени в персонажа', async () => {
    const { platform, writeSave, writeSavePair } = makePlatform();
    await openTab(platform);
    const was = flameLevelOf((await openCharacter(bytes, cat)).knowledge, cat);
    // число — не поле ввода: уровень меняется только кнопками − и +
    const input = screen.getByTestId('recipes-flame');
    expect(input.tagName).toBe('OUTPUT');
    expect(document.querySelector('.recipes-flame input')).toBeNull();
    expect(input.textContent).toBe(String(was));
    const up = was < 11;
    fireEvent.click(within(document.querySelector('.recipes-flame') as HTMLElement).getByRole('button', { name: up ? 'Увеличить' : 'Уменьшить' }));
    const now = up ? was + 1 : was - 1;
    await waitFor(() => expect(input.textContent).toBe(String(now)), W);
    expect(saveBtn().disabled).toBe(false);
    fireEvent.click(saveBtn());
    fireEvent.click(within(await screen.findByRole('dialog', {}, W)).getByRole('button', { name: 'Сохранить' }));
    await waitFor(() => expect(writeSave.mock.calls.length + writeSavePair.mock.calls.length).toBe(1), W);
    const model = writeSave.mock.calls.length ? writeSave.mock.calls[0][2] : writeSavePair.mock.calls[0][0].model;
    const ch = await openCharacter(buildBytes(bytes, model), cat);
    expect(flameLevelOf(ch.knowledge, cat)).toBe(now);
  });

  it('правка только персонажа — мир не пишется', async () => {
    const { platform, writeSave } = makePlatform();
    render(<App platform={platform} />);
    const input = await screen.findByLabelText('Уровень', {}, W) as HTMLInputElement;
    fireEvent.change(input, { target: { value: String(Number(input.value) === 50 ? 49 : 50) } });
    fireEvent.blur(input);
    await waitFor(() => expect(saveBtn().disabled).toBe(false), W);
    fireEvent.click(saveBtn());
    fireEvent.click(within(await screen.findByRole('dialog', {}, W)).getByRole('button', { name: 'Сохранить' }));
    await waitFor(() => expect(writeSave).toHaveBeenCalledTimes(1), W);
    expect(writeSave.mock.calls[0][0]).toBe('preview/character0.ksd');
  });

  it('без файла мира — предупреждение; рецепты открываются только в персонаже', async () => {
    await openTab(makePlatform(false).platform);
    expect(screen.getByText(/Файл мира не найден \(preview\/world0\.ksd\)/)).toBeTruthy();
  });

  it('«Сундуки»: правка имени мира пишется общей «Сохранить» вместе с персонажем', async () => {
    const { platform, writeSave, writeSavePair } = makePlatform();
    render(<App platform={platform} />);
    await waitFor(() => expect(screen.getByRole('tab', { name: 'Сундуки' })).toBeTruthy(), W);
    fireEvent.click(screen.getByRole('tab', { name: 'Сундуки' }));
    const name = await screen.findByLabelText('Новое имя мира', {}, W) as HTMLInputElement;
    expect(saveBtn().disabled).toBe(true);
    fireEvent.change(name, { target: { value: 'Тест' } });
    await waitFor(() => expect(saveBtn().disabled).toBe(false), W);
    // правки сундуков переживают переход на другую вкладку
    fireEvent.click(screen.getByRole('tab', { name: 'Рецепты' }));
    fireEvent.click(screen.getByRole('tab', { name: 'Сундуки' }));
    expect((screen.getByLabelText('Новое имя мира') as HTMLInputElement).value).toBe('Тест');
    fireEvent.click(saveBtn());
    const dlg = await screen.findByRole('dialog', {}, W);
    expect(within(dlg).getByText(/Имя мира: «.*» → «Тест»/)).toBeTruthy();
    fireEvent.click(within(dlg).getByRole('button', { name: 'Сохранить' }));
    await waitFor(() => expect(writeSavePair).toHaveBeenCalledTimes(1), W);
    expect(writeSave).not.toHaveBeenCalled();
    const [, wFile] = writeSavePair.mock.calls[0];
    expect(wFile.model).toBeNull();
    expect(wFile.edits).toEqual([{ kind: 'rename', name: 'Тест' }]);
    // мир перечитан, правок нет
    await waitFor(() => expect(saveBtn().disabled).toBe(true), W);
    await waitFor(() => expect((screen.getByLabelText('Новое имя мира') as HTMLInputElement).value).toBe('Тест'), W);
  });
});
