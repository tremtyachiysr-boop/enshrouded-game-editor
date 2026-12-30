// Состояние документа: чистый редьюсер поверх ядра, с отменой/возвратом.
// Важно: после resetToLegal / refundAll / смены уровня / undo / redo сессия правки навыков
// (SkillEditSession) перезапускается от получившегося списка, «дыры» обнуляются.
import type { Catalog } from '../../core/data/catalog';
import type { SaveModel } from '../../core/save/model.gen';
import type { MessageKey } from '../../i18n';
import type { SaveSlot } from '../../platform/types';
import { earnedPoints, newTreeIssues, refundAll, resetToLegal, spentPoints, type TreeIssue } from '../../core/rules/skill-budget';
import {
  decreaseSkill, increaseSkill, startSkillEdit, type SkillEditRefusal, type SkillEditSession,
} from '../../core/rules/skill-edit';
import { canRemoveSource, setPointSource } from '../../core/rules/skill-points';
import { fileCopies, knowledgeFromModel, knowledgeValue, sameKnowledge } from '../../core/save/knowledge-view';
import { MAX_PLAYER_LEVEL, treeBaseline, type CharacterDocument } from '../../core/save/document';
import { bodyOf, stripKind } from '../../core/save/model-access';
import type { ItemEntry, SkillEntry } from '../../core/save/character-view';
import { entryAt, layoutOf } from '../../core/save/inventory-cells';
import { addAt, addMany, applyMany, duplicateAt, duplicateMaxAt, moveItem, refill, removeAt, repair, sameInventory, setCount, setFields, unequipAt, type ItemPatch, type ManyOp } from '../../core/save/inventory-edit';
import { BACKPACK_SLOT, EQUIP_KEYS, dollSlotOf, equipmentChangeAllowed, fitBackpack } from '../../core/save/equipment';
import { newEntry } from '../../core/save/new-entry';
import type { KnowledgeBlock } from '../../core/save/knowledge-view';
import { recipeData, forgetRecipes, unlockRecipes } from '../../core/rules/recipes';
import { maxFlameLevel, withFlameLevel } from '../../core/rules/character-stats';
import { fogAllOpen } from '../../core/save/map-save';

/** Снимок для отмены. xp добавлен к контракту: смена уровня обнуляет опыт, отмена должна вернуть его.
 *  main и extra — инвентарь, equipment — экипировка (записи неизменяемы: правки создают новые объекты, поэтому массивы не копируются). */
export type Snapshot = {
  skills: SkillEntry[]; knowledge: KnowledgeBlock; level: number; xp: number; main: ItemEntry[]; extra: ItemEntry[]; equipment: ItemEntry[];
  /** Знания мира (рецепты пишутся и в мир); null — мир не открыт. */
  worldKnowledge: KnowledgeBlock | null;
  /** Уровень Пламени мира; null — мир не открыт или уровень не прочитан. */
  worldFlame: number | null;
  /** «Открыть всю карту» (туман войны откроется при записи). */
  fogOpen: boolean;
};

export type EditorState = {
  doc: CharacterDocument | null;
  slot: SaveSlot | null;
  session: SkillEditSession | null;
  history: Snapshot[];
  future: Snapshot[];
  dirty: boolean;
  /** Базовый снимок (при открытии/сохранении): dirty = текущее содержимое отличается от него. */
  baseline: Snapshot | null;
  lastRefusal: SkillRefusal | SourceRefusal | null;
  gameRunning: boolean;
};

export type SkillRefusal = { kind: 'skill'; nodeId: number; reason: SkillEditRefusal };
export type SourceRefusal =
  | { kind: 'source'; id: number; reason: 'would-overspend' }
  | { kind: 'sources'; which: 'root' | 'well'; reason: 'would-overspend' };

export type SavedResult = {
  model: SaveModel; sha256: string;
  world?: { model: SaveModel; sha256: string };
};

export type Action =
  | { type: 'loaded'; doc: CharacterDocument; slot: SaveSlot }
  | { type: 'skill+'; nodeId: number }
  | { type: 'skill-'; nodeId: number }
  | { type: 'resetToLegal' }
  | { type: 'refundAll' }
  /** Загрузка набора навыков: готовый список (его собирает applyLoadout) — одним шагом отмены. */
  | { type: 'loadoutApply'; skills: SkillEntry[] }
  | { type: 'source'; id: number; on: boolean }
  | { type: 'grant'; ids: number[] }
  /** Все Корни / все Колодцы: on — отметить все, off — вернуть как было в сейве (baseline). */
  | { type: 'sourcesAll'; which: 'root' | 'well'; on: boolean }
  | { type: 'level'; level: number }
  /** Правка предмета инвентаря: количество и/или поля (уровень, прочность, улучшения, самоцвет). */
  | { type: 'itemEdit'; key: string; count?: number; patch?: ItemPatch }
  | { type: 'itemRemove'; key: string }
  /** «Починить» (прочность = максимум), «Наполнить» (жидкость = максимум), «Дублировать» (копия в первую свободную ячейку того же контейнера). */
  | { type: 'itemRepair' | 'itemRefill' | 'itemDuplicate'; key: string }
  /** «Дублировать» из меню ячейки: копия с максимальным стаком (нестакаемые — точная копия). */
  | { type: 'itemDuplicateMax'; key: string }
  /** Новый предмет в пустую ячейку; уровень по умолчанию — уровень персонажа. */
  | { type: 'itemAdd'; key: string; itemId: number; count: number; rarity?: number }
  /** Перенос/обмен/объединение стопок между ячейками инвентаря, рюкзака, быстрого доступа и экипировки (`equipment:N`). */
  | { type: 'itemMove'; from: string; to: string }
  /** «Снять»: предмет экипировки — в первую свободную ячейку инвентаря. */
  | { type: 'itemUnequip'; key: string }
  /** «Открыть рецепты»: флаги знаний рецептов — в персонажа и в мир (если мир открыт и не только для чтения). */
  | { type: 'recipesUnlock'; ids: number[] }
  | { type: 'recipesForget' }
  /** Уровень Пламени (ступени улучшения у алтаря в знаниях игрока). */
  | { type: 'flameLevel'; level: number }
  /** «Открыть всю карту»: туман войны персонажа откроется целиком при записи (до записи — отменяется). */
  | { type: 'fogOpenAll' }
  /** «Заменить»: в занятую ячейку (экипировки) — новый предмет, прежний удаляется. Одним шагом отмены. */
  | { type: 'itemReplace'; key: string; itemId: number; rarity?: number }
  /** Несколько предметов (сет целиком) — в инвентарь и рюкзак по порядку, быструю панель не трогаем. */
  /** У каждого предмета — своя редкость (иконка своей редкости в окне выбора; у сета — одна на все части). */
  | { type: 'itemAddMany'; items: { itemId: number; rarity?: number }[]; full?: boolean; start?: string }
  /** «Вставить» из буфера меню ячейки: копия записи в пустую ячейку (как addAt; занятая — без изменений). */
  | { type: 'itemPaste'; key: string; entry: ItemEntry }
  /** Выделено несколько ячеек инвентаря и рюкзака: «Максимальный стак», «Удалить» или «Дублировать» — одним шагом отмены. */
  | { type: 'itemMany'; op: ManyOp; keys: string[] }
  | { type: 'undo' }
  | { type: 'redo' }
  /** Запись прошла: документ `from` сохранён. result — записанные модели и новые отпечатки (становятся исходными для следующей записи). */
  | { type: 'saved'; from?: CharacterDocument; result?: SavedResult }
  /**
   * Выбран другой мир для открытого персонажа («Сундуки», «Открыть файл» с файлом мира). Правки персонажа, их
   * история и «изменено» остаются; мир — как в его файле, и отмена с повтором его не меняют: в снимках истории
   * мир и Пламя — из файла нового мира, ступени Пламени персонажа — текущие. Правки прежнего мира в новый не
   * переносятся: перед выбором мира с такими правками интерфейс спрашивает и при согласии перечитывает персонажа
   * (действие `loaded`).
   */
  | { type: 'worldAttached'; world: NonNullable<CharacterDocument['world']> }
  /** Мир слота записан отдельно (вкладка «Мир»): перечитан только мир, персонаж не менялся. Только без несохранённых правок. */
  | { type: 'worldReloaded'; world: CharacterDocument['world'] }
  | { type: 'gameRunning'; value: boolean };

export const initialState: EditorState = {
  doc: null, slot: null, session: null, history: [], future: [], dirty: false, baseline: null, lastRefusal: null, gameRunning: false,
};

const HISTORY_LIMIT = 200;

/**
 * После записи исходными для следующей записи становятся модели, разобранные платформой из записанных файлов,
 * и новые отпечатки. `from` — документ, который записывали: «как в файле» относится к нему, а не к текущему.
 */
function rebased(doc: CharacterDocument, r: SavedResult, from: CharacterDocument = doc): CharacterDocument {
  const world = doc.world && r.world
    ? { ...doc.world, model: r.world.model, sha256: r.world.sha256, base: from.world?.knowledge ?? doc.world.knowledge, flameBase: from.world?.flame ?? doc.world.flameBase }
    : doc.world;
  return { ...doc, model: r.model, sha256: r.sha256, world };
}

export const snapshotOf = (doc: CharacterDocument): Snapshot => ({
  skills: doc.character.skills.map((s) => ({ ...s })),
  knowledge: doc.knowledge,
  level: doc.character.level,
  xp: doc.character.xp,
  main: doc.character.main,
  extra: doc.character.extra,
  equipment: doc.character.equipment,
  worldKnowledge: doc.world?.knowledge ?? null,
  worldFlame: doc.world?.flame ?? null,
  fogOpen: !!doc.fogOpen,
});

function withSnapshot(doc: CharacterDocument, s: Snapshot): CharacterDocument {
  return {
    ...doc,
    fogOpen: s.fogOpen,
    knowledge: s.knowledge,
    world: doc.world && s.worldKnowledge ? { ...doc.world, knowledge: s.worldKnowledge, flame: s.worldFlame ?? doc.world.flame } : doc.world,
    character: { ...doc.character, skills: s.skills.map((e) => ({ ...e })), level: s.level, xp: s.xp, main: s.main, extra: s.extra, equipment: s.equipment },
  };
}

const sameSkills = (a: SkillEntry[], b: SkillEntry[]) =>
  a.length === b.length && a.every((e, i) => e.id === b[i].id && e.rank === b[i].rank);

const sameSnapshot = (a: Snapshot, b: Snapshot) =>
  a.level === b.level && a.xp === b.xp && sameSkills(a.skills, b.skills) && sameInventory(a, b) &&
  sameKnowledge(a.knowledge, b.knowledge) && sameKnowledge(a.worldKnowledge, b.worldKnowledge) &&
  a.worldFlame === b.worldFlame && a.fogOpen === b.fogOpen;

function isDirty(state: EditorState, doc: CharacterDocument): boolean {
  return !state.baseline || !sameSnapshot(snapshotOf(doc), state.baseline);
}

/**
 * Знания персонажа и мира с числом копий каждого ключа, как требует ядро для текущих файлов (`fileCopies`):
 * повтор ключа оставляет мод, а правки и отмена после записи его не учитывают. Так документ всегда совпадает с тем,
 * что будет записано, и после записи «изменено» и окно «Сохранить» не расходятся с файлом. Тот же документ, если
 * менять нечего.
 */
function fitted(doc: CharacterDocument): CharacterDocument {
  const knowledge = fileCopies(doc.knowledge, fileKnowledge(doc));
  const w = doc.world;
  const wk = w ? fileCopies(w.knowledge, worldFileKnowledge(doc)) : null;
  if (knowledge === doc.knowledge && (!w || wk === w.knowledge)) return doc;
  return { ...doc, knowledge, world: w && wk ? { ...w, knowledge: wk } : w };
}

/** Фиксирует новый документ: снимок прежнего — в history, future очищается, сессия — от нового списка. */
function commit(state: EditorState, edited: CharacterDocument, session?: SkillEditSession): EditorState {
  const doc = fitted(edited);
  const prev = snapshotOf(state.doc!);
  return {
    ...state,
    doc,
    session: session ?? startSkillEdit(doc.character.skills),
    history: [...state.history, prev].slice(-HISTORY_LIMIT),
    future: [],
    dirty: isDirty(state, doc),
    lastRefusal: null,
  };
}

const earnedOf = (doc: CharacterDocument, cat: Catalog) => earnedPoints(doc.character.level, doc.knowledge, cat).total;

function skillStep(state: EditorState, nodeId: number, up: boolean, cat: Catalog): EditorState {
  const { doc, session } = state;
  if (!doc || !session) return state;
  const r = up ? increaseSkill(session, nodeId, earnedOf(doc, cat), cat) : decreaseSkill(session, nodeId, cat);
  if (!r.ok) return { ...state, lastRefusal: { kind: 'skill', nodeId, reason: r.reason } }; // отказ не пишет в history
  const next = { ...doc, character: { ...doc.character, skills: r.session.skills } };
  return commit(state, next, r.session);
}

function jump(state: EditorState, from: 'history' | 'future'): EditorState {
  const { doc } = state;
  const stack = state[from];
  if (!doc || !stack.length) return state;
  const target = stack[stack.length - 1];
  const rest = stack.slice(0, -1);
  const cur = snapshotOf(doc);
  // снимок мог сложиться до последней записи: копии ключей — по текущему файлу
  const next = fitted(withSnapshot(doc, target));
  return {
    ...state,
    doc: next,
    session: startSkillEdit(next.character.skills),
    history: from === 'history' ? rest : [...state.history, cur],
    future: from === 'history' ? [...state.future, cur] : rest,
    dirty: isDirty(state, next),
    lastRefusal: null,
  };
}

const EDIT_ACTIONS = new Set(['skill+', 'skill-', 'source', 'grant', 'sourcesAll', 'level', 'resetToLegal', 'refundAll', 'loadoutApply', 'itemEdit', 'itemRemove', 'itemAdd', 'itemMove', 'itemRepair', 'itemRefill', 'itemDuplicate', 'itemDuplicateMax', 'itemUnequip', 'itemReplace', 'itemAddMany', 'itemPaste', 'itemMany', 'recipesUnlock', 'recipesForget', 'flameLevel', 'fogOpenAll']);

const fileKnowledgeCache = new WeakMap<SaveModel, KnowledgeBlock | null>();
/** Знания игрока, как они лежат в файле (модель открытия или последней записи): прежние значения при возврате записи. */
function fileKnowledge(doc: CharacterDocument): KnowledgeBlock | null {
  return knowledgeIn(doc.model, 'player_knowledge');
}
/** То же для знаний мира (файл мира: модель открытия или последней записи). */
function worldFileKnowledge(doc: CharacterDocument): KnowledgeBlock | null {
  return doc.world ? knowledgeIn(doc.world.model, 'world_knowledge') : null;
}
function knowledgeIn(model: SaveModel, block: 'player_knowledge' | 'world_knowledge'): KnowledgeBlock | null {
  if (fileKnowledgeCache.has(model)) return fileKnowledgeCache.get(model)!;
  const body = bodyOf(model, block, 'knowledge');
  const k = body ? knowledgeFromModel(stripKind(body)) : null;
  fileKnowledgeCache.set(model, k);
  return k;
}

/** Флаг id — в точности как в базовом знании: те же записи (все копии, если ключ повторялся — мод) или их отсутствие.
 *  Записи встают в конец; на места файла их ставит `inFileOrder` перед записью. */
function restoreEntry(k: KnowledgeBlock, id: number, base: KnowledgeBlock | undefined): KnowledgeBlock {
  const was = base?.entries.filter((e) => e.id === id) ?? [];
  const now = k.entries.filter((e) => e.id === id);
  if (was.length === now.length && was.every((e, i) => e.value === now[i].value)) return k;
  return { ...k, entries: [...k.entries.filter((e) => e.id !== id), ...was.map((e) => ({ ...e }))] };
}

type Inv = Pick<CharacterDocument['character'], 'equipment' | 'main' | 'extra' | '_noBag'>;
const pick = (doc: CharacterDocument): Inv => ({ equipment: doc.character.equipment, main: doc.character.main, extra: doc.character.extra, _noBag: doc.character._noBag });

/** Все ячейки, куда можно класть: инвентарь, рюкзак, быстрый доступ и — если ячейки куклы в сейве известны — экипировка. */
export function cellsOf(doc: CharacterDocument, cat: Catalog): Set<string> {
  const all = layoutOf(pick(doc), cat).all;
  return new Set(doc.character._equipDoll ? [...all, ...EQUIP_KEYS] : all);
}

const BACKPACK_KEY = `equipment:${BACKPACK_SLOT}`;

/** Применяет новый инвентарь; операция, ничего не изменившая или нарушающая правила экипировки
 *  (не тот слот, два одинаковых кольца, рюкзак меньше содержимого), не пишет в history. */

function withInventory(state: EditorState, doc: CharacterDocument, inv: Inv, cat: Catalog): EditorState {
  const c = doc.character;
  if (inv.main === c.main && inv.extra === c.extra && inv.equipment === c.equipment) return state;
  if (inv.equipment !== c.equipment && (!c._equipDoll || !equipmentChangeAllowed(pick(doc), inv, cat))) return state;
  return commit(state, { ...doc, character: { ...c, main: inv.main, extra: inv.extra, equipment: inv.equipment } }, state.session ?? undefined);
}

export function reducer(state: EditorState, action: Action, cat: Catalog): EditorState {
  if (action.type === 'loaded') {
    return {
      ...state, doc: action.doc, slot: action.slot, session: startSkillEdit(action.doc.character.skills),
      history: [], future: [], dirty: false, baseline: snapshotOf(action.doc), lastRefusal: null,
    };
  }
  if (action.type === 'worldReloaded') {
    if (!state.doc || state.dirty) return state;
    const doc = { ...state.doc, world: action.world };
    return { ...state, doc, history: [], future: [], baseline: snapshotOf(doc) };
  }
  if (action.type === 'worldAttached') {
    if (!state.doc) return state;
    const w = action.world;
    const doc = { ...state.doc, world: w };
    // Мир во всех снимках — как в его файле: отмена и повтор не меняют Пламя и знания нового мира.
    // Ступени Пламени в знаниях персонажа шли в лад с Пламенем прежнего мира: во всех снимках они — текущие,
    // иначе отмена шага Пламени поменяла бы ступени персонажа без мира. Если Пламя прежнего мира не прочитано,
    // ступени правились отдельно от мира — это правки персонажа, они отменяются как прежде.
    const flame = new Set(cat.stats.flameFlags);
    const pin = state.doc.world?.flame != null;
    const steps = doc.knowledge.entries.filter((e) => flame.has(e.id));
    const stepsOf = (k: KnowledgeBlock): KnowledgeBlock => {
      if (!pin) return k;
      const next = { ...k, entries: [...k.entries.filter((e) => !flame.has(e.id)), ...steps] };
      return sameKnowledge(next, k) ? k : next;
    };
    const swap = (s: Snapshot): Snapshot => ({ ...s, knowledge: stepsOf(s.knowledge), worldKnowledge: w.knowledge, worldFlame: w.flame });
    const cur = snapshotOf(doc);
    // шаг, после замены ничем не отличающийся от соседнего, убираем: Ctrl+Z не тратится впустую
    const squeeze = (list: Snapshot[]) => list.map(swap).filter((s, i, all) => !sameSnapshot(s, all[i + 1] ?? cur));
    const baseline = state.baseline ? { ...state.baseline, worldKnowledge: w.knowledge, worldFlame: w.flame } : cur;
    const next = { ...state, doc, baseline, history: squeeze(state.history), future: squeeze(state.future) };
    return { ...next, dirty: isDirty(next, doc) };
  }
  if (action.type === 'gameRunning') return state.gameRunning === action.value ? state : { ...state, gameRunning: action.value };
  if (action.type === 'saved') {
    const from = action.from ?? state.doc;
    if (!state.doc || !from || !action.result) {
      return { ...state, dirty: false, baseline: state.doc ? snapshotOf(state.doc) : null };
    }
    const cur = fitted(rebased(state.doc, action.result, from));
    // в файле — то, что записывали (from); правки, сделанные во время записи, остаются «изменено»
    const baseline = snapshotOf(rebased(from, action.result));
    // туман записан открытым, закрыть его запись не может: отмена «Открыть всю карту» после записи — не правка
    const fog = (list: Snapshot[]) => (from.fogOpen ? list.map((s) => (s.fogOpen ? s : { ...s, fogOpen: true })) : list);
    return {
      ...state, doc: cur, baseline, dirty: !sameSnapshot(snapshotOf(cur), baseline),
      history: fog(state.history), future: fog(state.future),
    };
  }
  const doc = state.doc;
  if (!doc) return state;
  if (doc.readOnly && EDIT_ACTIONS.has(action.type)) return state;
  // надетое и инвентарь прочитаны не полностью: их не меняем (уровень, навыки, рецепты — можно)
  if (doc.character._itemsLocked && action.type.startsWith('item')) return state;
  switch (action.type) {
    case 'skill+': return skillStep(state, action.nodeId, true, cat);
    case 'skill-': return skillStep(state, action.nodeId, false, cat);
    case 'undo': return jump(state, 'history');
    case 'redo': return jump(state, 'future');
    case 'resetToLegal':
    case 'refundAll': {
      const skills = action.type === 'refundAll'
        ? refundAll(doc.character.skills, cat)
        : resetToLegal(doc.character.skills, earnedOf(doc, cat), cat);
      if (sameSkills(skills, doc.character.skills)) return state;
      return commit(state, { ...doc, character: { ...doc.character, skills } });
    }
    case 'loadoutApply': {
      const skills = action.skills.map((e) => ({ ...e }));
      if (sameSkills(skills, doc.character.skills)) return state;
      return commit(state, { ...doc, character: { ...doc.character, skills } });
    }
    case 'source': {
      const level = doc.character.level;
      if (action.on ? knowledgeValue(doc.knowledge, action.id) !== 0 : !doc.knowledge.entries.some((e) => e.id === action.id)) return state;
      if (!action.on && !canRemoveSource(doc.knowledge, doc.character.skills, action.id, level, cat)) {
        return { ...state, lastRefusal: { kind: 'source', id: action.id, reason: 'would-overspend' } };
      }
      const knowledge = setPointSource(doc.knowledge, action.id, action.on, cat, fileKnowledge(doc));
      return commit(state, { ...doc, knowledge }, state.session ?? undefined);
    }
    case 'grant': {
      const ids = action.ids.filter((id) => knowledgeValue(doc.knowledge, id) === 0);
      if (!ids.length) return state;
      let knowledge = doc.knowledge;
      const file = fileKnowledge(doc);
      for (const id of ids) knowledge = setPointSource(knowledge, id, true, cat, file);
      return commit(state, { ...doc, knowledge }, state.session ?? undefined);
    }
    case 'recipesUnlock': {
      const ids = new Set(action.ids);
      const world = doc.world && !doc.world.readOnly ? doc.world : null;
      const r = unlockRecipes(recipeData.recipes.filter((x) => ids.has(x.id)), doc.knowledge, world?.knowledge ?? null, recipeData,
        { player: fileKnowledge(doc), world: world ? worldFileKnowledge(doc) : null });
      if (!r.playerChanged && !r.worldChanged) return state;
      const next = { ...doc, knowledge: r.player, world: world && r.world ? { ...world, knowledge: r.world } : doc.world };
      return commit(state, next, state.session ?? undefined);
    }
    case 'flameLevel': {
      if (!Number.isFinite(action.level)) return state;
      const level = Math.min(maxFlameLevel(cat), Math.max(1, Math.floor(action.level)));
      // игра берёт уровень Пламени из мира; ступени в знаниях персонажа ставим в лад с ним
      const knowledge = withFlameLevel(doc.knowledge, cat, level, fileKnowledge(doc));
      const world = doc.world && doc.world.flame !== null && doc.world.flame !== level ? { ...doc.world, flame: level } : doc.world;
      if (knowledge === doc.knowledge && world === doc.world) return state;
      return commit(state, { ...doc, knowledge, world }, state.session ?? undefined);
    }
    case 'fogOpenAll': {
      // тумана в сейве нет (или формат другой) — открывать нечего; уже открыт — второй шаг отмены не нужен
      if (!doc.fog || doc.fogOpen || fogAllOpen(doc.fog)) return state;
      return commit(state, { ...doc, fogOpen: true }, state.session ?? undefined);
    }
    case 'recipesForget': {
      const world = doc.world && !doc.world.readOnly ? doc.world : null;
      const r = forgetRecipes(doc.knowledge, world?.knowledge ?? null, new Set(cat.items.keys()));
      if (!r.playerRemoved && !r.worldRemoved) return state;
      const next = { ...doc, knowledge: r.player, world: world && r.world ? { ...world, knowledge: r.world } : doc.world };
      return commit(state, next, state.session ?? undefined);
    }
    case 'sourcesAll': {
      const flags = cat.knowledge.skillPointFlags.filter((f) => f.kind === action.which);
      let knowledge = doc.knowledge;
      for (const f of flags) {
        knowledge = action.on ? setPointSource(knowledge, f.id, true, cat, fileKnowledge(doc)) : restoreEntry(knowledge, f.id, state.baseline?.knowledge);
      }
      if (sameKnowledge(knowledge, doc.knowledge)) return state;
      if (earnedPoints(doc.character.level, knowledge, cat).total < spentPoints(doc.character.skills, cat)) {
        return { ...state, lastRefusal: { kind: 'sources', which: action.which, reason: 'would-overspend' } };
      }
      return commit(state, { ...doc, knowledge }, state.session ?? undefined);
    }
    case 'level': {
      if (!Number.isFinite(action.level)) return state;
      // уровень выше обычного, уже стоящий в сейве (мод), остаётся доступным пределом
      const top = Math.max(MAX_PLAYER_LEVEL, treeBaseLevel(doc));
      const level = Math.min(top, Math.max(1, Math.floor(action.level)));
      if (level === doc.character.level) return state;
      return commit(state, { ...doc, character: { ...doc.character, level, xp: 0 } });
    }
    case 'itemEdit': {
      let inv = pick(doc);
      if (action.count !== undefined) inv = setCount(inv, action.key, action.count, cat);
      if (action.patch) inv = setFields(inv, action.key, action.patch, cat);
      return withInventory(state, doc, inv, cat);
    }
    case 'itemRepair': return withInventory(state, doc, repair(pick(doc), action.key), cat);
    case 'itemRefill': return withInventory(state, doc, refill(pick(doc), action.key, cat), cat);
    case 'itemDuplicate': {
      const inv = pick(doc);
      return withInventory(state, doc, duplicateAt(inv, action.key, layoutOf(inv, cat).bag), cat);
    }
    case 'itemDuplicateMax': {
      const inv = pick(doc);
      return withInventory(state, doc, duplicateMaxAt(inv, action.key, layoutOf(inv, cat).bag, cat), cat);
    }
    case 'itemRemove': {
      // удалён рюкзак — удаляется и всё, что в нём лежало
      const inv = removeAt(pick(doc), action.key);
      return withInventory(state, doc, action.key === BACKPACK_KEY ? fitBackpack(inv, cat) : inv, cat);
    }
    case 'itemUnequip': {
      const inv = pick(doc);
      return withInventory(state, doc, unequipAt(inv, action.key, layoutOf(inv, cat).bag, dollSlotOf(action.key) === BACKPACK_SLOT), cat);
    }
    case 'itemAdd': {
      const inv = pick(doc);
      if (!cat.items.has(action.itemId)) return state;
      const entry = newEntry(action.itemId, 0, action.count, doc.character.level, cat, action.rarity);
      return withInventory(state, doc, addAt(inv, action.key, entry, cat, cellsOf(doc, cat)), cat);
    }
    case 'itemReplace': {
      const base = pick(doc);
      const inv = removeAt(base, action.key);
      if (!cat.items.has(action.itemId) || inv === base) return state;
      const entry = newEntry(action.itemId, 0, 1, doc.character.level, cat, action.rarity);
      const next = addAt(inv, action.key, entry, cat, cellsOf(doc, cat));
      // рюкзак заменён на меньший — не влезшее удаляется
      return next === inv ? state : withInventory(state, doc, action.key === BACKPACK_KEY ? fitBackpack(next, cat) : next, cat);
    }
    case 'itemAddMany': {
      const inv = pick(doc);
      // full — складываемые полной стопкой; start — сначала эта ячейка (пустая из инвентаря/рюкзака/быстрого доступа), дальше по порядку
      const entries = action.items.filter((x) => cat.items.has(x.itemId))
        .map((x) => newEntry(x.itemId, 0, action.full ? cat.items.get(x.itemId)!.maxStack || 1 : 1, doc.character.level, cat, x.rarity));
      const bag = layoutOf(inv, cat).bag;
      const start = action.start && !action.start.startsWith('equipment:') && cellsOf(doc, cat).has(action.start) ? [action.start] : [];
      return withInventory(state, doc, addMany(inv, entries, cat, [...start, ...bag.filter((k) => k !== action.start)]).model, cat);
    }
    case 'itemPaste': {
      if (action.key.startsWith('equipment:')) return state; // экипировка — только через выбор/перенос с проверкой слота
      const e = action.entry;
      const copy = { ...e, gem: e.gem && new Uint8Array(e.gem) };
      return withInventory(state, doc, addAt(pick(doc), action.key, copy, cat, cellsOf(doc, cat)), cat);
    }
    case 'itemMany': {
      // только инвентарь и рюкзак: быстрый доступ и экипировка в выделение не входят
      const inv = pick(doc);
      const bag = layoutOf(inv, cat).bag;
      const inBag = new Set(bag);
      return withInventory(state, doc, applyMany(inv, action.keys.filter((k) => inBag.has(k)), action.op, bag, cat), cat);
    }
    case 'itemMove': {
      const next = moveItem(pick(doc), action.from, action.to, cat, cellsOf(doc, cat));
      if (action.to !== BACKPACK_KEY || action.from.startsWith('equipment:')) return withInventory(state, doc, next, cat);
      // надет другой рюкзак: не влезшее в новый удаляется; но прежний рюкзак, вставший на место нового, не теряем
      const fitted = fitBackpack(next, cat);
      if (entryAt(next, action.from) && !entryAt(fitted, action.from)) return state;
      return withInventory(state, doc, fitted, cat);
    }
  }
}

/** Уровень персонажа в файле (как открыт или записан в последний раз). */
export function treeBaseLevel(doc: CharacterDocument): number {
  return bodyOf(doc.model, 'player_character', 'character')?.level ?? doc.character.level;
}

/** Заработано / потрачено / свободно и проблемы дерева, появившиеся после открытия файла. */
export function budget(state: EditorState, cat: Catalog): { earned: number; spent: number; free: number; issues: TreeIssue[] } {
  if (!state.doc) return { earned: 0, spent: 0, free: 0, issues: [] };
  const { character, knowledge } = state.doc;
  const earned = earnedPoints(character.level, knowledge, cat).total;
  const spent = spentPoints(character.skills, cat);
  // замечания, которые уже были в файле (дерево с модами), запись не запрещают
  return { earned, spent, free: earned - spent, issues: newTreeIssues(character.skills, earned, treeBaseline(state.doc, cat), cat) };
}

export function canSave(state: EditorState, cat: Catalog): { ok: boolean; reason?: MessageKey } {
  if (!state.doc) return { ok: false, reason: 'save.reason.noDoc' };
  if (state.doc.readOnly) return { ok: false, reason: 'save.reason.readOnly' };
  if (state.gameRunning) return { ok: false, reason: 'save.reason.gameRunning' };
  if (budget(state, cat).issues.length) return { ok: false, reason: 'save.reason.issues' };
  if (!state.dirty) return { ok: false, reason: 'save.reason.noChanges' };
  return { ok: true };
}
