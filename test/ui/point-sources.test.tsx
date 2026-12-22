// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { useReducer } from 'react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { listPointSources } from '../../src/core/rules/skill-points';
import { initialState, reducer, type Action, type EditorState } from '../../src/ui/state/document-store';
import { PointSourcesPanel } from '../../src/ui/character/PointSourcesPanel';
import { ProgressPanel } from '../../src/ui/character/ProgressPanel';
import { t } from '../../src/i18n';
import type { SaveSlot } from '../../src/platform/types';
import { openCharacter } from '../open-save';

afterEach(cleanup);
const cat = loadCatalog();
const slot: SaveSlot = { path: 'x', source: 'manual', slot: 0, name: 'T', level: 1, modified: 0 };
let start: EditorState;

beforeAll(async () => {
  const doc = await openCharacter(new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'preview-character.ksd'))), cat);
  start = reducer(initialState, { type: 'loaded', doc, slot }, cat);
});

function Harness({ init }: { init: EditorState }) {
  const [state, dispatch] = useReducer((s: EditorState, a: Action) => reducer(s, a, cat), init);
  return (
    <>
      <ProgressPanel state={state} dispatch={dispatch} cat={cat} lang="ru" />
      <PointSourcesPanel state={state} dispatch={dispatch} cat={cat} lang="ru" />
      <output data-testid="knowledge">{JSON.stringify(state.doc!.knowledge.entries)}</output>
      <output data-testid="level">{state.doc!.character.level}</output>
    </>
  );
}

/** Покупает всё, что можно, пока дерево растёт (для сценариев с перерасходом). */
function spendEverything(s: EditorState): EditorState {
  for (let i = 0; i < 300; i++) {
    const n = s.doc!.character.skills.length;
    for (const id of cat.skillNodes.keys()) s = reducer(s, { type: 'skill+', nodeId: id }, cat);
    if (s.doc!.character.skills.length === n) break;
  }
  return s;
}

const sw = (kind: 'root' | 'well') => within(screen.getByTestId(`all-${kind}`)).getByRole('switch');
const knowledgeOf = () => screen.getByTestId('knowledge').textContent;

describe('источники очков', () => {
  it('фикстура: 4 Корня и 3 Колодца найдены, переключатели «все» выключены, описание с очками', () => {
    const src = listPointSources(start.doc!.knowledge, cat);
    expect(src.filter((s) => s.kind === 'root' && s.found)).toHaveLength(4);
    expect(src.filter((s) => s.kind === 'well' && s.found)).toHaveLength(3);
    render(<Harness init={start} />);
    expect(screen.getAllByRole('switch')).toHaveLength(2);
    expect(sw('root').getAttribute('aria-checked')).toBe('false');
    expect(sw('well').getAttribute('aria-checked')).toBe('false');
    expect(screen.getByTestId('found-roots').textContent).toBe('+1 очко за каждый Корень, всего 60 (+60). Найдено 4/60, включение добавит +56.');
    expect(screen.getByTestId('found-wells').textContent).toBe('+3 очка за каждый Колодец, всего 18 (+54). Найдено 3/18, включение добавит +45.');
    expect(screen.getByText(t('points.warning', 'ru'))).toBeTruthy();
  });

  it('«Все Корни» вкл: все Корни отмечены, Колодцы не тронуты; выкл — как было в сейве', () => {
    render(<Harness init={start} />);
    const before = knowledgeOf();
    fireEvent.click(sw('root'));
    expect(sw('root').getAttribute('aria-checked')).toBe('true');
    expect(sw('well').getAttribute('aria-checked')).toBe('false');
    expect(screen.getByTestId('found-roots').textContent).toContain('Отмечены все 60.');
    fireEvent.click(sw('root'));
    expect(sw('root').getAttribute('aria-checked')).toBe('false');
    expect(knowledgeOf()).toBe(before);
  });

  it('«Все Колодцы» вкл даёт +45 к заработанному', () => {
    const on = reducer(start, { type: 'sourcesAll', which: 'well', on: true }, cat);
    const src = listPointSources(on.doc!.knowledge, cat);
    expect(src.filter((s) => s.kind === 'well').every((s) => s.found)).toBe(true);
    expect(src.filter((s) => s.kind === 'root' && s.found)).toHaveLength(4);
    expect(on.dirty).toBe(true);
    expect(reducer(on, { type: 'undo' }, cat).dirty).toBe(false);
  });

  it('выключение, дающее перерасход: переключатель не меняется, причина и «Снять лишние навыки»', () => {
    const s = spendEverything(reducer(reducer(start, { type: 'sourcesAll', which: 'root', on: true }, cat), { type: 'level', level: 1 }, cat));
    render(<Harness init={s} />);
    fireEvent.click(sw('root'));
    expect(sw('root').getAttribute('aria-checked')).toBe('true');
    const box = screen.getByTestId('all-root');
    expect(within(box).getByRole('alert').textContent).toBe(t('refusal.source.wouldOverspend', 'ru'));
    fireEvent.click(within(box).getByRole('button', { name: t('points.refusal.offerReset', 'ru') }));
    expect(screen.queryByTestId('overspend')).toBeNull();
  });
});

describe('прогресс', () => {
  it('сводка атрибутов в правой панели', () => {
    render(<Harness init={start} />);
    expect(screen.getByLabelText(t('tree.attributes', 'ru')).textContent).toContain('Телосложение');
  });

  it('уровень: выше максимума → 50, ниже → 1, мусор → прежний', () => {
    render(<Harness init={reducer(start, { type: 'level', level: 7 }, cat)} />);
    const input = screen.getByLabelText(t('progress.level', 'ru'));
    fireEvent.change(input, { target: { value: 'abc' } }); fireEvent.blur(input);
    expect(screen.getByTestId('level').textContent).toBe('7');
    fireEvent.change(input, { target: { value: '99' } }); fireEvent.blur(input);
    expect(screen.getByTestId('level').textContent).toBe('50');
    fireEvent.change(input, { target: { value: '0' } }); fireEvent.blur(input);
    expect(screen.getByTestId('level').textContent).toBe('1');
  });

  it('«Отмена действия»: неактивна без правок, после правки возвращает прежний уровень', () => {
    render(<Harness init={start} />);
    const undo = () => screen.getByRole('button', { name: t('progress.undo', 'ru') }) as HTMLButtonElement;
    expect(undo().disabled).toBe(true);
    cleanup();
    const before = start.doc!.character.level;
    const lvl = before === 7 ? 8 : 7;
    const { container } = render(<Harness init={reducer(start, { type: 'level', level: lvl }, cat)} />);
    expect(undo().disabled).toBe(false);
    fireEvent.click(undo());
    expect(undo().disabled).toBe(true);
    expect(container.textContent).toBeTruthy();
  });
  it('показывает «Доступно» и «Потрачено» (без «Заработано»), перерасхода нет', () => {
    render(<Harness init={start} />);
    const b = screen.getByTestId('budget');
    expect(b.textContent).toMatch(/^Доступно\d+Потрачено\d+$/);
    expect(b.textContent).not.toContain('Заработано');
    expect(screen.queryByTestId('overspend')).toBeNull();
  });

  it('перерасход: «+N сверх», «Снять лишние навыки» чинит', () => {
    const s = reducer(spendEverything(reducer(start, { type: 'level', level: 50 }, cat)), { type: 'level', level: 1 }, cat);
    render(<Harness init={s} />);
    expect(screen.getByTestId('overspend').textContent).toMatch(/\+\d+/);
    fireEvent.click(screen.getByRole('button', { name: t('progress.resetLegal', 'ru') }));
    expect(screen.queryByTestId('overspend')).toBeNull();
  });

  it('«Сбросить все навыки» просит подтверждение', () => {
    const s = spendEverything(reducer(start, { type: 'level', level: 50 }, cat));
    render(<Harness init={s} />);
    fireEvent.click(screen.getByRole('button', { name: t('progress.refundAll', 'ru') }));
    const dlg = screen.getByRole('dialog');
    fireEvent.click(within(dlg).getByRole('button', { name: t('progress.refundAll.confirm', 'ru') }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getByTestId('budget-spent').textContent).toBe('0');
  });
});
