// Плитки фона карты для приближения: map/tiles/{2|1}/{col}_{row}.webp (1024×1024 px). Без node:* — работает и в фоновом потоке окна.
//   уровень 2: 2 м/пикс, сетка 5×5 (плитка = 2048 м); уровень 1: 1 м/пикс, сетка 10×10 (плитка = 1024 м).
//   col 0 = запад (x0 = col·размер), row 0 = север (zTop = 10240 − row·размер).
// Каждая плитка рендерится окном с запасом 64 м со всех сторон и обрезается -> размытия и тени крон на стыках те же, что внутри;
// шум зависит только от мировых координат, поэтому швов нет и результат детерминирован.
// Node-оболочка — scripts/build-map-tiles.ts (параллельно по ядрам, worker_threads); здесь рендер в одном потоке.
import { halveDetail, loadBackgroundInput, loadDetail1m, loadWorldLayers, renderWindow, type WorldLayers } from './map-background';
import type { Entities } from './map-entities';
import type { ImageSink, MapSource } from './map-source';
import { crop } from './raster';

export const MAP_SIZE = 10240, TILE_PX = 1024, MARGIN_M = 64;
export type TileLevel = { id: 1 | 2; mpp: number; grid: number };
export const TILE_LEVELS: TileLevel[] = [{ id: 2, mpp: 2, grid: 5 }, { id: 1, mpp: 1, grid: 10 }];
export const TILE_QUALITY = 88;

/** Контекст рендера плиток: слои мира, сущности, текстуры — готовится один раз. */
export type TileContext = { layers: WorldLayers };

/** Готовит контекст. detail — уже прочитанный DetailHeight 1 м и его половина (общие для потоков), иначе читается здесь (~100 МБ). */
export async function prepareTileContext(
  src: MapSource,
  opts: { entities?: Entities; detail?: { full: Uint8Array; half: Uint8Array } } = {},
): Promise<TileContext> {
  let detail = opts.detail;
  if (!detail) {
    const full = await loadDetail1m(src);
    detail = { full, half: halveDetail(full) };
  }
  return { layers: await loadWorldLayers(src, await loadBackgroundInput(src), detail, opts.entities) };
}

/** Пиксели одной плитки (RGB 1024², строка 0 = север). */
export function renderTile(ctx: TileContext, level: 1 | 2, col: number, row: number): { data: Uint8Array; width: number; height: number; channels: 3 } {
  const lv = TILE_LEVELS.find((l) => l.id === level);
  if (!lv) throw new Error(`нет уровня плиток ${level}`);
  const span = TILE_PX * lv.mpp, mg = MARGIN_M / lv.mpp, N = TILE_PX + 2 * mg;
  const rgb = renderWindow(ctx.layers, { x0: col * span - MARGIN_M, zTop: MAP_SIZE - row * span + MARGIN_M, span: N * lv.mpp, N });
  return { data: crop(rgb, N, N, 3, mg, mg, TILE_PX, TILE_PX), width: TILE_PX, height: TILE_PX, channels: 3 };
}

export const tileRel = (level: number, col: number, row: number) => `map/tiles/${level}/${col}_${row}.webp`;

/** Все плитки уровней (по умолчанию оба) в одном потоке: рендер -> sink. onProgress(готово, всего). */
export async function renderTiles(
  src: MapSource,
  sink: ImageSink,
  opts: { levels?: (1 | 2)[]; quality?: number; entities?: Entities; ctx?: TileContext; onProgress?: (done: number, total: number) => void } = {},
): Promise<void> {
  const levels = TILE_LEVELS.filter((l) => !opts.levels || opts.levels.includes(l.id));
  const ctx = opts.ctx ?? await prepareTileContext(src, { entities: opts.entities });
  const total = levels.reduce((n, l) => n + l.grid * l.grid, 0);
  let done = 0;
  for (const l of levels) for (let row = 0; row < l.grid; row++) for (let col = 0; col < l.grid; col++) {
    await sink(tileRel(l.id, col, row), renderTile(ctx, l.id, col, row), opts.quality ?? TILE_QUALITY, 0);
    opts.onProgress?.(++done, total);
  }
}

