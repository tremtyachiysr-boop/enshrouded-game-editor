// Правила очков навыков: заработано, потрачено, проверка дерева, сброс до законного состояния.
import type { Catalog } from '../data/catalog';
import type { CharacterData, SkillEntry } from '../save/character-view';
import { knowledgeValue, type KnowledgeBlock } from '../save/knowledge-view';

export type TreeIssue =
  | { kind: 'over-budget'; over: number }
  | { kind: 'disconnected'; nodeId: number }
  | { kind: 'bad-rank'; nodeId: number; rank: number } // ранг не целый или отрицательный
  | { kind: 'rank-too-high'; nodeId: number; rank: number; max: number }
  | { kind: 'unknown-node'; nodeId: number }
  | { kind: 'zero-rank-single'; nodeId: number } // одноуровневый узел с рангом 0: игра сбрасывает всё дерево
  | { kind: 'duplicate'; nodeId: number } // id повторяется
  | { kind: 'too-many'; count: number }; // больше 256 записей

/** В игре UnlockedSkillNodes — не более 256 слотов. */
export const MAX_SKILL_ENTRIES = 256;

/** Одноуровневый ли узел (ранг 1 или записи нет вообще). */
export function isSingleLevel(maxLevel: number): boolean {
  return maxRank(maxLevel) === 1;
}

/** Заработано: 2 за каждый уровень после первого, Корни по 1, Колодцы по 3 (флаг засчитан при value != 0). */
export function earnedPoints(level: number, k: KnowledgeBlock, cat: Catalog) {
  const fromLevel = 2 * Math.max(0, level - 1);
  let roots = 0;
  let wells = 0;
  for (const f of cat.knowledge.skillPointFlags) {
    if (knowledgeValue(k, f.id) === 0) continue;
    if (f.points === 1) roots += 1;
    else wells += 3;
  }
  return { fromLevel, roots, wells, total: fromLevel + roots + wells };
}

/** Максимальный ранг узла: max(1, maxLevel) (в данных maxLevel бывает 0 или 3). */
function maxRank(maxLevel: number): number {
  return Math.max(1, maxLevel);
}

/** Потрачено: Σ cost × rank. Записи с rank 0 дают 0; неизвестные узлы не считаются. */
export function spentPoints(skills: SkillEntry[], cat: Catalog): number {
  let sum = 0;
  for (const s of skills) {
    const n = cat.skillNodes.get(s.id);
    if (n && s.rank > 0) sum += n.cost * s.rank;
  }
  return sum;
}

/**
 * Связность. Связи в выгрузке помечены односторонними, но 9 узлов иначе
 * недостижимы, поэтому направление не учитывается.
 * Оракул — песочница: узлы Root в сейве отсутствуют (там ранг не хранится), значит Root
 * считается «купленным» всегда и служит источником обхода (достижимость от любого Root).
 * Возвращает множество id узлов, достижимых от Root через купленные узлы.
 */
function reachable(skills: SkillEntry[], cat: Catalog): Set<number> {
  const bought = new Set<number>();
  for (const s of skills) if (s.rank > 0) bought.add(s.id);
  const seen = new Set<number>();
  const queue: number[] = [];
  for (const n of cat.skillNodes.values()) {
    if (n.type === 'Root') { seen.add(n.id); queue.push(n.id); }
  }
  while (queue.length) {
    const id = queue.pop()!;
    for (const next of cat.skillNodes.get(id)!.links) {
      if (seen.has(next) || !bought.has(next) || !cat.skillNodes.has(next)) continue;
      seen.add(next);
      queue.push(next);
    }
  }
  return seen;
}

export function validateTree(skills: SkillEntry[], earned: number, cat: Catalog): TreeIssue[] {
  const issues: TreeIssue[] = [];
  if (skills.length > MAX_SKILL_ENTRIES) issues.push({ kind: 'too-many', count: skills.length });
  const seenIds = new Set<number>();
  for (const s of skills) {
    if (seenIds.has(s.id)) issues.push({ kind: 'duplicate', nodeId: s.id });
    seenIds.add(s.id);
  }
  const over = spentPoints(skills, cat) - earned;
  if (over > 0) issues.push({ kind: 'over-budget', over });
  const reach = reachable(skills, cat);
  for (const s of skills) {
    const n = cat.skillNodes.get(s.id);
    if (!n) { issues.push({ kind: 'unknown-node', nodeId: s.id }); continue; }
    const max = maxRank(n.maxLevel);
    if (!Number.isInteger(s.rank) || s.rank < 0) { issues.push({ kind: 'bad-rank', nodeId: s.id, rank: s.rank }); continue; }
    if (s.rank === 0 && n.type !== 'Root' && isSingleLevel(n.maxLevel)) issues.push({ kind: 'zero-rank-single', nodeId: s.id });
    if (s.rank > max) issues.push({ kind: 'rank-too-high', nodeId: s.id, rank: s.rank, max });
    if (s.rank > 0 && n.type !== 'Root' && !reach.has(s.id)) issues.push({ kind: 'disconnected', nodeId: s.id });
  }
  return issues;
}

/** Дерево, каким оно было в файле при открытии: навыки и заработанные очки. */
export type TreeBaseline = { skills: SkillEntry[]; earned: number };

/**
 * Замечания, которых не было при открытии файла. Дерево из игры может «не сходиться» по обычным
 * правилам (моды дают больше очков или бесплатные навыки) — такое дерево игра уже приняла, и
 * запись оно не запрещает. Запрещает только то, что стало хуже: перерасход вырос, записей стало
 * больше прежнего сверх предела, у узла появилось замечание, которого не было.
 */
export function newTreeIssues(skills: SkillEntry[], earned: number, base: TreeBaseline, cat: Catalog): TreeIssue[] {
  const now = validateTree(skills, earned, cat);
  if (!now.length) return now;
  const was = validateTree(base.skills, base.earned, cat);
  let wasOver = 0;
  let wasCount = 0;
  // замечание узла прощается, только если и запись узла (ранг) осталась прежней
  const key = (i: TreeIssue & { nodeId: number }, list: SkillEntry[]) =>
    `${JSON.stringify(i)}|${list.filter((s) => s.id === i.nodeId).map((s) => s.rank).join(',')}`;
  const wasNodes = new Set<string>();
  for (const i of was) {
    if (i.kind === 'over-budget') wasOver = i.over;
    else if (i.kind === 'too-many') wasCount = i.count;
    else wasNodes.add(key(i, base.skills));
  }
  return now.filter((i) => {
    if (i.kind === 'over-budget') return i.over > wasOver;
    if (i.kind === 'too-many') return i.count > wasCount;
    return !wasNodes.has(key(i, skills));
  });
}

/** Можно ли поднять ранг: узел известен, не Root, ранг ниже максимума, хватает очков, узел связан с деревом. */
export function canIncrease(skills: SkillEntry[], nodeId: number, earned: number, cat: Catalog): boolean {
  const n = cat.skillNodes.get(nodeId);
  if (!n || n.type === 'Root') return false;
  const rank = skills.find((s) => s.id === nodeId)?.rank ?? 0;
  if (rank >= maxRank(n.maxLevel)) return false;
  if (spentPoints(skills, cat) + n.cost > earned) return false;
  if (rank > 0) return true; // уже куплен и связан (или связность — отдельная проблема)
  // Новый узел должен касаться Root или купленного узла, достижимого от Root.
  const reach = reachable(skills, cat);
  return n.links.some((l) => reach.has(l));
}

/** Можно ли снять ранг: он > 0 и после снятия остальные купленные узлы остаются связными. */
export function canDecrease(skills: SkillEntry[], nodeId: number, cat: Catalog): boolean {
  const n = cat.skillNodes.get(nodeId);
  const entry = skills.find((s) => s.id === nodeId);
  if (!n || n.type === 'Root' || !entry || entry.rank <= 0) return false;
  if (entry.rank > 1) return true; // узел остаётся купленным
  const before = new Set(validateTree(skills, Infinity, cat).filter((i) => i.kind === 'disconnected').map((i) => (i as { nodeId: number }).nodeId));
  const after = validateTree(
    skills.map((s) => (s.id === nodeId ? { ...s, rank: 0 } : s)), Infinity, cat,
  ).filter((i) => i.kind === 'disconnected');
  return after.every((i) => before.has((i as { nodeId: number }).nodeId));
}

/** Снимает один ранг: у одноуровневого узла запись удаляется, у многоуровневого ранг падает (запись остаётся). */
function lowerOne(skills: SkillEntry[], id: number, cat: Catalog): SkillEntry[] {
  const n = cat.skillNodes.get(id);
  if (n && isSingleLevel(n.maxLevel)) return skills.filter((s) => s.id !== id);
  return skills.map((s) => (s.id === id ? { ...s, rank: s.rank - 1 } : s));
}

/**
 * Приводит дерево к законному: пока потрачено > заработано, снимает по одному рангу с «листа» —
 * купленного не-Root узла, чьё снятие не разрывает связность (canDecrease). Порядок выбора
 * детерминирован: из листьев берётся тот, у кого больше cost; при равенстве — больший id.
 * Одноуровневый узел при снятии теряет запись (ранг 0 для него недопустим), многоуровневый
 * остаётся с меньшим рангом; порядок остальных записей не меняется. Root не трогаются. Если листьев нет (дерево уже разорвано),
 * снимается узел по тому же порядку среди всех купленных.
 */
export function resetToLegal(skills: SkillEntry[], earned: number, cat: Catalog): SkillEntry[] {
  let cur = skills.map((s) => ({ ...s }));
  // ранг выше максимума приводим к максимуму (rank хранится как u8)
  for (const s of cur) {
    const n = cat.skillNodes.get(s.id);
    if (n && s.rank > maxRank(n.maxLevel)) s.rank = maxRank(n.maxLevel);
  }
  // записи rank 0 у одноуровневых узлов недопустимы — удаляем
  cur = cur.filter((s) => {
    const n = cat.skillNodes.get(s.id);
    return !(n && n.type !== 'Root' && s.rank === 0 && isSingleLevel(n.maxLevel));
  });
  const order = (a: SkillEntry, b: SkillEntry) =>
    cat.skillNodes.get(b.id)!.cost - cat.skillNodes.get(a.id)!.cost || b.id - a.id;
  while (spentPoints(cur, cat) > earned) {
    const bought = cur.filter((s) => s.rank > 0 && cat.skillNodes.get(s.id)?.type !== 'Root' && cat.skillNodes.has(s.id));
    if (!bought.length) break;
    const leaves = bought.filter((s) => canDecrease(cur, s.id, cat)).sort(order);
    const pick = (leaves.length ? leaves : bought.sort(order))[0];
    cur = lowerOne(cur, pick.id, cat);
  }
  // после снятия рангов могли остаться оторванные узлы (если дерево было разорвано)
  const reach = reachable(cur, cat);
  const out: SkillEntry[] = [];
  for (const s of cur) {
    const n = cat.skillNodes.get(s.id);
    if (n && n.type !== 'Root' && s.rank > 0 && !reach.has(s.id)) {
      if (!isSingleLevel(n.maxLevel)) out.push({ ...s, rank: 0 }); // одноуровневый — запись удаляется
    } else out.push(s);
  }
  return out;
}

/**
 * Возврат всех очков (как сброс в игре): одноуровневые записи (не Root) удаляются,
 * многоуровневым rank = 0, порядок остальных сохраняется. Root и неизвестные узлы не трогаются.
 */
export function refundAll(skills: SkillEntry[], cat: Catalog): SkillEntry[] {
  const out: SkillEntry[] = [];
  for (const s of skills) {
    const n = cat.skillNodes.get(s.id);
    if (!n || n.type === 'Root') out.push({ ...s });
    else if (!isSingleLevel(n.maxLevel)) out.push({ ...s, rank: 0 });
  }
  return out;
}

/** Смена уровня: опыт на уровне обнуляется. */
export function setLevel(c: CharacterData, level: number): CharacterData {
  return { ...c, level, xp: 0 };
}
