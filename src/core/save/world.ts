// Документ сейва мира (worldN.ksd): только то, что нужно редактору — знания мира и имя.
import type { OpenedSave } from '../../platform/types';
import { knowledgeFromModel, knowledgeFromPayload, knowledgeToModel, type KnowledgeBlock } from './knowledge-view';
import { bodyOf, stripKind, withBody } from './model-access';
import type { SaveModel } from './model.gen';
import { readLenString } from './names';

export type WorldDocument = {
  /** Путь файла мира (для записи рядом с персонажем) и отпечаток SHA-256 при открытии. */
  path: string;
  sha256: string;
  /** Модель файла как открыта. */
  model: SaveModel;
  knowledge: KnowledgeBlock;
  /** Знания мира, как они лежали в файле (для проверки «изменено»). */
  base: KnowledgeBlock;
  name: string;
  /** Причина «только чтение» (ядро не разобрало блок знаний мира); null — можно сохранять. */
  readOnly: string | null;
};

/** Тела блоков, которые нужно запросить при открытии мира. */
export const WORLD_PAYLOADS = ['world_metadata', 'world_knowledge'];
/** world_metadata: имя мира — «u32 длина + UTF-8» со смещения 57. */
const NAME_AT = 57;

/** Путь файла мира того же слота: characterN.ksd -> worldN.ksd в той же папке; null — путь не похож на сейв персонажа. */
export function worldPathFor(characterPath: string): string | null {
  const m = /^(.*[\\/])?character(\d*)\.ksd$/i.exec(characterPath);
  return m ? `${m[1] ?? ''}world${m[2]}.ksd` : null;
}

/** Файл мира — worldN.ksd (или world.ksd). */
export const isWorldPath = (path: string): boolean => /(^|[\\/])world\d*\.ksd$/i.test(path);

const sameFolder = (a: string, b: string) => a.replace(/[^\\/]*$/, '').toLowerCase() === b.replace(/[^\\/]*$/, '').toLowerCase();

/**
 * Мир для персонажа. Номер мира в игре не связан с номером персонажа: персонаж 0 может играть в мире 1
 * (issue #3, 12.12). Порядок: мир, выбранный игроком для этого персонажа (`chosen`, если он ещё есть в папке);
 * мир с тем же номером; единственный мир в папке. Несколько миров и ни один не подходит — null.
 * `worlds` — файлы миров в папке персонажа; null — список недоступен (тогда только мир с тем же номером).
 */
export function pickWorld(characterPath: string, worlds: string[] | null, chosen: string | null = null): string | null {
  const same = worldPathFor(characterPath);
  if (!worlds) return same;
  const has = (p: string | null) => !!p && worlds.some((w) => w.toLowerCase() === p.toLowerCase());
  if (chosen && sameFolder(chosen, characterPath) && has(chosen)) return chosen;
  if (has(same)) return worlds.find((w) => w.toLowerCase() === same!.toLowerCase())!;
  return worlds.length === 1 ? worlds[0] : null;
}

/**
 * Знания мира из открытого файла: из модели (блок разобран — можно править); если модель не запрошена
 * (лёгкое чтение для карты) или блок не разобран — из тела блока, только для чтения.
 */
export function worldKnowledgeOf(opened: OpenedSave): { knowledge: KnowledgeBlock; editable: boolean } | null {
  const body = opened.model ? bodyOf(opened.model, 'world_knowledge', 'knowledge') : undefined;
  if (body) return { knowledge: knowledgeFromModel(stripKind(body)), editable: true };
  const raw = opened.payloads.world_knowledge;
  const knowledge = raw ? knowledgeFromPayload(raw) : null;
  return knowledge ? { knowledge, editable: false } : null;
}

export function worldDocument(path: string, opened: OpenedSave): WorldDocument {
  if (!opened.model) throw new Error('unreadable|no world model');
  const k = worldKnowledgeOf(opened);
  if (!k) throw new Error('world-unreadable|no world_knowledge');
  let name = '?';
  const meta = opened.payloads.world_metadata;
  try { if (meta) name = readLenString(meta, NAME_AT).value; } catch { /* имя — только для показа */ }
  const reason = opened.problems.find(([n]) => n === 'world_knowledge')?.[1];
  return {
    path,
    sha256: opened.sha256,
    model: opened.model,
    knowledge: k.knowledge,
    base: k.knowledge,
    name,
    readOnly: k.editable ? null : `world_knowledge: ${reason ?? 'not parsed'}`,
  };
}

/** Знания мира изменены по сравнению с файлом. */
export function worldChanged(doc: WorldDocument): boolean {
  return JSON.stringify(doc.knowledge) !== JSON.stringify(doc.base);
}

/** Новая модель файла мира: меняются только знания мира, остальные блоки — как в файле. */
export function saveWorld(doc: WorldDocument): SaveModel {
  if (doc.readOnly) throw new Error(`doc-read-only|${doc.readOnly}`);
  return withBody(doc.model, 'world_knowledge', { kind: 'knowledge', ...knowledgeToModel(doc.knowledge) });
}
