// Доступ к блокам модели файла по имени.
import type { OpenedSave } from '../../platform/types';
import type { Block, Body, SaveModel } from './model.gen';

export const blockOf = (model: SaveModel, name: string): Block | undefined => model.blocks.find((b) => b.name === name);

/** Тело блока, разобранное ядром как `kind`; иначе undefined. */
export function bodyOf<K extends Body['kind']>(model: SaveModel, name: string, kind: K): Extract<Body, { kind: K }> | undefined {
  const body = blockOf(model, name)?.body;
  return body && body.kind === kind ? (body as Extract<Body, { kind: K }>) : undefined;
}

/** Модель с заменённым телом блока; остальные блоки — те же объекты. */
export function withBody(model: SaveModel, name: string, body: Body): SaveModel {
  return { ...model, blocks: model.blocks.map((b) => (b.name === name ? { ...b, body } : b)) };
}

/** Почему блок не разобран: причина от ядра или общее пояснение. */
export function opaqueReason(opened: OpenedSave, name: string): string {
  const found = opened.problems.find(([n]) => n === name);
  return `${name}: ${found ? found[1] : 'not parsed'}`;
}

/** Тело блока без поля вида (`kind`): то, что лежит в самой записи модели. */
export function stripKind<T extends { kind: string }>(body: T): Omit<T, 'kind'> {
  const { kind: _kind, ...rest } = body;
  return rest;
}
