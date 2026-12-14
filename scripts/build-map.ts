// Режим «Карта»: данные src/data/map.json и ассеты src/assets/map/* (фон, границы регионов, иконки).
// Запуск: npx tsx scripts/build-map.ts  (детерминированный; игровые файлы только читаются).
// Сама сборка — scripts/lib/map-data.ts (над MapSource, без node:*); здесь только папки, кэш сущностей и запись файлов.
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { buildMapData } from './lib/map-data';
import { loadEntitiesCached } from './lib/map-entities-cache';
import { mapFolderSource } from './lib/map-folder-source';
import { loadHeights } from './lib/map-background';
import { queueSink } from './lib/map-sink';
import { DUMP, LOCA, MAP as LAYERS, OUT_ASSETS, OUT_DATA } from './lib/paths';

const src = mapFolderSource(DUMP, LOCA, LAYERS);
const knowledge = JSON.parse(readFileSync(join(OUT_DATA, 'knowledge.json'), 'utf8'));
knowledge.items = JSON.parse(readFileSync(join(OUT_DATA, 'items.json'), 'utf8'));
// папку целиком не стираем: в ней лежат плитки tiles/ (их строит scripts/build-map-tiles.ts, долго)
rmSync(join(OUT_ASSETS, 'map', 'icons'), { recursive: true, force: true });
mkdirSync(join(OUT_ASSETS, 'map', 'icons'), { recursive: true });
const entities = await loadEntitiesCached(src, DUMP, LAYERS, await loadHeights(src));
const { sink, queue } = queueSink(OUT_ASSETS);
const data = await buildMapData(src, knowledge, sink, console.log, { entities });
queue.run();
writeFileSync(join(OUT_DATA, 'map.json'), JSON.stringify(data));
