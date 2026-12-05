import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { initialState, reducer, type EditorState } from '../../src/ui/state/document-store';
import { nodeVisual, rankLabel } from '../../src/ui/tree/node-state';
import type { SaveSlot } from '../../src/platform/types';
import { openCharacter } from '../open-save';

const cat = loadCatalog();
const slot: SaveSlot = { path: 'x', source: 'manual', slot: 0, name: 'T', level: 1, modified: 0 };
let state: EditorState;

beforeAll(async () => {
  const doc = await openCharacter(new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'preview-character.ksd'))), cat);
  state = reducer(initialState, { type: 'loaded', doc, slot }, cat);
});

const bought = () => state.doc!.character.skills.find((s) => s.rank > 0 && cat.skillNodes.get(s.id)!.type !== 'Root')!.id;

describe('вид узла', () => {
  it('купленный — activated', () => {
    expect(nodeVisual(bought(), state, cat)).toBe('activated');
  });
  it('Root — root', () => {
    const root = [...cat.skillNodes.values()].find((n) => n.type === 'Root')!;
    expect(nodeVisual(root.id, state, cat)).toBe('root');
  });
  it('некупленный сосед купленного — inreach, далёкий — outofreach', () => {
    const owned = new Set(state.doc!.character.skills.filter((s) => s.rank > 0).map((s) => s.id));
    const nodes = [...cat.skillNodes.values()].filter((n) => n.type !== 'Root' && !owned.has(n.id));
    const isRoot = (id: number) => cat.skillNodes.get(id)!.type === 'Root';
    const reach = nodes.find((n) => n.links.some((l) => owned.has(l) || isRoot(l)))!;
    const far = nodes.find((n) => !n.links.some((l) => owned.has(l) || isRoot(l)))!;
    expect(nodeVisual(reach.id, state, cat)).toBe('inreach');
    expect(nodeVisual(far.id, state, cat)).toBe('outofreach');
  });
});

describe('метка ранга', () => {
  it('«Власть над воздухом» — 3/3', () => {
    const id = [...cat.skillNodes.values()].find((n) => cat.text(n.nameKey, 'ru') === 'Власть над воздухом')!.id;
    expect(rankLabel(id, state, cat)).toBe('3/3');
  });
  it('одноуровневый — пусто', () => {
    const single = [...cat.skillNodes.values()].find((n) => n.maxLevel === 0 && n.type === 'Attribute')!;
    expect(rankLabel(single.id, state, cat)).toBe('');
  });
  it('многоуровневый некупленный — 0/3', () => {
    const owned = new Set(state.doc!.character.skills.map((s) => s.id));
    const multi = [...cat.skillNodes.values()].find((n) => n.maxLevel === 3 && !owned.has(n.id))!;
    expect(rankLabel(multi.id, state, cat)).toBe('0/3');
  });
});

describe('бонус от снаряжения', () => {
  it('надетые предметы дают бонус к рангам, подпись «база+бонус»', async () => {
    const { equipmentBonus, bonusLabel } = await import('../../src/ui/tree/node-state');
    const bonus = equipmentBonus(state, cat);
    for (const id of bonus.keys()) expect(cat.skillNodes.has(id)).toBe(true);
    // сумма бонусов = сумме перков надетых предметов (слоты внешнего вида 0-4 не считаются)
    const expected = state.doc!.character.equipment.filter((e) => e.slot >= 5).reduce(
      (sum, e) => sum + (cat.itemSkillBonus.get(e.itemId) ?? []).reduce((a, [, l]) => a + l, 0), 0);
    expect([...bonus.values()].reduce((a, b) => a + b, 0)).toBe(expected);
    expect(bonusLabel('0/3', 2)).toBe('0/3+2');
    expect(bonusLabel('', 1)).toBe('+1');
    expect(bonusLabel('1/3', 0)).toBe('1/3');
  });
  it('в каталоге есть бонусы предметов (Perk_Skill_Level_*)', () => {
    expect(cat.itemSkillBonus.size).toBe(732);
  });
});
