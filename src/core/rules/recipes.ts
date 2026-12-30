// «Все рецепты»: состояние рецепта по знаниям игрока и мира, открытие (флаги знаний — в персонажа и в мир).
// Рецепты сами в сейве не хранятся: игра показывает рецепт, когда выполнено его условие (флаги знаний +
// уровень Пламени и т. п.). Данные и решатель условий — scripts/lib/recipe-data.ts.
import raw from '../../data/recipes.json';
import type { RecipeData, RecipeDef, RecipeStation } from '../data/types';
import { returnedEntries, type KnowledgeBlock } from '../save/knowledge-view';

export const recipeData = raw as unknown as RecipeData;

const P = 1; // флаг лежит в знаниях игрока
const W = 2; // флаг лежит в знаниях мира

export function stationOf(id: number): RecipeStation | undefined {
  return recipeData.stations.find((s) => s.id === id);
}

/**
 * open — условие по флагам выполнено (или игра уже видела рецепт) и внешние условия выполнены;
 * flame — флаги есть, но нужен уровень Пламени выше; past — уровень Пламени перерос ступень (игра показывает старшую);
 * closed — не хватает флагов.
 */
export type RecipeState = 'open' | 'flame' | 'past' | 'closed';

export type RecipeEnv = { flame: number; playerLevel: number };

const toMap = (k: KnowledgeBlock | null) => new Map((k?.entries ?? []).map((e) => [e.id, e.value]));

/** Состояние каждого рецепта; знания мира могут отсутствовать (мир не открыт). */
export function recipeStates(player: KnowledgeBlock, world: KnowledgeBlock | null, env: RecipeEnv, data: RecipeData = recipeData): Map<number, RecipeState> {
  const pm = toMap(player), wm = toMap(world);
  const flagOk = data.flags.map(([id, mask]) => (((pm.get(id) ?? 0) | (wm.get(id) ?? 0)) & mask) === mask);
  const out = new Map<number, RecipeState>();
  for (const r of data.recipes) {
    const seen = (pm.get(r.id) ?? 0) !== 0;
    if (!seen && !r.flags.every((i) => flagOk[i])) { out.set(r.id, 'closed'); continue; }
    if (r.flameMax !== undefined && env.flame > r.flameMax) out.set(r.id, 'past');
    else if ((r.flame ?? 0) > env.flame || (r.playerLevel ?? 0) > env.playerLevel) out.set(r.id, 'flame');
    else out.set(r.id, 'open');
  }
  return out;
}

/** Поднимает биты флагов в блоке; новые записи — в конец (как делает сама игра при первой встрече флага).
 *  `file` — знания в файле: ключ, который там был (и убран «Забыть»), возвращается всеми копиями из файла. */
function raise(k: KnowledgeBlock, want: Map<number, number>, file: KnowledgeBlock | null = null): { block: KnowledgeBlock; changed: number } {
  if (!want.size) return { block: k, changed: 0 };
  let changed = 0;
  const left = new Map(want);
  const entries = k.entries.map((e) => {
    const m = left.get(e.id);
    if (m === undefined) return e;
    left.delete(e.id);
    if ((e.value & m) === m) return e;
    changed++;
    return { id: e.id, value: (e.value | m) >>> 0 };
  });
  for (const [id, m] of left) { entries.push(...returnedEntries(file, id, (was) => (was | m) >>> 0)); changed++; }
  return changed ? { block: { ...k, entries }, changed } : { block: k, changed: 0 };
}

export type UnlockResult = {
  player: KnowledgeBlock;
  world: KnowledgeBlock | null;
  /** Сколько записей изменено/добавлено в знаниях игрока и мира. */
  playerChanged: number;
  worldChanged: number;
  /** Флаги, которые лежат только в знаниях мира, а мир не открыт: такие рецепты не откроются. */
  missingWorld: number;
};

/** Открывает рецепты: пишет их флаги в знания игрока и мира (туда, где флаг определён в игре; часто — в оба). */
export function unlockRecipes(
  recipes: RecipeDef[], player: KnowledgeBlock, world: KnowledgeBlock | null, data: RecipeData = recipeData,
  files: { player: KnowledgeBlock | null; world: KnowledgeBlock | null } = { player: null, world: null },
): UnlockResult {
  const wantP = new Map<number, number>(), wantW = new Map<number, number>();
  let missingWorld = 0;
  const used = new Set<number>();
  for (const r of recipes) for (const i of r.flags) used.add(i);
  for (const i of used) {
    const [id, mask, where] = data.flags[i];
    if (where & P) wantP.set(id, mask);
    if (where & W) { if (world) wantW.set(id, mask); else if (!(where & P)) missingWorld++; }
  }
  const p = raise(player, wantP, files.player);
  const w = world ? raise(world, wantW, files.world) : { block: null, changed: 0 };
  return { player: p.block, world: w.block, playerChanged: p.changed, worldChanged: w.changed, missingWorld };
}

export type ForgetResult = {
  player: KnowledgeBlock;
  world: KnowledgeBlock | null;
  /** Сколько записей убрано из знаний игрока и мира. */
  playerRemoved: number;
  worldRemoved: number;
};

/**
 * «Забыть все рецепты»: убирает из знаний отметки «рецепт видел» (id рецепта) и флаги «предмет найден»,
 * от которых зависят рецепты (только флаги-предметы каталога `itemIds`). Флаги сюжета и жителей не трогаются:
 * от них зависит прохождение. Остаются рецепты без условий (стартовые) и открытые прохождением; остальные
 * игра откроет снова, когда игрок снова найдёт предметы. Так сбрасывали рецепты 30.11 (проверено в игре).
 */
export function forgetRecipes(player: KnowledgeBlock, world: KnowledgeBlock | null, itemIds: ReadonlySet<number>, data: RecipeData = recipeData): ForgetResult {
  const seen = new Set(data.recipes.map((r) => r.id));
  const itemFlags = new Set(data.flags.filter(([id]) => itemIds.has(id)).map(([id]) => id));
  const drop = (k: KnowledgeBlock, ids: (id: number) => boolean) => {
    const entries = k.entries.filter((e) => !ids(e.id));
    return { block: entries.length === k.entries.length ? k : { ...k, entries }, removed: k.entries.length - entries.length };
  };
  const p = drop(player, (id) => seen.has(id) || itemFlags.has(id));
  const w = world ? drop(world, (id) => itemFlags.has(id)) : { block: null, removed: 0 };
  return { player: p.block, world: w.block, playerRemoved: p.removed, worldRemoved: w.removed };
}
