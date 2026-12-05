// Источник сборщиков карты в фоновом потоке окна: ресурсы и слои карты открытой игры у Rust-части
// (протокол gamedata: /each, /one, /names, /loca, /map/layer, /map/layers — src-tauri/src/game_data/app.rs).
import type { MapSource, Raster } from '../../scripts/lib/map-source';

/** Ресурсов за один запрос: у больших типов (шаблоны, чанки сцены) один ресурс — до нескольких мегабайт. */
const PAGE = 64;

async function ok(r: Response, what: string): Promise<Response> {
  if (!r.ok) throw new Error(`${what}: ${r.status} ${await r.text()}`);
  return r;
}

/** `step` — после каждого запроса (знак жизни и ход для полосы). */
export function protocolMapSource(base: string, step: () => void = () => {}): MapSource {
  const json = async (path: string) => {
    const v = await (await ok(await fetch(`${base}/${path}`), path)).json();
    step();
    return v;
  };
  const enc = encodeURIComponent;
  return {
    async each(type, prefix, fn) {
      for (let from = 0; ; ) {
        const page = (await json(`each/${enc(type)}?prefix=${enc(prefix ?? '')}&from=${from}&count=${PAGE}`)) as {
          total: number; taken?: number; names: string[]; docs: unknown[];
        };
        page.names.forEach((n, i) => fn(n, page.docs[i]));
        // Страница может быть короче PAGE (Rust ограничивает её объём); ресурсы, которые не разобрались
        // (файлы игры изменены модами), Rust пропускает — сдвиг на число взятых, а не вернувшихся.
        const taken = page.taken ?? page.names.length;
        from += taken;
        if (from >= page.total || taken === 0) return;
      }
    },
    one: (type, name) => json(`one/${enc(type)}/${enc(name)}`),
    names: (type) => json(`names/${enc(type)}`),
    loca: (lang) => json(`loca/${lang}`),
    async layer(path): Promise<Raster> {
      const r = await ok(await fetch(`${base}/map/layer/${path.split('/').map(enc).join('/')}`), path);
      const num = (k: string) => Number(r.headers.get(k));
      const [width, height, channels, bits] = [num('x-width'), num('x-height'), num('x-channels'), num('x-bits')];
      const buf = await r.arrayBuffer();
      step();
      if (bits === 16) {
        if (channels !== 1 || buf.byteLength !== width * height * 2) throw new Error(`${path}: размер слоя не сходится`);
        // Значения u16 little-endian (Windows — тоже little-endian, читаем как есть).
        return { width, height, channels: 1, bits: 16, data: new Uint16Array(buf) };
      }
      if (![1, 3, 4].includes(channels) || buf.byteLength !== width * height * channels) throw new Error(`${path}: размер слоя не сходится`);
      return { width, height, channels: channels as 1 | 3 | 4, data: new Uint8Array(buf) };
    },
    layerNames: (dir) => json(`map/layers/${enc(dir)}`),
  };
}
