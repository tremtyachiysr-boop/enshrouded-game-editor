// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { useReducer } from 'react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import type { LoadoutSet } from '../../src/core/rules/skill-loadout';
import { initialState, reducer, type Action, type EditorState } from '../../src/ui/state/document-store';
import { LoadoutsMenu } from '../../src/ui/character/LoadoutsMenu';
import { loadoutText } from '../../src/ui/character/loadout-text';
import type { LoadoutsApi, SaveSlot } from '../../src/platform/types';
import { openCharacter } from '../open-save';

afterEach(cleanup);
const cat = loadCatalog();
const x = loadoutText('ru');
const slot: SaveSlot = { path: 'x', source: 'manual', slot: 0, name: 'T', level: 1, modified: 0 };
let start: EditorState;

beforeAll(async () => {
  const doc = await openCharacter(new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'preview-character.ksd'))), cat);
  start = reducer(initialState, { type: 'loaded', doc, slot }, cat);
});

function memoryApi(initial: LoadoutSet[] = []): LoadoutsApi & { sets: LoadoutSet[] } {
  const api = {
    sets: initial,
    load: async () => ({ sets: api.sets, repaired: false }),
    save: async (s: LoadoutSet[]) => { api.sets = s; },
    importFile: async () => null,
    exportFile: async () => false,
  };
  return api;
}

function Harness({ api, init = start }: { api: LoadoutsApi; init?: EditorState }) {
  const [state, dispatch] = useReducer((s: EditorState, a: Action) => reducer(s, a, cat), init);
  return (
    <>
      <LoadoutsMenu state={state} dispatch={dispatch} cat={cat} lang="ru" api={api} />
      <output data-testid="skills">{JSON.stringify(state.doc!.character.skills)}</output>
      <output data-testid="history">{state.history.length}</output>
    </>
  );
}

const pickMenu = (label: string) => {
  fireEvent.click(screen.getByRole('button', { name: x.button }));
  fireEvent.click(screen.getByRole('menuitem', { name: label }));
};

describe('кнопка «Наборы навыков»', () => {
  it('квадратная кнопка открывает выпадающий список со всеми действиями', () => {
    render(<Harness api={memoryApi()} />);
    fireEvent.click(screen.getByRole('button', { name: x.button }));
    const names = screen.getAllByRole('menuitem').map((i) => i.textContent);
    expect(names).toEqual([x.save, x.load, x.manage, x.toFile, x.fromFile]);
  });

  it('сохранить дерево как набор: набор попадает в библиотеку, слова без техники', async () => {
    const api = memoryApi();
    render(<Harness api={api} />);
    pickMenu(x.save);
    fireEvent.change(screen.getByRole('textbox'), { target: { value: 'Маг огня' } });
    fireEvent.click(screen.getByRole('button', { name: x.saveConfirm }));
    await waitFor(() => expect(api.sets.length).toBe(1));
    expect(api.sets[0].name).toBe('Маг огня');
    expect(api.sets[0].nodes.length).toBeGreaterThan(0);
    expect(api.sets[0].nodes.every((n) => n.rank > 0)).toBe(true);
  });

  it('загрузка: окно очков «Нужно/Есть», один шаг отмены', async () => {
    const api = memoryApi();
    render(<Harness api={api} />);
    pickMenu(x.save);
    fireEvent.change(screen.getByRole('textbox'), { target: { value: 'Мой' } });
    fireEvent.click(screen.getByRole('button', { name: x.saveConfirm }));
    await waitFor(() => expect(api.sets.length).toBe(1));
    fireEvent.click(screen.getByRole('button', { name: x.ok }));
    pickMenu(x.load);
    fireEvent.click(screen.getByRole('button', { name: x.loadRow }));
    expect(screen.getByText(/Нужно очков: \d+ · Есть: \d+/)).toBeTruthy();
    expect(screen.getByRole('dialog').textContent).not.toMatch(/байт|запис[ьи]\b|json|формат|\bid\b/i);
    const before = screen.getByTestId('skills').textContent;
    fireEvent.click(screen.getAllByRole('button', { name: x.loadRow }).at(-1)!);
    expect(screen.getByTestId('skills').textContent).toBe(before); // тот же набор — без изменений
    expect(screen.getByTestId('history').textContent).toBe('0');
  });

  it('нехватка очков: загрузить можно, сказано честно', async () => {
    const api = memoryApi();
    const expensive: LoadoutSet = { name: 'Дорогой', game: 0, nodes: [] };
    // набор из собственного дерева, но у персонажа 1 уровень без Корней
    const doc = start.doc!;
    const poor = reducer(initialState, { type: 'loaded', slot, doc: { ...doc, knowledge: { ...doc.knowledge, entries: [] }, character: { ...doc.character, level: 1, skills: [] } } }, cat);
    const { fromSkills } = await import('../../src/core/rules/skill-loadout');
    expensive.nodes = fromSkills(doc.character.skills, cat);
    api.sets = [expensive];
    render(<Harness api={api} init={poor} />);
    await waitFor(() => expect(api.sets.length).toBe(1));
    pickMenu(x.load);
    fireEvent.click(screen.getByRole('button', { name: x.loadRow }));
    expect(screen.getByRole('alert').textContent).toMatch(/Не хватает очков: \d+/);
    fireEvent.click(screen.getAllByRole('button', { name: x.loadRow }).at(-1)!);
    expect(JSON.parse(screen.getByTestId('skills').textContent!).length).toBe(expensive.nodes.length);
    expect(screen.getByTestId('history').textContent).toBe('1');
  });

  async function saveAs(name: string) {
    pickMenu(x.save);
    fireEvent.change(screen.getByRole('textbox'), { target: { value: name } });
    fireEvent.click(screen.getByRole('button', { name: x.saveConfirm }));
  }

  it('названия без учёта регистра и лишних пробелов: «маг  огня» — тот же набор, что «Маг огня»', async () => {
    const api = memoryApi();
    render(<Harness api={api} />);
    await saveAs('Маг огня');
    await waitFor(() => expect(api.sets.length).toBe(1));
    fireEvent.click(screen.getByRole('button', { name: x.ok }));
    await saveAs('маг  огня');
    expect(await screen.findByText(x.exists)).toBeTruthy();
  });

  it('из файла с занятым названием: переименовать (с проверкой повтора), заменить или отмена', async () => {
    const api = memoryApi();
    render(<Harness api={api} />);
    await saveAs('Маг');
    await waitFor(() => expect(api.sets.length).toBe(1));
    fireEvent.click(screen.getByRole('button', { name: x.ok }));
    api.importFile = async () => ({ ...api.sets[0]!, name: 'МАГ' });
    pickMenu(x.fromFile);
    expect(await screen.findByText(x.existsImport)).toBeTruthy();
    const field = screen.getByRole('textbox');
    fireEvent.change(field, { target: { value: 'маг' } });
    expect(screen.getByText(x.nameTaken)).toBeTruthy();
    expect((screen.getByRole('button', { name: x.rename }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(field, { target: { value: 'Маг 2' } });
    fireEvent.click(screen.getByRole('button', { name: x.rename }));
    await waitFor(() => expect(api.sets.map((s) => s.name)).toEqual(['Маг', 'Маг 2']));
    fireEvent.click(screen.getByRole('button', { name: x.ok }));
    pickMenu(x.fromFile);
    await screen.findByText(x.existsImport);
    fireEvent.click(screen.getByRole('button', { name: x.replace }));
    await waitFor(() => expect(api.sets.map((s) => s.name)).toEqual(['МАГ', 'Маг 2']));
    fireEvent.click(screen.getByRole('button', { name: x.ok }));
    pickMenu(x.fromFile);
    await screen.findByText(x.existsImport);
    fireEvent.click(screen.getByRole('button', { name: x.cancel }));
    expect(screen.queryByText(x.existsImport)).toBeNull();
    expect(api.sets).toHaveLength(2);
  });

  it('удаление просит подтверждения', async () => {
    const api = memoryApi([{ name: 'Старый', game: 0, nodes: [{ id: 1, rank: 1 }] }]);
    render(<Harness api={api} />);
    await waitFor(() => expect(api.sets.length).toBe(1));
    pickMenu(x.manage);
    fireEvent.click(screen.getByRole('button', { name: x.remove }));
    expect(screen.getByText(/Вернуть его будет нельзя/)).toBeTruthy();
    fireEvent.click(screen.getAllByRole('button', { name: x.delete }).at(-1)!);
    await waitFor(() => expect(api.sets.length).toBe(0));
  });
});
