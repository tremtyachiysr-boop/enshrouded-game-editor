import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { initialState, reducer, type EditorState } from '../../src/ui/state/document-store';
import { CENTER, alignmentOf, attributeTotals, cssColor, hintPosition, linkKind, nodeKind, treeUi } from '../../src/ui/tree/tree-ui';
import manifest from '../../src/assets/manifest.json';
import type { SaveSlot } from '../../src/platform/types';
import { openCharacter } from '../open-save';

const cat = loadCatalog();
const slot: SaveSlot = { path: 'x', source: 'manual', slot: 0, name: 'T', level: 1, modified: 0 };
let state: EditorState;
beforeAll(async () => {
  const doc = await openCharacter(new Uint8Array(readFileSync(join(__dirname, '..', 'fixtures', 'preview-character.ksd'))), cat);
  state = reducer(initialState, { type: 'loaded', doc, slot }, cat);
});

describe('конфиг дерева из игры', () => {
  it('номинальные ширины узлов: root 160, attribute 50, passive 90, active 155', () => {
    expect(['root', 'attribute', 'passive', 'active'].map((k) => treeUi.nodes[k as keyof typeof treeUi.nodes].width)).toEqual([160, 50, 90, 155]);
    expect(treeUi.iconScale).toBe(0.75);
  });
  it('все текстуры конфига есть в манифесте ассетов', () => {
    const names = new Set<string | null>([treeUi.ring.texture, ...treeUi.bgLayers.map((l) => l.texture)]);
    for (const n of Object.values(treeUi.nodes)) Object.values(n.textures).forEach((t) => names.add(t));
    for (const l of Object.values(treeUi.links)) { names.add(l.core.texture); names.add(l.glow.texture); }
    names.delete(null);
    for (const n of names) expect((manifest.ui as Record<string, string>)[n!], String(n)).toBeTruthy();
  });
  it('цвет u32 ABGR: активное свечение связи — розово-малиновое', () => {
    const t = treeUi.links.active.glow.tint;
    expect([t.r, t.g, t.b]).toEqual([145, 29, 78]);
    expect(cssColor({ r: 10, g: 20, b: 30, a: 255, intensity: 1 })).toBe('rgba(10, 20, 30, 1)');
  });
  it('12 подписей классов с текстом RU и EN', () => {
    expect(treeUi.classHints).toHaveLength(12);
    for (const h of treeUi.classHints) {
      expect(cat.text(h.labelKey, 'ru')).toBeTruthy();
      expect(cat.text(h.labelKey, 'en')).toBeTruthy();
    }
  });
  it('подписи стоят у узлов своего класса: по зелёным/синим/красным секторам', () => {
    const group = ['ranger', 'ranger', 'ranger', 'ranger', 'mage', 'mage', 'mage', 'mage', 'warrior', 'warrior', 'warrior', 'warrior'];
    treeUi.classHints.forEach((h, i) => {
      const p = hintPosition(h);
      const ang = ((Math.atan2(p.y - CENTER, p.x - CENTER) * 180) / Math.PI + 360) % 360;
      const near = [...cat.skillNodes.values()].filter((n) => {
        if (n.type === 'Root') return false;
        const a = ((Math.atan2(n.y - CENTER, n.x - CENTER) * 180) / Math.PI + 360) % 360;
        const d = Math.abs(a - ang);
        return Math.min(d, 360 - d) <= 15;
      });
      const mine = near.filter((n) => alignmentOf(n) === group[i]).length;
      expect(mine / near.length, cat.text(h.labelKey, 'ru')).toBeGreaterThan(0.7);
    });
  });
});

describe('помощники', () => {
  it('тип узла и вид связи', () => {
    expect(nodeKind('PassiveSkill')).toBe('passive');
    expect(linkKind('activated', 'root')).toBe('active');
    expect(linkKind('activated', 'inreach')).toBe('candidate');
    expect(linkKind('inreach', 'outofreach')).toBe('inactive');
  });
  it('итоги атрибутов фикстуры = база 5 + купленные узлы', () => {
    const totals = attributeTotals(state, cat).map((a) => [cat.text(a.nameKey, 'ru'), a.value]);
    expect(totals.map((x) => x[0])).toEqual(['Телосложение', 'Дух', 'Стойкость', 'Сила', 'Ловкость', 'Интеллект']);
    expect(totals).toEqual([['Телосложение', 6], ['Дух', 5], ['Стойкость', 5], ['Сила', 6], ['Ловкость', 6], ['Интеллект', 6]]);
  });
});
