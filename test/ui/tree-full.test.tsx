// @vitest-environment jsdom
// Дерево навыков «на всё окно»: кнопка в углу дерева разворачивает и сворачивает, Esc сворачивает,
// но пока открыто окно — Esc закрывает сначала его.
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { useReducer } from 'react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { type CharacterDocument } from '../../src/core/save/document';
import { t } from '../../src/i18n';
import { CharacterTab } from '../../src/ui/character/CharacterTab';
import { initialState, reducer, type Action, type EditorState } from '../../src/ui/state/document-store';
import type { SaveSlot } from '../../src/platform/types';
import { openCharacter } from '../open-save';

afterEach(cleanup);
const cat = loadCatalog();
const slot: SaveSlot = { path: 'x', source: 'manual', slot: 0, name: 'T', level: 1, modified: 0 };
let doc: CharacterDocument;

beforeAll(async () => {
  doc = await openCharacter(new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'preview-character.ksd'))), cat);
});

function Harness() {
  const [state, dispatch] = useReducer((s: EditorState, a: Action) => reducer(s, a, cat), reducer(initialState, { type: 'loaded', doc, slot }, cat));
  return <CharacterTab state={state} dispatch={dispatch} cat={cat} lang="ru" />;
}

const full = () => document.querySelector('.char-tab')!.classList.contains('char-tab--tree-full');
const esc = () => fireEvent.keyDown(document, { key: 'Escape' });

describe('дерево навыков на всё окно', () => {
  it('кнопка разворачивает, та же кнопка (подсказка «Свернуть») сворачивает', () => {
    render(<Harness />);
    expect(full()).toBe(false);
    fireEvent.click(screen.getByRole('button', { name: t('tree.full.open', 'ru') }));
    expect(full()).toBe(true);
    const btn = screen.getByRole('button', { name: t('tree.full.close', 'ru') });
    expect(btn.closest('.char-tab__tree')).not.toBeNull();
    fireEvent.click(btn);
    expect(full()).toBe(false);
  });

  it('Esc сворачивает; без развёртывания ничего не делает', () => {
    render(<Harness />);
    esc();
    expect(full()).toBe(false);
    fireEvent.click(screen.getByRole('button', { name: t('tree.full.open', 'ru') }));
    esc();
    expect(full()).toBe(false);
  });

  it('при открытом окне Esc закрывает окно, а дерево остаётся развёрнутым', () => {
    render(<Harness />);
    fireEvent.click(screen.getByRole('button', { name: t('tree.full.open', 'ru') }));
    fireEvent.click(document.querySelector('[data-cell="equipment:5"]') as HTMLElement);
    expect(screen.queryByRole('dialog')).not.toBeNull();
    esc();
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(full()).toBe(true);
    esc();
    expect(full()).toBe(false);
  });
});
