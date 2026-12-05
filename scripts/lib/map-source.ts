// Источник данных для сборщиков карты (без node:*): выгрузка игры + слои карты. Папочная реализация — map-folder-source.ts (Node),
// оконная — данные от программы (фоновый поток). Картинки отдаются через ImageSink.

/** Растр слоя: 8 бит на канал (Uint8Array) либо 16 бит (серый, значения u16, не байты big-endian). Строка 0 сверху. */
export type Raster =
  | { width: number; height: number; channels: 1 | 3 | 4; data: Uint8Array }
  | { width: number; height: number; channels: 1; data: Uint16Array; bits: 16 };

export interface MapSource {
  /** Все ресурсы типа по одному (порядок — по имени файла), prefix — фильтр по началу имени файла. Ресурс живёт только внутри fn. */
  each(type: string, prefix: string | undefined, fn: (name: string, doc: any) => void): Promise<void>;
  /** Один ресурс по имени файла выгрузки (`<guid>_<хеш>_<часть>.json`). */
  one(type: string, name: string): Promise<any>;
  /** Имена файлов типа (для поиска по префиксу guid), по порядку. */
  names(type: string): Promise<string[]>;
  loca(lang: 'Ru_Ru' | 'En_Us'): Promise<Record<string, string>>;
  /** Слой карты, путь без `.png`: `world-baseheight-16bit-1280`, `world-fogzone-R-1280`, `world-detailshade-2560`,
   *  `world-water-1280`, `detail-1m/<x>_<row>`, `materials/<имя>`, `icons/<имя>`. */
  layer(path: string): Promise<Raster>;
  /** Имена в подпапке слоёв (`icons`, `materials`, `detail-1m`) без `.png`, по алфавиту. */
  layerNames(dir: string): Promise<string[]>;
}

/** Куда класть картинку: rel — путь в кэше/assets (`map/world.webp`, `map/icons/x.webp`, `map/tiles/1/3_4.webp`).
 *  alphaQuality имеет смысл только для 4 каналов. */
export type ImageSink = (
  rel: string,
  px: { data: Uint8Array; width: number; height: number; channels: 1 | 3 | 4 },
  quality: number,
  alphaQuality: number,
) => void | Promise<void>;

/** Первый канал 8-битного слоя (серый слой; у `detail-1m` красный канал тройного RGB). size — ожидаемая сторона квадрата. */
export function gray8Of(r: Raster, size: number, what = 'слой'): Uint8Array {
  if ('bits' in r || !(r.data instanceof Uint8Array)) throw new Error(`${what}: ожидались 8 бит на канал`);
  if (r.width !== size || r.height !== size) throw new Error(`${what}: размер ${r.width}×${r.height}, а нужен ${size}×${size}`);
  if (r.channels === 1) return r.data;
  const n = r.width * r.height, out = new Uint8Array(n);
  for (let i = 0; i < n; i++) out[i] = r.data[i * r.channels]!;
  return out;
}

/** Серый слой 16 бит (высоты). */
export function gray16Of(r: Raster, size: number, what = 'слой'): Uint16Array {
  if (!('bits' in r)) throw new Error(`${what}: ожидался серый с 16 битами`);
  if (r.width !== size || r.height !== size) throw new Error(`${what}: размер ${r.width}×${r.height}, а нужен ${size}×${size}`);
  return r.data;
}

/** RGB 8 бит (как png.rgb8: альфа отбрасывается, серый раскрывается). */
export function rgb8Of(r: Raster): Uint8Array {
  if ('bits' in r) throw new Error('слой: ожидались 8 бит на канал');
  if (r.channels === 3) return r.data;
  const n = r.width * r.height, d = r.data, c = r.channels, out = new Uint8Array(n * 3);
  for (let i = 0; i < n; i++) {
    out[i * 3] = d[i * c]!;
    out[i * 3 + 1] = d[i * c + (c === 4 ? 1 : 0)]!;
    out[i * 3 + 2] = d[i * c + (c === 4 ? 2 : 0)]!;
  }
  return out;
}
