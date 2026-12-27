// Сейв мира: команды Tauri `world_chests` (src-tauri/src/world_commands.rs) и общая запись слота `save_write_slot` (saves.rs).
// Разбор, проверки и запись — в ядре (ens-save::world, ens-save::io::write_bytes); здесь только типы ответа.
import { invoke } from '@tauri-apps/api/core';
import type { KnownItem, SaveModel } from '../../core/save/model.gen';
import type { SaveWrite } from '../../platform/types';

export type WorldItem = {
  slot: number;
  id: number;
  count: number;
  flags: number;
  /** Уровень (есть только у записи с уровнем). */
  level: number | null;
  /** Запись целиком — та же модель, что у предметов персонажа. */
  item: KnownItem;
};

export type WorldChest = {
  /** Смещение префаба в теле entity_chunk00 — адрес сундука для правки. */
  at: number;
  prefab: number;
  capacity: number;
  items: WorldItem[];
  /** Название, которое игрок дал сундуку в игре; null — без названия. */
  name?: string | null;
  /** Причина «только чтение»; null — правка на месте разрешена. */
  readOnly: string | null;
  /** Во что сундук можно улучшить, по порядку; пусто — не улучшается. */
  upgrades: { prefab: number; capacity: number }[];
  /** Зачарованный вариант (магический сундук того же размера) и его улучшения; null — не зачаровывается. */
  enchant: { prefab: number; capacity: number; upgrades: { prefab: number; capacity: number }[] } | null;
};

export type WorldView = {
  name: string | null;
  chests: WorldChest[];
  /** Почему сундуки не прочитаны; null — прочитаны. */
  problem: string | null;
  /** Сколько записей похожи на сундук, но не прочитаны (незнакомый предмет, мод, новый патч): их не показываем и не меняем. */
  unread?: number;
};

export type WorldOpened = WorldView & { sha256: string };

export type WorldEdit =
  | { kind: 'count'; chest: number; prefab: number; slot: number; item: number; count: number }
  | { kind: 'level'; chest: number; prefab: number; slot: number; item: number; level: number }
  /** Содержимое сундука целиком: before — как было при открытии (сверяется с файлом), after — после правки. */
  | { kind: 'chest'; chest: number; prefab: number; before: KnownItem[]; after: KnownItem[] }
  /** Улучшить сундук до `to` (сундук дальше по цепочке; содержимое остаётся). */
  | { kind: 'upgrade'; chest: number; prefab: number; to: number }
  | { kind: 'rename'; name: string }
  | { kind: 'flameLevel'; level: number };

/** Мир слота для общей записи «Сохранить»: модель (рецепты мира) — если правилась, и правки сундуков/имени. */
export type WorldSlotWrite = { path: string; expectSha: string; model: SaveModel | null; edits: WorldEdit[] };
export type SlotWritten = { backup: string; worldBackup: string; sha256: string; worldSha256: string; model: SaveModel; worldModel: SaveModel };

export type WorldApi = {
  chests(path: string): Promise<WorldOpened>;
  /** Персонаж и мир одной записью (команда `save_write_slot`): не вышло — ни один файл не меняется. */
  writeSlot(character: SaveWrite, world: WorldSlotWrite): Promise<SlotWritten>;
};

export const tauriWorldApi: WorldApi = {
  chests: (path) => invoke<WorldOpened>('world_chests', { path }),
  writeSlot: (character, world) => invoke<SlotWritten>('save_write_slot', {
    character: { path: character.path, expectSha256: character.expectSha, model: character.model, revealFog: !!character.revealFog },
    world: { path: world.path, expectSha256: world.expectSha, model: world.model, edits: world.edits },
  }),
};
