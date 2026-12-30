// @vitest-environment jsdom
// «Открыть файл» с файлом мира при несохранённых правках (находка проверки цепочек 30.12, исправлено в 1.5.6):
// окно «Правки в этом сейве будут потеряны» → «Продолжить без сохранения» — правки отброшены, персонаж
// перечитан с диска; следующая запись не уносит в файл то, от чего игрок отказался.
import { readFileSync } from 'node:fs';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../../src/ui/App';
import { loadCatalog } from '../../src/core/data/catalog';
import { bodyOf } from '../../src/core/save/model-access';
import { previewPlatform } from '../../src/platform/preview';
import type { Platform } from '../../src/platform/types';
import { initialState, reducer, type EditorState } from '../../src/ui/state/document-store';
import { nodeVisual } from '../../src/ui/tree/node-state';
import { openCharacter } from '../open-save';

const store = new Map<string, string>();
beforeEach(() => {
  store.clear();
  store.set('lang', 'ru');
  vi.stubGlobal('localStorage', { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v); } });
});
afterEach(cleanup);

const cat = loadCatalog();
const bytes = new Uint8Array(readFileSync('test/fixtures/preview-character.ksd'));
const world = new Uint8Array(readFileSync('test/fixtures/preview-world.ksd'));
let nodeId: number;
let fileLevel: number;

beforeAll(async () => {
  const doc = await openCharacter(bytes, cat);
  fileLevel = doc.character.level;
  const s: EditorState = reducer(initialState, { type: 'loaded', doc, slot: { path: 'x', source: 'local', slot: 0, name: '', level: 0, modified: 0 } }, cat);
  nodeId = [...cat.skillNodes.values()].find((n) => nodeVisual(n.id, s, cat) === 'inreach')!.id;
});

const saveBtn = () => screen.getByRole('button', { name: 'Сохранить' }) as HTMLButtonElement;

describe('выбор мира и отказ от правок', () => {
  it('уровень → «Открыть файл» (мир) → «Продолжить без сохранения»: правка отброшена, запись — только новой правки', async () => {
    const base = previewPlatform({ fixture: bytes, worldFixture: world, name: 'Тест', level: 9 });
    const writeSave = vi.fn(base.writeSave);
    const platform = { ...base, writeSave, pickFile: async () => 'preview/world0.ksd' } as Platform;
    const { container } = render(<App platform={platform} />);
    await waitFor(() => expect(container.querySelector(`[data-node-id="${nodeId}"]`)).toBeTruthy());

    // 1. правка уровня
    const target = fileLevel === 49 ? 48 : 49;
    const input = screen.getByLabelText('Уровень') as HTMLInputElement;
    fireEvent.change(input, { target: { value: String(target) } });
    fireEvent.blur(input);
    await waitFor(() => expect(saveBtn().disabled).toBe(false));

    // 2. «Сменить сейв» → «Открыть файл» → файл мира → «Продолжить без сохранения»
    fireEvent.click(screen.getByRole('button', { name: /^Сменить сейв/ }));
    fireEvent.click(await screen.findByRole('button', { name: 'Открыть файл' }));
    const ask = (await screen.findByText('Правки в этом сейве будут потеряны.')).closest('[role="dialog"]') as HTMLElement;
    fireEvent.click(within(ask).getByRole('button', { name: 'Продолжить без сохранения' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());

    // правка отброшена: на экране уровень из файла, «Сохранить» неактивна
    await waitFor(() => expect((screen.getByLabelText('Уровень') as HTMLInputElement).value).toBe(String(fileLevel)));
    expect(saveBtn().disabled).toBe(true);

    // 3. новая правка — другой уровень; окно «Сохранить» считает от уровня в файле, в файл уходит новая правка
    const next = [10, 11, 12].find((v) => v !== fileLevel && v !== target)!;
    const input2 = screen.getByLabelText('Уровень') as HTMLInputElement;
    fireEvent.change(input2, { target: { value: String(next) } });
    fireEvent.blur(input2);
    await waitFor(() => expect(saveBtn().disabled).toBe(false));
    fireEvent.click(saveBtn());
    const dlg = (await screen.findByText(/Перед записью текущий файл/)).closest('[role="dialog"]') as HTMLElement;
    const lines = [...dlg.querySelectorAll('li')].map((li) => li.textContent ?? '');
    expect(lines).toContain(`Уровень: ${fileLevel} → ${next}`);
    fireEvent.click(within(dlg).getByRole('button', { name: 'Сохранить' }));
    await waitFor(() => expect(writeSave).toHaveBeenCalledTimes(1));
    expect(bodyOf(writeSave.mock.calls[0][2], 'player_character', 'character')!.level).toBe(next);
  });

  it('уровень → «Отмена» в окне выбора мира: правка остаётся', async () => {
    const base = previewPlatform({ fixture: bytes, worldFixture: world, name: 'Тест', level: 9 });
    const platform = { ...base, pickFile: async () => 'preview/world0.ksd' } as Platform;
    render(<App platform={platform} />);
    const input = await screen.findByLabelText('Уровень') as HTMLInputElement;
    const target = fileLevel === 49 ? 48 : 49;
    fireEvent.change(input, { target: { value: String(target) } });
    fireEvent.blur(input);
    await waitFor(() => expect(saveBtn().disabled).toBe(false));
    fireEvent.click(screen.getByRole('button', { name: /^Сменить сейв/ }));
    fireEvent.click(await screen.findByRole('button', { name: 'Открыть файл' }));
    const ask = (await screen.findByText('Правки в этом сейве будут потеряны.')).closest('[role="dialog"]') as HTMLElement;
    fireEvent.click(within(ask).getByRole('button', { name: 'Отмена' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect((screen.getByLabelText('Уровень') as HTMLInputElement).value).toBe(String(target));
    expect(saveBtn().disabled).toBe(false);
  });
});
