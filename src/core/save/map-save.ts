// Лёгкое чтение прогресса для «живой» карты: только знания игрока и туман войны (персонаж) и знания мира.
// Ничего не пишет; используется, когда игра пересохранила слот, пока открыт режим «Карта».
import type { OpenedSave } from '../../platform/types';
import { knowledgeFromModel, type KnowledgeBlock } from './knowledge-view';
import { bodyOf, stripKind } from './model-access';
import { worldKnowledgeOf } from './world';

const FOG_SIDE = 1280;
const FOG_HEADER = 13;

/** Тела блоков, которые нужны карте от файла персонажа и от файла мира. */
export const PROGRESS_PAYLOADS = ['fogofwar'];
export const WORLD_KNOWLEDGE_PAYLOADS = ['world_knowledge'];

/** Туман войны из распакованного блока fogofwar: 1280×1280 байт без заголовка; иной размер — null. */
export function fogFromPayload(p: Uint8Array | undefined): Uint8Array | null {
  return p && p.length === FOG_HEADER + FOG_SIDE * FOG_SIDE ? p.subarray(FOG_HEADER) : null;
}

let allOpen: Uint8Array | null = null;
/** Туман, открытый целиком (255 везде), — вид карты после «Открыть всю карту» до записи. Один общий массив: не менять. */
export function openFog(): Uint8Array {
  allOpen ??= new Uint8Array(FOG_SIDE * FOG_SIDE).fill(255);
  return allOpen;
}

/** Весь туман уже открыт (каждая клетка 255). */
export function fogAllOpen(fog: Uint8Array): boolean {
  for (const b of fog) if (b !== 255) return false;
  return true;
}

export function characterProgress(opened: OpenedSave): { knowledge: KnowledgeBlock; fog: Uint8Array | null } {
  const body = opened.model ? bodyOf(opened.model, 'player_knowledge', 'knowledge') : undefined;
  if (!body) throw new Error('unreadable|player_knowledge not parsed');
  return { knowledge: knowledgeFromModel(stripKind(body)), fog: fogFromPayload(opened.payloads.fogofwar) };
}

export function worldProgress(opened: OpenedSave): KnowledgeBlock | null {
  return worldKnowledgeOf(opened)?.knowledge ?? null;
}
