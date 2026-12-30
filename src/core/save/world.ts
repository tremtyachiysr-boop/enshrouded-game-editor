// Документ сейва мира (worldN.ksd): только то, что нужно редактору — знания мира и имя.
import type { OpenedSave } from '../../platform/types';
import { forFile, knowledgeFromModel, knowledgeFromPayload, knowledgeToModel, sameKnowledge, type KnowledgeBlock } from './knowledge-view';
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
  /** Уровень Пламени мира (его показывает и проверяет игра у алтаря); null — не прочитан, менять нельзя. */
  flame: number | null;
  /** Уровень Пламени мира, как он лежит в файле. */
  flameBase: number | null;
  /** Причина «только чтение» (ядро не разобрало блок знаний мира); null — можно сохранять. */
  readOnly: string | null;
};

/** Тела блоков, которые нужно запросить при открытии мира. */
export const WORLD_PAYLOADS = ['world_metadata', 'world_knowledge'];
/** world_metadata: имя мира — «u32 длина + UTF-8» со смещения 57. */
const NAME_AT = 57;
/** world_metadata: уровень Пламени мира — u32 прямо перед длиной имени (сверено по сейвам: растёт 1 → 6 с игрой). */
const FLAME_AT = NAME_AT - 4;
/** Уровни Пламени в игре: 1..11. */
export const WORLD_FLAME_MAX = 11;

/** Уровень Пламени мира из тела world_metadata; null — не читается. */
export function readWorldFlame(meta: Uint8Array | undefined): number | null {
  if (!meta || meta.length < FLAME_AT + 4) return null;
  const v = new DataView(meta.buffer, meta.byteOffset, meta.byteLength).getUint32(FLAME_AT, true);
  return v >= 1 && v <= WORLD_FLAME_MAX ? v : null;
}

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
 * (issue #3, 12.12). Порядок: мир, выбранный игроком для этого персонажа (`chosen`, если он ещё есть в списке —
 * в том числе из другой папки сейвов: игра пускает персонажа Steam в локальный мир, 22.12); мир с тем же номером
 * в папке персонажа; единственный мир в папке персонажа. Иначе — null (мир выбирает игрок).
 * `worlds` — файлы миров (своя папка и другие папки сейвов); null — список недоступен (тогда только мир с тем же номером).
 */
export function pickWorld(characterPath: string, worlds: string[] | null, chosen: string | null = null): string | null {
  const same = worldPathFor(characterPath);
  if (!worlds) return same;
  const has = (p: string | null) => !!p && worlds.some((w) => w.toLowerCase() === p.toLowerCase());
  if (chosen && has(chosen)) return chosen;
  if (has(same)) return worlds.find((w) => w.toLowerCase() === same!.toLowerCase())!;
  const own = worlds.filter((w) => sameFolder(w, characterPath));
  return own.length === 1 ? own[0] : null;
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
  const flame = readWorldFlame(meta);
  const reason = opened.problems.find(([n]) => n === 'world_knowledge')?.[1];
  return {
    path,
    sha256: opened.sha256,
    model: opened.model,
    knowledge: k.knowledge,
    base: k.knowledge,
    name,
    flame,
    flameBase: flame,
    readOnly: k.editable ? null : `world_knowledge: ${reason ?? 'not parsed'}`,
  };
}

/** Знания мира изменены по сравнению с файлом. */
export function worldChanged(doc: WorldDocument): boolean {
  return !sameKnowledge(doc.knowledge, doc.base);
}

/** Новая модель файла мира: меняются только знания мира, остальные блоки — как в файле. */
export function saveWorld(doc: WorldDocument): SaveModel {
  const file = `файл мира ${doc.path.split(/[\\/]/).pop() ?? doc.path}`;
  if (doc.readOnly) throw new Error(`doc-read-only|${file}; блок ${doc.readOnly}`);
  let k: ReturnType<typeof knowledgeToModel>;
  // записи, которые есть в файле, — на их местах в файле (ядро не даёт менять их порядок)
  const orig = bodyOf(doc.model, 'world_knowledge', 'knowledge');
  try { k = knowledgeToModel(forFile(doc.knowledge, orig ? knowledgeFromModel(stripKind(orig)) : null)); } catch (e) { throw new Error(`edit-invalid|${file}; блок world_knowledge: ${e instanceof Error ? e.message : String(e)}`); }
  return withBody(doc.model, 'world_knowledge', { kind: 'knowledge', ...k });
}
