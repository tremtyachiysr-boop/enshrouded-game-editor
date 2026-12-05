// Плитки подробной карты, которые уже есть в кэше (пути `map/tiles/<уровень>/<x>_<y>.webp`).
// Заполняет src/boot/tiles.ts (при запуске и по мере фоновой отрисовки), читает map-assets-cache.ts;
// карта подписана на изменения (новая плитка видна сразу).
export const presentTiles = new Set<string>();

let version = 0;
const listeners = new Set<() => void>();

export function addTile(rel: string): void {
  if (presentTiles.has(rel)) return;
  presentTiles.add(rel);
  version++;
  for (const l of listeners) l();
}

export const tilesVersion = (): number => version;
export function subscribeTiles(fn: () => void): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}
