// Точки приземления при быстром перемещении к шпилям -> src/data/fast-travel.json.
// Запуск: npx tsx scripts/build-fast-travel.ts  (детерминированный; игровые файлы только читаются).
// Правила и пояснения — scripts/lib/fast-travel-data.ts (над MapSource, без node:*); здесь только папки и запись файла.
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { buildFastTravel } from './lib/fast-travel-data';
import { mapFolderSource } from './lib/map-folder-source';
import { DUMP, LOCA, MAP as LAYERS, OUT_DATA, steamBuild } from './lib/paths';
import type { MapData } from '../src/core/data/map-types';

const map = JSON.parse(readFileSync(join(OUT_DATA, 'map.json'), 'utf8')) as MapData;
const out = await buildFastTravel(mapFolderSource(DUMP, LOCA, LAYERS), map, steamBuild(), console.log);
writeFileSync(join(OUT_DATA, 'fast-travel.json'), JSON.stringify(out, null, 1) + '\n');
console.log(`fast-travel.json: ${Object.keys(out.points).length} точек, сборка ${out.build}`);
