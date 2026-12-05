// Сборка «ресурсы из игры»: замена src/ui/map/map-assets.ts (подменяет vite.config.ts). Фон, границы и значки
// карты рисуются из игры при первом запуске и лежат в кэше (`map/`), а не в exe.
import { mapIcon } from './assets-cache';
import { GAMEDATA_BASE } from './protocol';
import { presentTiles } from './tile-set';
export { subscribeTiles, tilesVersion } from './tile-set';

export const worldUrl = `${GAMEDATA_BASE}/cache/map/world.webp`;
export const bordersUrl = `${GAMEDATA_BASE}/cache/map/borders.webp`;
export const iconUrl = mapIcon;
/** Сторона фона карты, пикселей (world.webp / borders.webp). */
export const MAP_PX = 2560;

/** Плитки детализации: уровень = метров на пиксель (2 или 1), плитка 1024 px. Рисуются в фоне после запуска
 *  (src/boot/tiles.ts); ещё нет плитки — undefined (виден общий фон). */
export const TILE_PX = 1024;
export const tileUrl = (level: 1 | 2, col: number, row: number): string | undefined => {
  const rel = `map/tiles/${level}/${col}_${row}.webp`;
  return presentTiles.has(rel) ? `${GAMEDATA_BASE}/cache/${rel}` : undefined;
};
