// Список изменений для диалога сохранения: чистая функция поверх снимков хранилища.
import type { Catalog } from '../../core/data/catalog';
import { achievementsTriggered } from '../../core/rules/skill-points';
import { changedCells } from '../../core/save/inventory-edit';
import { knowledgeValue, sameKnowledge, type KnowledgeBlock } from '../../core/save/knowledge-view';
import { recipeData } from '../../core/rules/recipes';
import { flameLevelOf } from '../../core/rules/character-stats';
import { t, type Lang } from '../../i18n';
import type { Snapshot } from '../state/document-store';
import { achievementLabel } from '../character/GrantDialog';

const MAX_NODE_LINES = 12;

/** Сколько флагов рецептов изменено/добавлено между двумя блоками знаний. */
function recipeFlagChanges(a: KnowledgeBlock | null, b: KnowledgeBlock | null): number {
  if (!a || !b || a === b) return 0;
  const am = new Map(a.entries.map((e) => [e.id, e.value]));
  const bm = new Map(b.entries.map((e) => [e.id, e.value]));
  let n = 0;
  for (const [id] of recipeData.flags) if ((am.get(id) ?? 0) !== (bm.get(id) ?? 0)) n++;
  return n;
}

export type SaveDiff = { items: string[]; hasFlagChanges: boolean; achievements: number };

export function describeChanges(base: Snapshot, cur: Snapshot, cat: Catalog, lang: Lang, worldPath?: string): SaveDiff {
  const items: string[] = [];
  if (base.level !== cur.level) items.push(t('save.diff.level', lang, { from: base.level, to: cur.level }));
  // Пламя: игра берёт уровень из мира; без мира (или уровень мира не прочитан) — по ступеням персонажа
  const flame = base.worldFlame !== null && cur.worldFlame !== null && base.worldFlame !== cur.worldFlame
    ? [base.worldFlame, cur.worldFlame] : [flameLevelOf(base.knowledge, cat), flameLevelOf(cur.knowledge, cat)];
  if (flame[0] !== flame[1]) items.push(t('save.diff.flame', lang, { from: flame[0], to: flame[1] }));

  const rank = (list: Snapshot['skills']) => new Map(list.map((e) => [e.id, e.rank]));
  const a = rank(base.skills);
  const b = rank(cur.skills);
  let add = 0, rem = 0;
  const lines: string[] = [];
  for (const id of new Set([...a.keys(), ...b.keys()])) {
    const from = a.get(id) ?? 0;
    const to = b.get(id) ?? 0;
    if (from === to) continue;
    if (to > from) add++; else rem++;
    const def = cat.skillNodes.get(id);
    lines.push(t('save.diff.node', lang, { name: (def && cat.text(def.nameKey, lang)) || `#${id}`, from, to }));
  }
  if (add || rem) {
    items.push(t('save.diff.nodes', lang, { add, rem }));
    items.push(...lines.slice(0, MAX_NODE_LINES));
    if (lines.length > MAX_NODE_LINES) items.push(t('save.diff.more', lang, { n: lines.length - MAX_NODE_LINES }));
  }

  const cells = changedCells(base, cur);
  if (cells) items.push(t('save.diff.inventory', lang, { n: cells }));

  let fAdd = 0, fRem = 0;
  for (const f of cat.knowledge.skillPointFlags) {
    const was = knowledgeValue(base.knowledge, f.id) !== 0;
    const now = knowledgeValue(cur.knowledge, f.id) !== 0;
    if (!was && now) fAdd++;
    if (was && !now) fRem++;
  }
  const hasFlagChanges = fAdd + fRem > 0;
  if (hasFlagChanges) items.push(t('save.diff.flags', lang, { add: fAdd, rem: fRem }));

  if (!base.fogOpen && cur.fogOpen) items.push(t('save.diff.fog', lang));

  const rp = recipeFlagChanges(base.knowledge, cur.knowledge);
  const rw = recipeFlagChanges(base.worldKnowledge, cur.worldKnowledge);
  if (rp || rw) items.push(t('save.diff.recipes', lang, { p: rp, w: rw }));

  const ach = achievementsTriggered(base.knowledge, cur.knowledge, cat);
  if (ach.length) {
    items.push(t('points.dialog.achievements', lang));
    for (const x of ach) items.push(achievementLabel(x, cat, lang));
  }
  if (hasFlagChanges) items.push(t('points.warning', lang));
  if (worldPath && worldDirty(base, cur)) items.push(t('save.diff.world', lang, { path: worldPath }));
  items.push(t('save.backupNote', lang));
  return { items, hasFlagChanges, achievements: ach.length };
}

/** Знания мира изменены — при записи сохраняется и файл мира. */
export const worldKnowledgeDirty = (base: Snapshot, cur: Snapshot): boolean =>
  !!cur.worldKnowledge && !sameKnowledge(cur.worldKnowledge, base.worldKnowledge);
/** Уровень Пламени мира изменён. */
export const worldFlameDirty = (base: Snapshot, cur: Snapshot): boolean => cur.worldFlame !== null && cur.worldFlame !== base.worldFlame;
/** Мир изменён (знания или уровень Пламени) — при записи сохраняется и файл мира. */
export const worldDirty = (base: Snapshot, cur: Snapshot): boolean => worldKnowledgeDirty(base, cur) || worldFlameDirty(base, cur);
