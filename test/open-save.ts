// Открытие сейвов в тестах: байты фикстуры разбирает то же ядро (WASM), что и в предпросмотре.
import type { Catalog } from '../src/core/data/catalog';
import { openBytes } from '../src/core/save/core';
import { characterDocument, CHARACTER_PAYLOADS, type CharacterDocument } from '../src/core/save/document';
import { worldDocument, WORLD_PAYLOADS, type WorldDocument } from '../src/core/save/world';

export async function openCharacter(bytes: Uint8Array, cat: Catalog, path = 'character0.ksd'): Promise<CharacterDocument> {
  return characterDocument(path, await openBytes(bytes, { payloads: CHARACTER_PAYLOADS }), cat);
}

export async function openWorld(path: string, bytes: Uint8Array): Promise<WorldDocument> {
  return worldDocument(path, await openBytes(bytes, { payloads: WORLD_PAYLOADS }));
}
