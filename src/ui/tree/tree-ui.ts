// Чистые помощники отрисовки дерева: цвета и размеры из конфига игры, подписи классов, атрибуты.
import type { Catalog } from '../../core/data/catalog';
import type { SkillNodeDef, SkillTreeUi, UiAlignment, UiColor, UiNodeKind } from '../../core/data/types';
import uiRaw from '../../data/skilltree-ui.json';
import type { EditorState } from '../state/document-store';
import type { NodeVisual } from './node-state';

export const treeUi = uiRaw as unknown as SkillTreeUi;
/** Центр кольца в игровых координатах (середина кольца Root). */
export const CENTER = 4000;

export const nodeKind = (type: SkillNodeDef['type']): UiNodeKind =>
  type === 'Root' ? 'root' : type === 'Attribute' ? 'attribute' : type === 'PassiveSkill' ? 'passive' : 'active';

export const alignmentOf = (n: SkillNodeDef): UiAlignment => {
  const a = n.classAlignment.toLowerCase();
  return a === 'mage' || a === 'warrior' || a === 'ranger' ? a : 'neutral';
};

/** Цвет в формате CSS; intensity > 1 осветляет канал (с ограничением до 255). */
export function cssColor(c: UiColor, withAlpha = true): string {
  const k = (v: number) => Math.min(255, Math.round(v * Math.max(1, c.intensity)));
  return `rgba(${k(c.r)}, ${k(c.g)}, ${k(c.b)}, ${withAlpha ? +(c.a / 255).toFixed(3) : 1})`;
}

/** Ключ цвета для SVG-фильтра окраски. */
export const colorKey = (c: UiColor) => `c${c.r}_${c.g}_${c.b}_${c.a}_${c.intensity.toFixed(2)}`;

/** Центр подписи класса: направление и расстояние от центра кольца (угол по часовой от «вправо», y вниз). */
export function hintPosition(h: { degrees: number; distance: number }): { x: number; y: number } {
  const r = (h.degrees * Math.PI) / 180;
  return { x: CENTER + Math.cos(r) * h.distance, y: CENTER + Math.sin(r) * h.distance };
}

/** Какой конфиг связи брать: оба конца куплены — active; один куплен, другой в досягаемости — candidate; иначе inactive. */
export function linkKind(a: NodeVisual, b: NodeVisual): 'active' | 'candidate' | 'inactive' {
  const lit = (v: NodeVisual) => v === 'activated' || v === 'root';
  if (lit(a) && lit(b)) return 'active';
  if ((lit(a) && b === 'inreach') || (lit(b) && a === 'inreach')) return 'candidate';
  return 'inactive';
}

/** Итоги атрибутов: база + число купленных узлов-атрибутов с этим GUID. */
export function attributeTotals(state: EditorState, cat: Catalog): { guid: string; nameKey: number; value: number }[] {
  const owned = new Map<string, number>();
  for (const s of state.doc?.character.skills ?? []) {
    if (s.rank <= 0) continue;
    const g = cat.skillNodes.get(s.id)?.attribute;
    if (g) owned.set(g, (owned.get(g) ?? 0) + 1);
  }
  return treeUi.attributes.map((a) => ({ ...a, value: treeUi.baseAttribute + (owned.get(a.guid) ?? 0) }));
}

/** Угол узла от центра кольца в градусах [0, 360): по часовой от «вправо», y вниз — как degrees у подписей. */
export const angleOf = (p: { x: number; y: number }): number =>
  ((Math.atan2(p.y - CENTER, p.x - CENTER) * 180) / Math.PI + 360) % 360;

/** Разность углов в (-180, 180]. */
const delta = (a: number, b: number) => ((a - b + 540) % 360) - 180;

export type ClassGroup = 'warrior' | 'mage' | 'ranger';
/** Главный атрибут группы: Сила / Интеллект / Ловкость (GUID узлов-атрибутов игры). */
export const GROUP_ATTRIBUTE: Record<ClassGroup, string> = {
  warrior: '64810163-59a0-4b55-82b9-5bb6290b22d7',
  mage: '2609852d-a281-4176-804e-b2dc4b8eb8e8',
  ranger: '4be83310-d59c-4f6d-89dd-1e61e033db86',
};
export type ClassSector = { labelKey: number; group: ClassGroup; degrees: number; from: number; to: number };
export type GroupArc = { group: ClassGroup; from: number; to: number; mid: number };

/**
 * Раскладка кольца классов по данным игры.
 * Сектор класса — от середины до середины между соседними подписями (classHints из FbUiBundle menu.skilltree).
 * Группа класса — преобладающий classAlignment узлов дерева (SkillTreeResource), попавших в его сектор.
 * Соседние классы одной группы сливаются в одну дугу: Сила (warrior), Интеллект (mage), Ловкость (ranger).
 */
export function classRing(nodes: SkillNodeDef[]): { classes: ClassSector[]; groups: GroupArc[] } {
  const hints = [...treeUi.classHints].sort((a, b) => a.degrees - b.degrees);
  const classes = hints.map((h, i) => {
    const prev = hints[(i - 1 + hints.length) % hints.length]!;
    const next = hints[(i + 1) % hints.length]!;
    const from = h.degrees - ((h.degrees - prev.degrees + 360) % 360) / 2;
    const to = h.degrees + ((next.degrees - h.degrees + 360) % 360) / 2;
    const votes = new Map<ClassGroup, number>();
    for (const n of nodes) {
      const a = alignmentOf(n);
      if (a === 'neutral') continue;
      const d = delta(angleOf(n), h.degrees);
      if (d >= from - h.degrees && d < to - h.degrees) votes.set(a, (votes.get(a) ?? 0) + 1);
    }
    const group = [...votes].sort((x, y) => y[1] - x[1])[0]?.[0] ?? 'warrior';
    return { labelKey: h.labelKey, group, degrees: h.degrees, from, to };
  });
  // Сливаем подряд идущие классы одной группы, начиная с границы смены группы
  const start = classes.findIndex((c, i) => c.group !== classes[(i - 1 + classes.length) % classes.length]!.group);
  const ordered = start < 0 ? classes : [...classes.slice(start), ...classes.slice(0, start)];
  const groups: GroupArc[] = [];
  for (const c of ordered) {
    const last = groups[groups.length - 1];
    if (last && last.group === c.group) last.to = last.from + ((c.to - last.from + 360) % 360 || 360);
    else groups.push({ group: c.group, from: c.from, to: c.to, mid: 0 });
  }
  for (const g of groups) g.mid = (g.from + g.to) / 2;
  return { classes, groups };
}
