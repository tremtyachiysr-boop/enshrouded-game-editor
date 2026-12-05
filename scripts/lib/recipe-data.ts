// Рецепты для вкладки «Рецепты» (src/data/recipes.json): результат, ингредиенты, станция и флаги знаний,
// которые нужно поднять, чтобы игра показала рецепт.
//
// Условие видимости рецепта — дерево запросов GameKnowledgeQueryResourceDb (AND/OR, инверсия, листья-флаги,
// ссылки на runtimeQueries: уровень Пламени, число алтарей, уровень игрока, NPC, инвентарь).
// Решатель: AND — все ветки, OR — самая «дешёвая» (меньше флагов, без внешних условий), инверсия — по де Моргану.
// Служебные рецепты (станции ignoreInJournalUi: улучшения сундуков, пережарка, уровни Пламени, алтарь) не берём.
import type { DumpSource } from './dump-source';
import type { RecipeData, RecipeDef, RecipeInput, RecipeStation } from '../../src/core/data/types';

const first = (src: DumpSource, folder: string): any => src.all(folder)[Symbol.iterator]().next().value;

/** Предметы событий (Лунный Новый год, Хэллоуин, годовщина, общее задание): рецепт есть, но в обычной игре — только через событие. */
const EVENT_RE = /chineseNewYear|halloween|anniversar|communityQuest|xmas|christmas|twitch/i;
/** Ручной крафт (workshopId 0): своей записи в реестре станций нет. */
/** Иконка — маленький заплечный мешок (Backpack_T0): ремесло прямо из инвентаря. */
const HAND = { ru: 'Ремесло в инвентаре', en: 'Inventory crafting', item: 531058391 };

type Need = { flame: number; flameMax: number; altars: number; altarLevel: number; playerLevel: number; npc: boolean; inventory: boolean };
type Sol = { ok: boolean; flags: Map<number, number>; need: Need; events: boolean; cost: number; odd: string[] };
const noNeed = (): Need => ({ flame: 0, flameMax: 99, altars: 0, altarLevel: 0, playerLevel: 0, npc: false, inventory: false });
const empty = (): Sol => ({ ok: true, flags: new Map(), need: noNeed(), events: false, cost: 0, odd: [] });
const FAIL: Sol = { ok: false, flags: new Map(), need: noNeed(), events: false, cost: 1e9, odd: [] };

function merge(a: Sol, b: Sol): Sol {
  const flags = new Map(a.flags);
  for (const [k, v] of b.flags) flags.set(k, (flags.get(k) ?? 0) | v);
  const n = a.need, m = b.need;
  return {
    ok: a.ok && b.ok, flags, events: a.events || b.events, cost: a.cost + b.cost, odd: [...a.odd, ...b.odd],
    need: {
      flame: Math.max(n.flame, m.flame), flameMax: Math.min(n.flameMax, m.flameMax), altars: Math.max(n.altars, m.altars), altarLevel: Math.max(n.altarLevel, m.altarLevel),
      playerLevel: Math.max(n.playerLevel, m.playerLevel), npc: n.npc || m.npc, inventory: n.inventory || m.inventory,
    },
  };
}

/** Порог из runtime-запроса «X > v» / «X >= v» / «X == v» — минимальное значение, при котором условие выполнено. */
function threshold(op: string, v: number): number {
  if (op === 'GreaterThan') return v + 1;
  if (op === 'GreaterEqual' || op === 'Equals') return v;
  throw new Error(`runtime-запрос: оператор ${op}`);
}

export function buildRecipes(src: DumpSource): RecipeData {
  const rec = first(src, 'RecipeRegistryResource');
  const db = first(src, 'GameKnowledgeQueryResourceDb');
  const gk = first(src, 'GameKnowledgeResource');
  const wsr = first(src, 'WorkshopRegistryResource');
  const ru = src.loca('Ru_Ru');
  const en = src.loca('En_Us');
  const itemName = new Map<number, string>();
  for (const j of src.all('ItemInfo')) itemName.set(j.itemId.value, j.debugName ?? '');

  const byQ = new Map<number, any>(db.queries.map((q: any) => [q.queryId.id.value, q]));
  const runtime = new Map<number, any>(db.runtimeQueries.map((q: any) => [q.queryId.id.value, q]));
  const pk = new Set<number>(gk.playerKnowledge.values.map((v: any) => v.id.id.value));
  const wk = new Set<number>(gk.worldKnowledge.values.map((v: any) => v.id.id.value));
  const oldIds = new Set<number>(gk.flagKnowledgePatch.map((p: any) => p.oldId.id.value));
  const shops = new Map<number, any>(wsr.workshops.map((w: any) => [w.workshopId.value, w]));

  function leaf(k: any, inv: boolean): Sol {
    const id = k.knowledgeOrQueryId.value;
    if (id === 0) return empty();
    if (inv) throw new Error(`Флаг ${id} под «НЕ»: решатель не умеет`);
    if (k.type !== 'SimpleBool' && k.type !== 'SimpleFlag') throw new Error(`Флаг ${id}: тип ${k.type}`);
    if (k.compareOperator !== 'Equals' || (k.type === 'SimpleFlag' && !k.compareValue)) throw new Error(`Флаг ${id}: ${k.compareOperator} ${k.compareValue}`);
    if (oldIds.has(id)) throw new Error(`Флаг ${id} — старый id (flagKnowledgePatch)`);
    if (!pk.has(id) && !wk.has(id)) throw new Error(`Флаг ${id} не найден в знаниях игрока и мира`);
    const s = empty();
    s.flags.set(id, k.type === 'SimpleBool' ? 1 : k.compareValue);
    s.cost = 1;
    s.events = EVENT_RE.test(itemName.get(id) ?? '');
    return s;
  }

  function env(a: any, inv: boolean): Sol {
    if (inv) throw new Error(`Внешнее условие ${a.type} под «НЕ»`);
    const q = runtime.get(a.query.knowledgeOrQueryId.value);
    if (!q) throw new Error(`Нет runtime-запроса ${a.query.knowledgeOrQueryId.value}`);
    const s = empty();
    // «меньше N» (условие «пока ещё не…») — ветку берём только если другой нет; такой рецепт сборка отвергнет
    if (q.compareOperation === 'LessThan' || q.compareOperation === 'LessEqual') {
      const max = q.compareOperation === 'LessThan' ? q.compareValue - 1 : q.compareValue;
      if (a.type === 'MotherFlameLevel') { s.need.flameMax = max; s.cost = 50; return s; }
      s.odd.push(`${a.type} ${q.compareOperation} ${q.compareValue}`); s.cost = 1000; return s;
    }
    const v = () => threshold(q.compareOperation, q.compareValue);
    if (a.type === 'MotherFlameLevel') { s.need.flame = v(); s.cost = 50; }
    else if (a.type === 'FlameAltarCount') { s.need.altars = v(); s.cost = 5; }
    else if (a.type === 'FlameAltarLevel') { s.need.altarLevel = v(); s.cost = 5; }
    else if (a.type === 'PlayerLevel') { s.need.playerLevel = v(); s.cost = 5; }
    else if (a.type === 'Npc') { s.need.npc = true; s.cost = 20; }
    else if (a.type === 'Inventory' || a.type === 'InventoryCount') { s.need.inventory = true; s.cost = 20; }
    else throw new Error(`Внешнее условие ${a.type}`);
    return s;
  }

  const memo = new Map<string, Sol>();
  function solve(qid: number, inv: boolean, depth: number): Sol {
    const key = `${qid}:${inv}`;
    const hit = memo.get(key);
    if (hit) return hit;
    const q = byQ.get(qid);
    if (!q) throw new Error(`Нет запроса ${qid}`);
    if (depth > 60) throw new Error(`Запрос ${qid}: слишком глубоко`);
    const i2 = inv !== !!q.invertResult;
    const parts: Sol[] = (q.actions ?? []).map((a: any) => {
      const ia = i2 !== !!a.invertResult;
      if (a.type === 'Knowledge') return a.query.type === 'Extern' ? solve(a.query.knowledgeOrQueryId.value, ia, depth + 1) : leaf(a.query, ia);
      if (a.type === 'Query') return solve(a.query.knowledgeOrQueryId.value, ia, depth + 1);
      return env(a, ia);
    });
    const isOr = (q.type === 'OR') !== i2; // де Морган
    let res: Sol;
    if (!parts.length) res = empty();
    else if (isOr) res = parts.filter((p) => p.ok).sort((a, b) => a.cost - b.cost)[0] ?? FAIL;
    else res = parts.reduce(merge);
    memo.set(key, res);
    return res;
  }

  const flagIndex = new Map<number, number>();
  const flags: RecipeData['flags'] = [];
  const stationIds: number[] = [];
  const recipes: RecipeDef[] = [];
  for (const r of rec.recipes) {
    const wid = r.workshopId.value;
    const shop = shops.get(wid);
    if (wid !== 0 && !shop) throw new Error(`Рецепт ${r.debugName}: станции ${wid} нет в реестре`);
    if (shop?.ignoreInJournalUi) continue; // служебный
    const k = r.knowledgeRequirement;
    const s = k.type === 'Extern' ? (k.knowledgeOrQueryId.value === 0 ? empty() : solve(k.knowledgeOrQueryId.value, false, 0)) : leaf(k, false);
    if (!s.ok) throw new Error(`Рецепт ${r.debugName}: условие невыполнимо`);
    if (s.odd.length) throw new Error(`Рецепт ${r.debugName}: условие «пока не»: ${s.odd.join(', ')}`);
    const f: number[] = [];
    for (const [id, mask] of [...s.flags].sort((a, b) => a[0] - b[0])) {
      let i = flagIndex.get(id);
      if (i === undefined) {
        i = flags.length;
        flagIndex.set(id, i);
        flags.push([id, 0, (pk.has(id) ? 1 : 0) | (wk.has(id) ? 2 : 0)]);
      }
      flags[i][1] |= mask;
      f.push(i);
    }
    const input: RecipeInput[] = r.input.map((x: any) => (x.itemStack.count
      ? { item: x.itemStack.item.value, count: x.itemStack.count }
      : { category: x.inputItemCategory.category.value, count: x.inputItemCategory.count }));
    const def: RecipeDef = {
      id: r.recipeId.value,
      name: r.debugName,
      station: wid,
      out: r.output.map((o: any) => ({ item: o.item.value, count: o.count })),
      input,
      flags: f,
    };
    const n = s.need;
    if (n.flame) def.flame = n.flame;
    if (n.flameMax < 99) def.flameMax = n.flameMax;
    if (n.flame > n.flameMax) throw new Error(`Рецепт ${r.debugName}: Пламя ${n.flame}..${n.flameMax}`);
    if (n.altars) def.altars = n.altars;
    if (n.altarLevel) def.altarLevel = n.altarLevel;
    if (n.playerLevel) def.playerLevel = n.playerLevel;
    if (n.npc) def.npc = true;
    if (n.inventory) def.inventory = true;
    if (s.events || r.output.some((o: any) => EVENT_RE.test(itemName.get(o.item.value) ?? ''))) def.event = true;
    if (r.isCookingRecipe) def.cooking = true;
    if (r.isUpgrade) def.upgrade = true;
    recipes.push(def);
    if (!stationIds.includes(wid)) stationIds.push(wid);
  }
  const plain = (s: string | undefined) => (s ?? '').replace(/<[^>]+>/g, '').trim();
  const stations: RecipeStation[] = stationIds.map((id) => {
    if (id === 0) return { id, ...HAND };
    const w = shops.get(id);
    const st: RecipeStation = { id, ru: plain(ru[w.name.value]), en: plain(en[w.name.value]) };
    if (!st.ru || !st.en) throw new Error(`Станция ${id}: нет названия`);
    if (w.item.value) st.item = w.item.value;
    if (w.isNpc) st.npc = true;
    return st;
  });
  const categories: RecipeData['categories'] = {};
  for (const c of rec.inputCategories) categories[c.inputCategoryId.value] = c.items.map((x: any) => x.itemId.value);
  for (const r of recipes) for (const i of r.input) if (i.category !== undefined && !categories[i.category]) throw new Error(`Рецепт ${r.name}: нет категории ${i.category}`);
  return { flags, stations, categories, recipes };
}
