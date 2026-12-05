// Мир до записи: проверка имени (как в ядре) и поиск предмета по всем сундукам.
import type { Catalog } from '../../core/data/catalog';
import type { WorldChest, WorldItem } from './world-api';

/** Предел длины имени мира в байтах UTF-8 (как NAME_MAX_BYTES в ens-save::world). */
export const NAME_MAX_BYTES = 30;

export const itemKey = (chest: number, slot: number) => `${chest}:${slot}`;

/** Проверка имени мира, как в ядре; null — годится. */
export function nameProblem(name: string): 'empty' | 'spaces' | 'long' | 'control' | null {
  if (!name) return 'empty';
  if (name.trim() !== name) return 'spaces';
  if (new TextEncoder().encode(name).length > NAME_MAX_BYTES) return 'long';
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f-\u009f]/.test(name)) return 'control';
  return null;
}

export type Hit = { chest: WorldChest; index: number; item: WorldItem };

/** Поиск предмета по всем сундукам: по названию (нужный язык) и отладочному имени. Записи с количеством 0 —
 *  пустые ячейки (как в инвентаре), их не ищем. */
export function searchWorld(chests: WorldChest[], query: string, nameOf: (id: number) => string, cat: Catalog): Hit[] {
  const q = query.trim().toLowerCase();
  if (!q) return [];
  const hits: Hit[] = [];
  chests.forEach((chest, index) => {
    for (const item of chest.items) {
      if (item.count <= 0) continue;
      const hay = `${nameOf(item.id)} ${cat.items.get(item.id)?.debugName ?? ''}`.toLowerCase();
      if (hay.includes(q)) hits.push({ chest, index, item });
    }
  });
  return hits;
}

/** Сколько всего предмета в найденном (сумма количеств). */
export const totalOf = (hits: Hit[]) => hits.reduce((n, h) => n + h.item.count, 0);
