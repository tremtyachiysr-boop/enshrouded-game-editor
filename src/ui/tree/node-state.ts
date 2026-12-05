// Вид узла дерева и подпись ранга — чистые функции от состояния документа.
import type { Catalog } from '../../core/data/catalog';
import type { SkillNodeDef } from '../../core/data/types';
import { isSingleLevel } from '../../core/rules/skill-budget';
import type { EditorState } from '../state/document-store';
import { isVanitySlot } from '../character/item-view';

export { VANITY_SLOT_COUNT, isVanitySlot } from '../character/item-view';

export type NodeVisual = 'activated' | 'inreach' | 'outofreach' | 'root';

/** Виды всех узлов за один проход: купленные (ранг > 0) и Root считаются «своими», их соседи — inreach. */
export function nodeVisuals(state: EditorState, cat: Catalog): Map<number, NodeVisual> {
  const owned = new Set<number>();
  for (const n of cat.skillNodes.values()) if (n.type === 'Root') owned.add(n.id);
  for (const s of state.doc?.character.skills ?? []) if (s.rank > 0) owned.add(s.id);
  const out = new Map<number, NodeVisual>();
  for (const n of cat.skillNodes.values()) {
    if (n.type === 'Root') out.set(n.id, 'root');
    else if (owned.has(n.id)) out.set(n.id, 'activated');
    else out.set(n.id, n.links.some((l) => owned.has(l)) ? 'inreach' : 'outofreach');
  }
  return out;
}

export function nodeVisual(nodeId: number, state: EditorState, cat: Catalog): NodeVisual {
  return nodeVisuals(state, cat).get(nodeId) ?? 'outofreach';
}

/** Подпись ранга по узлу и его рангу: «r/max» для многоуровневых, пусто для одноуровневых и Root. */
export function rankLabelOf(n: SkillNodeDef, rank: number): string {
  if (n.type === 'Root' || isSingleLevel(n.maxLevel)) return '';
  return `${rank}/${Math.max(1, n.maxLevel)}`;
}

export function rankLabel(nodeId: number, state: EditorState, cat: Catalog): string {
  const n = cat.skillNodes.get(nodeId);
  if (!n) return '';
  return rankLabelOf(n, state.doc?.character.skills.find((s) => s.id === nodeId)?.rank ?? 0);
}

/** Бонус к рангам узлов от надетого снаряжения: nodeId -> сумма уровней (перки Perk_Skill_Level_*). */
export function equipmentBonus(state: EditorState, cat: Catalog): Map<number, number> {
  const out = new Map<number, number>();
  for (const e of state.doc?.character.equipment ?? []) {
    if (isVanitySlot(e.slot)) continue;
    for (const [nodeId, levels] of cat.itemSkillBonus.get(e.itemId) ?? []) out.set(nodeId, (out.get(nodeId) ?? 0) + levels);
  }
  return out;
}

/** Подпись с бонусом: «0/3+2» (многоуровневый) или «+1» (одноуровневый); без бонуса — обычная подпись. */
export function bonusLabel(base: string, bonus: number): string {
  return bonus > 0 ? `${base}+${bonus}` : base;
}
