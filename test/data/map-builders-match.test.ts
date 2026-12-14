// Сборщики карты над папочным источником (MapSource) дают те же данные, что лежат в src/data: map.json и fast-travel.json.
// Картинки здесь не собираем (долго): их байты проверяются запуском scripts/build-map.ts и build-map-tiles.ts.
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { DUMP, EDITOR, LOCA, MAP } from '../../scripts/lib/paths';
import { buildFastTravel } from '../../scripts/lib/fast-travel-data';
import { buildMapData } from '../../scripts/lib/map-data';
import { mapFolderSource } from '../../scripts/lib/map-folder-source';
import type { MapData } from '../../src/core/data/map-types';

const has = existsSync(join(DUMP, 'TemplateResource')) && existsSync(join(LOCA, 'Ru_Ru.json')) && existsSync(join(MAP, 'world-baseheight-16bit-1280.png'));
const d = has ? describe : describe.skip;
const dataDir = join(EDITOR, 'src', 'data');
const read = (n: string) => readFileSync(join(dataDir, n), 'utf8');

d('сборщики карты на папочном источнике (нужна выгрузка игры и слои карты)', () => {
  const src = mapFolderSource(DUMP, LOCA, MAP);
  let map: MapData;

  it('map.json = эталон', async () => {
    map = await buildMapData(src, { ...JSON.parse(read('knowledge.json')), items: JSON.parse(read('items.json')) }, () => { throw new Error('картинок быть не должно'); }, () => {}, { skipImages: true });
    expect(JSON.stringify(map) === read('map.json')).toBe(true);
  }, 240_000);

  it('fast-travel.json = эталон (сборка берётся из файла)', async () => {
    const ref = JSON.parse(read('fast-travel.json')) as { build: number };
    const out = await buildFastTravel(src, JSON.parse(read('map.json')) as MapData, ref.build);
    // Эталон в рабочей копии может быть с CRLF (git на Windows).
    expect(JSON.stringify(out, null, 1) + '\n').toBe(read('fast-travel.json').replace(/\r\n/g, '\n'));
  }, 120_000);
});
