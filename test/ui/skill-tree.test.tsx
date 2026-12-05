// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { useReducer } from 'react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { initialState, reducer, type Action, type EditorState } from '../../src/ui/state/document-store';
import { SkillTree, renderStats } from '../../src/ui/tree/SkillTree';
import { equipmentBonus, nodeVisual } from '../../src/ui/tree/node-state';
import { t } from '../../src/i18n';
import type { SaveSlot } from '../../src/platform/types';
import { openCharacter } from '../open-save';

afterEach(cleanup);
const cat = loadCatalog();
const slot: SaveSlot = { path: 'x', source: 'manual', slot: 0, name: 'T', level: 1, modified: 0 };
let start: EditorState;
let fixture: EditorState; // нетронутый сейв: уровень как в файле

beforeAll(async () => {
  const doc = await openCharacter(new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'preview-character.ksd'))), cat);
  // уровень 50: очков хватает, чтобы отказ «нет связи» не заслонялся «нет очков»
  fixture = reducer(initialState, { type: 'loaded', doc, slot }, cat);
  start = [{ type: 'loaded', doc, slot }, { type: 'level', level: 50 }].reduce((s, a) => reducer(s, a as Action, cat), initialState);
});

function Harness({ init }: { init: EditorState }) {
  const [state, dispatch] = useReducer((s: EditorState, a: Action) => reducer(s, a, cat), init);
  return (
    <>
      <SkillTree state={state} dispatch={dispatch} cat={cat} lang="ru" />
      <output data-testid="skills">{JSON.stringify(state.doc!.character.skills)}</output>
    </>
  );
}

const nodeEl = (c: HTMLElement, id: number) => c.querySelector(`[data-node-id="${id}"]`) as Element;

describe('дерево навыков', () => {
  it('ЛКМ по узлу без связи: отказ показан подсказкой, дерево не меняется', () => {
    const { container } = render(<Harness init={start} />);
    const before = screen.getByTestId('skills').textContent;
    const far = [...cat.skillNodes.values()].find((n) => nodeVisual(n.id, start, cat) === 'outofreach')!;
    fireEvent.click(nodeEl(container, far.id));
    expect(screen.getByText(t('tree.refuse.not-connected', 'ru'))).toBeTruthy();
    expect(screen.getByTestId('skills').textContent).toBe(before);
  });

  it('ЛКМ по узлу в досягаемости покупает, ПКМ снимает', () => {
    const { container } = render(<Harness init={start} />);
    const before = screen.getByTestId('skills').textContent;
    const near = [...cat.skillNodes.values()].find((n) => nodeVisual(n.id, start, cat) === 'inreach' && n.maxLevel === 0 && n.cost === 1)!;
    fireEvent.click(nodeEl(container, near.id));
    expect(screen.getByTestId('skills').textContent).not.toBe(before);
    expect(screen.queryByRole('tooltip')).toBeNull();
    fireEvent.contextMenu(nodeEl(container, near.id));
    expect(screen.getByTestId('skills').textContent).toBe(before);
  });

  it('ПКМ по некупленному: отказ no-rank', () => {
    const { container } = render(<Harness init={start} />);
    const far = [...cat.skillNodes.values()].find((n) => nodeVisual(n.id, start, cat) === 'outofreach')!;
    fireEvent.contextMenu(nodeEl(container, far.id));
    expect(screen.getByText(t('tree.refuse.no-rank', 'ru'))).toBeTruthy();
  });

  it('наведение показывает название узла', () => {
    const { container } = render(<Harness init={start} />);
    const n = [...cat.skillNodes.values()].find((x) => x.type === 'Attribute')!;
    fireEvent.mouseEnter(nodeEl(container, n.id));
    expect(screen.getByRole('tooltip').textContent).toContain(cat.text(n.nameKey, 'ru'));
  });

  it('панорама и масштаб не перерисовывают узлы', () => {
    const { container } = render(<Harness init={start} />);
    const g = container.querySelector('svg > g')!;
    const before = renderStats.node;
    const transform = g.getAttribute('transform');
    fireEvent.wheel(container.querySelector('.tree')!, { deltaY: -300 });
    fireEvent.mouseDown(container.querySelector('.tree')!, { button: 0, clientX: 10, clientY: 10 });
    fireEvent.mouseMove(window, { clientX: 80, clientY: 60 });
    fireEvent.mouseUp(window);
    expect(container.querySelector('svg > g')!.getAttribute('transform')).not.toBe(transform);
    expect(renderStats.node).toBe(before);
  });

  it('клавиатура: Enter покупает, Shift+Enter снимает', () => {
    const { container } = render(<Harness init={start} />);
    const before = screen.getByTestId('skills').textContent;
    const near = [...cat.skillNodes.values()].find((n) => nodeVisual(n.id, start, cat) === 'inreach' && n.maxLevel === 0 && n.cost === 1)!;
    const el = nodeEl(container, near.id);
    expect(el.getAttribute('tabindex')).toBe('0');
    fireEvent.keyDown(el, { key: 'Enter' });
    expect(screen.getByTestId('skills').textContent).not.toBe(before);
    fireEvent.keyDown(el, { key: 'Enter', shiftKey: true });
    expect(screen.getByTestId('skills').textContent).toBe(before);
  });

  it('контекстное меню браузера отключено на всей области дерева', () => {
    const { container } = render(<Harness init={start} />);
    const ok = fireEvent.contextMenu(container.querySelector('.tree')!);
    expect(ok).toBe(false); // preventDefault вызван
  });

  it('на дереве нет плашки очков (они в «Прогрессе») и нет итогов атрибутов', () => {
    const { container } = render(<Harness init={fixture} />);
    expect(screen.queryByTestId('tree-points')).toBeNull();
    expect(container.querySelector('.tree__attrs')).toBeNull();
  });

  it('бонусы снаряжения не считают слоты внешнего вида (0–4)', () => {
    const b = equipmentBonus(fixture, cat);
    expect(b.get(4071143870)).toBe(1);
    expect(b.get(2571965916)).toBe(2);
    expect(b.get(3653629718)).toBe(2); // грудь T7 (слот 6) + кольцо здоровья (слот 10)
    expect(b.get(1173687821)).toBe(2); // слоты 5 и 8 (в слоте 0 — внешний вид, не считается)
    expect(b.has(4261093250)).toBe(false); // перк только у внешнего вида (слот 2)
  });

  it('кольцо классов: 12 подписей по дуге, 3 дуги; шрифт на экране не меньше 13 px при любом масштабе', () => {
    const { container } = render(<Harness init={start} />);
    expect(container.querySelectorAll('.tree__ring-label textPath')).toHaveLength(12);
    expect(container.querySelectorAll('.tree__ring-arc')).toHaveLength(3);
    const px = () => Number(container.querySelector('.tree__ring-label')!.getAttribute('data-px'));
    for (let i = 0; i < 20; i++) fireEvent.wheel(container.querySelector('.tree')!, { deltaY: 300 }); // отдаляем до предела
    expect(px()).toBeGreaterThanOrEqual(13);
    for (let i = 0; i < 20; i++) fireEvent.wheel(container.querySelector('.tree')!, { deltaY: -300 }); // приближаем до предела
    expect(px()).toBeLessThanOrEqual(20);
  });

  it('наведение на подпись класса подсвечивает его сектор', () => {
    const { container } = render(<Harness init={start} />);
    expect(container.querySelector('.tree__sector--hot')).toBeNull();
    fireEvent.mouseEnter(container.querySelector('.tree__ring-class')!);
    expect(container.querySelectorAll('.tree__sector--hot')).toHaveLength(1);
    fireEvent.mouseLeave(container.querySelector('.tree__ring-class')!);
    expect(container.querySelector('.tree__sector--hot')).toBeNull();
  });
});
