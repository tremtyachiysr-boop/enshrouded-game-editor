// Документ сейва персонажа: модель файла из ядра, представление для интерфейса (персонаж, знания) и правила
// бюджета при сборке. Это API для интерфейса и тестов.
import type { Catalog } from '../data/catalog';
import type { OpenedSave } from '../../platform/types';
import { earnedPoints, newTreeIssues, type TreeBaseline } from '../rules/skill-budget';
import {
  characterFromModel, characterToModel, unknownItemsUnchanged, type CharacterData,
} from './character-view';
import { forFile, knowledgeFromModel, knowledgeToModel, type KnowledgeBlock } from './knowledge-view';
import { fogFromPayload } from './map-save';
import { bodyOf, opaqueReason, stripKind, withBody, blockOf } from './model-access';
import type { SaveModel } from './model.gen';
import type { WorldDocument } from './world';

export type CharacterDocument = {
  /** Путь файла и отпечаток SHA-256 на момент открытия (запись сверяет файл с отпечатком). */
  path: string;
  sha256: string;
  /** Модель файла как открыта: правки применяются поверх неё при сборке. */
  model: SaveModel;
  character: CharacterData;
  knowledge: KnowledgeBlock;
  name: string;
  /** Причина, по которой документ только для чтения (ядро не разобрало блок); null — можно сохранять. */
  readOnly: string | null;
  /** Персонаж не разобран: показывать нечего (вместо пустого персонажа — объяснение). */
  unreadCharacter?: boolean;
  /** Мир того же слота (worldN.ksd): знания мира для «Все рецепты»; null — файл мира не найден/не открыт. */
  world?: WorldDocument | null;
  /** Туман войны (блок fogofwar без заголовка): 1280×1280 байт, строка 0 = север, 0 закрыто / 255 открыто; только чтение. null — блока нет или формат другой. */
  fog: Uint8Array | null;
  /** «Открыть всю карту»: при записи туман войны персонажа открывается целиком (ядро: `reveal_fog`). До записи — только правка документа (отменяется как другие). */
  fogOpen?: boolean;
};

/** Тела блоков, которые нужно запросить при открытии персонажа (остальное берётся из модели). */
export const CHARACTER_PAYLOADS = ['fogofwar'];

// Потолок уровня игрока: playerLevelCap в BalancingTable выгрузки build26430625.
export const MAX_PLAYER_LEVEL = 50;

export function characterDocument(path: string, opened: OpenedSave, cat: Catalog): CharacterDocument {
  const model = opened.model;
  if (!model) throw new Error('unreadable|no model');
  const chBody = bodyOf(model, 'player_character', 'character');
  const knBody = bodyOf(model, 'player_knowledge', 'knowledge');
  const data = bodyOf(model, 'character_data', 'characterData');

  let readOnly: string | null = null;
  if (!blockOf(model, 'player_character')) throw new Error('unreadable|no player_character');
  if (!blockOf(model, 'player_knowledge')) throw new Error('unreadable|no player_knowledge');
  if (!chBody) readOnly = opaqueReason(opened, 'player_character');
  else if (!knBody) readOnly = opaqueReason(opened, 'player_knowledge');

  let character: CharacterData = { level: 1, xp: 0, skills: [], equipment: [], main: [], extra: [], _equipDoll: false };
  if (chBody) {
    const view = characterFromModel(stripKind(chBody), cat);
    character = view.character;
    if (view.unreadable && !readOnly) readOnly = 'player_character: unreadable items';
  }
  return {
    path,
    sha256: opened.sha256,
    model,
    character,
    knowledge: knBody ? knowledgeFromModel(stripKind(knBody)) : { version: 0, entries: [] },
    name: data?.name ?? '?',
    readOnly,
    unreadCharacter: !chBody,
    fog: fogFromPayload(opened.payloads.fogofwar),
  };
}

/** Начало подробностей отказа: какой это файл (`файл персонажа character0.ksd`). */
export const characterFileLabel = (path: string): string => `файл персонажа ${path.split(/[\\/]/).pop() ?? path}`;

const baselines = new WeakMap<SaveModel, { cat: Catalog; base: TreeBaseline }>();

/**
 * Дерево навыков, как оно лежит в файле (модель открытия или последней записи). С ним сравнивается
 * дерево после правок: замечания, которые уже были в файле, запись не запрещают.
 */
export function treeBaseline(doc: CharacterDocument, cat: Catalog): TreeBaseline {
  const hit = baselines.get(doc.model);
  if (hit && hit.cat === cat) return hit.base;
  const ch = bodyOf(doc.model, 'player_character', 'character');
  const kn = bodyOf(doc.model, 'player_knowledge', 'knowledge');
  // блок не разобран — сравнивать не с чем: действуют обычные правила
  let base: TreeBaseline = { skills: [], earned: Infinity };
  if (ch && kn) {
    const c = characterFromModel(stripKind(ch), cat).character;
    base = { skills: c.skills, earned: earnedPoints(c.level, knowledgeFromModel(stripKind(kn)), cat).total };
  }
  baselines.set(doc.model, { cat, base });
  return base;
}

/**
 * Записи с количеством 0 (ячейка пустая; такие записи пишет сама игра) идут в файл, только если такая запись
 * той же вещи уже есть в этом контейнере файла: новую запись с нулём ядро не примет. Так бывает, когда
 * предмет положили в такую ячейку, записали и отменили правку — отмена возвращает запись, которой в файле уже нет.
 */
function withoutNewZeroCounts(c: CharacterData, file: CharacterData): CharacterData {
  const keep = (list: CharacterData['main'], was: CharacterData['main']) => {
    if (!list.some((e) => e.count === 0)) return list;
    const zero = new Set(was.filter((e) => e.count === 0).map((e) => e.itemId));
    const out = list.filter((e) => e.count !== 0 || zero.has(e.itemId));
    return out.length === list.length ? list : out;
  };
  const main = keep(c.main, file.main);
  const extra = keep(c.extra, file.extra);
  return main === c.main && extra === c.extra ? c : { ...c, main, extra };
}

/**
 * Собирает новую модель файла. Перед сборкой проверяет уровень, дерево навыков и неизменность неизвестных предметов.
 * Байты получает платформа (`writeSave`) или `buildBytes` по исходному файлу.
 */
export function saveCharacter(doc: CharacterDocument, cat: Catalog): SaveModel {
  const file = characterFileLabel(doc.path);
  if (doc.readOnly) throw new Error(`doc-read-only|${file}; блок ${doc.readOnly}`);
  const { character, knowledge } = doc;
  const chOrig = bodyOf(doc.model, 'player_character', 'character');
  if (!chOrig) throw new Error(`unreadable|${file}; блок player_character: не разобран`);
  const origView = characterFromModel(stripKind(chOrig), cat).character;
  // Уровень, который уже был в файле (например, выше обычного из-за мода), запись не запрещает.
  const levelOk = Number.isInteger(character.level) && character.level >= 1 && character.level <= MAX_PLAYER_LEVEL;
  if (!levelOk && character.level !== origView.level) {
    throw new Error(`level-range|${file}; блок player_character: уровень ${character.level}, допустимо 1..${MAX_PLAYER_LEVEL} (в файле был ${origView.level})`);
  }
  const earned = earnedPoints(character.level, knowledge, cat).total;
  const issues = newTreeIssues(character.skills, earned, treeBaseline(doc, cat), cat);
  if (issues.length) throw new Error(`skill-tree-invalid|${file}; блок player_character: ${JSON.stringify(issues)}`);

  if (!unknownItemsUnchanged(origView, character, (i) => cat.items.has(i))) {
    throw new Error(`items-locked|${file}; блок player_character: изменены предметы, которых нет в данных игры, или вещи в одной ячейке`);
  }
  // надетое и инвентарь прочитаны не полностью: они обязаны остаться прежними
  const items = (c: typeof character) => JSON.stringify([c.equipment, c.main, c.extra]);
  if (origView._itemsLocked && items(origView) !== items(character)) {
    throw new Error(`items-locked|${file}; блок player_character: надетое и инвентарь прочитаны не полностью, а они изменены`);
  }
  // отказ при переводе в модель: код остаётся в начале, перед подробностями — файл и блок;
  // текст без кода получает общий код edit-invalid
  const inBlock = <T>(block: string, f: () => T): T => {
    try {
      return f();
    } catch (e) {
      const m = e instanceof Error ? e.message : String(e);
      const bar = m.indexOf('|');
      const coded = bar > 0 && /^[a-z][a-z-]*$/.test(m.slice(0, bar));
      throw new Error(coded ? `${m.slice(0, bar)}|${file}; блок ${block}: ${m.slice(bar + 1)}` : `edit-invalid|${file}; блок ${block}: ${m}`);
    }
  };
  const chModel = inBlock('player_character', () => characterToModel(withoutNewZeroCounts(character, origView), stripKind(chOrig), cat));
  // записи, которые есть в файле, — на их местах в файле (ядро не даёт менять их порядок)
  const knOrig = bodyOf(doc.model, 'player_knowledge', 'knowledge');
  const knFile = knOrig ? knowledgeFromModel(stripKind(knOrig)) : null;
  const knModel = inBlock('player_knowledge', () => knowledgeToModel(forFile(knowledge, knFile)));
  const chNew = { kind: 'character' as const, ...chModel };
  const knNew = { kind: 'knowledge' as const, ...knModel };
  return withBody(withBody(doc.model, 'player_character', chNew), 'player_knowledge', knNew);
}
