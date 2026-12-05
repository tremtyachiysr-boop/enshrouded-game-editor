// Иконки предметов: <debugName>_icon.png из выгрузки игры -> WebP 128x128 в src/assets/items/<itemId>.webp
// + src/assets/items/index.json (itemId -> файл). Игровые файлы только читаются.
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { ItemDef } from '../src/core/data/types';
import type { Texture } from './lib/asset-select';
import { runImages } from './lib/images';
import { itemIconJobs } from './lib/asset-jobs';
import { ASSETS as GAME_ASSETS, OUT_ASSETS, OUT_DATA } from './lib/paths';

const OUT = join(OUT_ASSETS, 'items');

const game = JSON.parse(readFileSync(join(GAME_ASSETS, 'manifest.json'), 'utf8')) as { textures: Texture[] };
const items = JSON.parse(readFileSync(join(OUT_DATA, 'items.json'), 'utf8')) as ItemDef[];

rmSync(OUT, { recursive: true, force: true });
mkdirSync(OUT, { recursive: true });

// Список иконок — общий с первым запуском программы (scripts/lib/asset-jobs.ts).
const { jobs, index } = itemIconJobs(game.textures, items);
// уменьшение «вписать в 128×128» (поля прозрачные) и WebP — одним вызовом `ens image` на все иконки
runImages(jobs.map((j) => ({ src: join(GAME_ASSETS, j.src), contain: j.contain, out: join(OUT_ASSETS, j.out), quality: j.quality, alphaQuality: j.alphaQuality })));
writeFileSync(join(OUT, 'index.json'), JSON.stringify(index));
console.log(`иконок ${jobs.length} из ${items.length} предметов`);
