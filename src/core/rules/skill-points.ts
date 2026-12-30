// Источники очков навыков: 78 флагов player_knowledge (60 Корней Мглы по 1 очку, 18 Колодцев по 3).
// Чистые функции: блок знаний не мутируется, всегда возвращается новый.
import type { Catalog } from '../data/catalog';
import type { PointFlagDef } from '../data/types';
import { knowledgeValue, returnedEntries, type KnowledgeBlock } from '../save/knowledge-view';
import type { SkillEntry } from '../save/character-view';
import { earnedPoints, spentPoints } from './skill-budget';

export type PointSource = {
  id: number;
  kind: 'root' | 'well';
  points: 1 | 3;
  region: number | null;
  found: boolean;
};

export type GrantPlan = {
  /** id флагов, которые нужно выставить. */
  ids: number[];
  /** Сколько очков они дадут (n, либо максимум ≤ n, если ровно n набрать нельзя). */
  added: number;
  /** Достижения, которые сработают (dbgName). */
  achievements: string[];
};

const isFound = (k: KnowledgeBlock, id: number) => knowledgeValue(k, id) !== 0;

/** Все источники очков с отметкой «найден» (флаг выставлен, value != 0). */
export function listPointSources(k: KnowledgeBlock, cat: Catalog): PointSource[] {
  return cat.knowledge.skillPointFlags.map((f) => ({
    id: f.id, kind: f.kind, points: f.points, region: f.region, found: isFound(k, f.id),
  }));
}

/**
 * Включает/выключает флаг: on — дописывает (id, 1) в конец (или поднимает 0 до 1 на месте), off — удаляет запись.
 * `file` — знания файла: флаг, который в файле был найден, возвращается с прежним значением (выкл → вкл — как было).
 * Место записи в списке не важно: при записи записи файла встают на свои места (`inFileOrder`).
 */
export function setPointSource(k: KnowledgeBlock, id: number, on: boolean, cat: Catalog, file: KnowledgeBlock | null = null): KnowledgeBlock {
  if (!cat.knowledge.skillPointFlags.some((f) => f.id === id)) throw new Error(`Неизвестный источник очков: ${id}`);
  const copy = k.entries.map((e) => ({ ...e }));
  if (on) {
    if (isFound(k, id)) return { ...k, entries: copy };
    const value = (file && knowledgeValue(file, id)) || 1;
    if (copy.some((e) => e.id === id)) {
      return { ...k, entries: copy.map((e) => (e.id === id ? { id, value } : e)) };
    }
    // ключ был в файле несколько раз (мод) — возвращаются все копии с прежними значениями
    return { ...k, entries: [...copy, ...returnedEntries(file, id, (was) => was || value)] };
  }
  return { ...k, entries: copy.filter((e) => e.id !== id) };
}

/** Достижения (регионы и «первый Колодец»), которые стали выполненными между before и after. */
export function achievementsTriggered(before: KnowledgeBlock, after: KnowledgeBlock, cat: Catalog): string[] {
  const out: string[] = [];
  for (const r of cat.knowledge.regions) {
    const was = r.requiredFlags.every((id) => isFound(before, id));
    const now = r.requiredFlags.every((id) => isFound(after, id));
    if (!was && now) out.push(r.achievementId);
  }
  for (const f of cat.knowledge.skillPointFlags) {
    if (f.achievement && !isFound(before, f.id) && isFound(after, f.id)) out.push(f.achievement);
  }
  return out;
}

/** Можно ли снять источник, не уйдя заработанным ниже потраченного. */
export function canRemoveSource(k: KnowledgeBlock, skills: SkillEntry[], id: number, level: number, cat: Catalog): boolean {
  const after = setPointSource(k, id, false, cat);
  return earnedPoints(level, after, cat).total >= spentPoints(skills, cat);
}

type Cost = [completed: number, penalty: number, flags: number];
const cmp = (a: Cost, b: Cost) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2];
const add = (a: Cost, b: Cost): Cost => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];

type Option = { points: number; cost: Cost; ids: number[] };

/**
 * Подбирает не найденные флаги на ровно n очков (если нельзя — максимум ≤ n).
 * Приоритет: меньше завершённых регионов (достижений), не трогать флаг «первого Колодца»
 * при отсутствии у игрока Колодцев, затем меньше флагов (Колодцы раньше Корней).
 * Группы — регионы 1..7 и «без региона»; внутри группы перебираются варианты (корни, колодцы).
 */
export function planGrant(k: KnowledgeBlock, n: number, cat: Catalog): GrantPlan {
  const flags = cat.knowledge.skillPointFlags;
  const hasWell = flags.some((f) => f.kind === 'well' && isFound(k, f.id));
  const groups = new Map<number | null, PointFlagDef[]>();
  for (const f of flags) {
    if (!groups.has(f.region)) groups.set(f.region, []);
    groups.get(f.region)!.push(f);
  }
  const regionDone = (r: number) => cat.knowledge.regions.find((x) => x.id === r)!.requiredFlags.every((id) => isFound(k, id));

  const optionsPer: Option[][] = [];
  for (const [region, fl] of groups) {
    const missing = fl.filter((f) => !isFound(k, f.id));
    const roots = missing.filter((f) => f.kind === 'root');
    // «первый Колодец» в конец: сначала берём остальные Колодцы
    const wells = missing.filter((f) => f.kind === 'well').sort((a, b) => Number(!!a.achievement) - Number(!!b.achievement));
    const opts: Option[] = [];
    for (let r = 0; r <= roots.length; r++) {
      for (let w = 0; w <= wells.length; w++) {
        const chosen = [...roots.slice(0, r), ...wells.slice(0, w)];
        const completes = region !== null && missing.length > 0 && chosen.length === missing.length && !regionDone(region);
        const penalty = !hasWell && chosen.some((f) => f.achievement) ? 1 : 0;
        opts.push({ points: r + 3 * w, cost: [completes ? 1 : 0, penalty, chosen.length], ids: chosen.map((f) => f.id) });
      }
    }
    optionsPer.push(opts);
  }

  // DP по очкам: best[p] = лучший набор ровно на p очков
  type State = { cost: Cost; ids: number[] };
  const limit = Math.max(0, Math.floor(n));
  let best: (State | undefined)[] = new Array(limit + 1).fill(undefined);
  best[0] = { cost: [0, 0, 0], ids: [] };
  for (const opts of optionsPer) {
    const next: (State | undefined)[] = new Array(limit + 1).fill(undefined);
    for (let p = 0; p <= limit; p++) {
      const s = best[p];
      if (!s) continue;
      for (const o of opts) {
        const q = p + o.points;
        if (q > limit) continue;
        const cost = add(s.cost, o.cost);
        const cur = next[q];
        if (!cur || cmp(cost, cur.cost) < 0) next[q] = { cost, ids: [...s.ids, ...o.ids] };
      }
    }
    best = next;
  }
  let target = limit;
  while (target > 0 && !best[target]) target--;
  const pick = best[target]!;
  let after = k;
  for (const id of pick.ids) after = setPointSource(after, id, true, cat);
  return { ids: pick.ids, added: target, achievements: achievementsTriggered(k, after, cat) };
}
