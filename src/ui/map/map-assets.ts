import { mapIcon } from '../assets/bundled';

// URL ассетов карты (строит scripts/build-map.ts в src/assets/map).
const urls = import.meta.glob('../../assets/map/**/*.webp', { eager: true, query: '?url', import: 'default' }) as Record<string, string>;

export const worldUrl = urls['../../assets/map/world.webp']!;
export const bordersUrl = urls['../../assets/map/borders.webp']!;
export const iconUrl = mapIcon;
/** Сторона фона карты, пикселей (world.webp / borders.webp). */
export const MAP_PX = 2560;

/** Плитки детализации (строит scripts/build-map-tiles.ts): уровень = метров на пиксель (2 или 1), плитка 1024 px.
 *  col 0 — запад, row 0 — север. Нет файла — undefined (плитки ещё не собраны). */
export const TILE_PX = 1024;
/** Набор плиток меняется (сборка «из игры» дорисовывает их в фоне); здесь плитки вшиты — не меняется. */
export const subscribeTiles = (_fn: () => void): (() => void) => () => {};
export const tilesVersion = (): number => 0;
export const tileUrl = (level: 1 | 2, col: number, row: number): string | undefined =>
  urls[`../../assets/map/tiles/${level}/${col}_${row}.webp`];
