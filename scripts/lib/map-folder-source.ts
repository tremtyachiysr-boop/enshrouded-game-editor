// Источник карты из папок: выгрузка `ens dump` + слои `ens map-layers` (PNG через png.ts) + строки `ens assets loca` (Node).
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { decodePng } from './png';
import type { MapSource, Raster } from './map-source';

export function mapFolderSource(dumpDir: string, locaDir: string, layersDir: string): MapSource {
  const loca = new Map<string, Record<string, string>>();
  const list = (dir: string, ext: string) => readdirSync(dir).filter((n) => n.endsWith(ext)).sort();
  return {
    async each(type, prefix, fn) {
      const dir = join(dumpDir, type);
      for (const name of list(dir, '.json')) {
        if (prefix && !name.startsWith(prefix)) continue;
        fn(name, JSON.parse(readFileSync(join(dir, name), 'utf8')));
      }
    },
    async one(type, name) {
      return JSON.parse(readFileSync(join(dumpDir, type, name), 'utf8'));
    },
    async names(type) {
      return list(join(dumpDir, type), '.json');
    },
    async loca(lang) {
      let l = loca.get(lang);
      if (!l) loca.set(lang, (l = JSON.parse(readFileSync(join(locaDir, `${lang}.json`), 'utf8'))));
      return l!;
    },
    async layer(path): Promise<Raster> {
      const png = decodePng(readFileSync(join(layersDir, `${path}.png`)));
      if (png.depth === 16) {
        if (png.channels !== 1) throw new Error(`слой ${path}: 16 бит поддержаны только для серого`);
        return { width: png.width, height: png.height, channels: 1, data: png.data as Uint16Array, bits: 16 };
      }
      if (png.channels === 2) throw new Error(`слой ${path}: серый с альфой не поддержан`);
      return { width: png.width, height: png.height, channels: png.channels, data: png.data as Uint8Array };
    },
    async layerNames(dir) {
      return list(join(layersDir, dir), '.png').map((n) => n.slice(0, -4));
    },
  };
}
