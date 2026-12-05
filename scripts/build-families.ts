// Только семейства предметов (src/data/item-families.json) — без пересборки остальных каталогов; то же делает build-data.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { ASSETS, DUMP, LOCA, OUT_DATA } from './lib/paths';
import { folderSource } from './lib/folder-source';
import { buildItemFamilies } from './lib/item-family-data';

const data = buildItemFamilies(folderSource(DUMP, LOCA, ASSETS));
const out = join(OUT_DATA, 'item-families.json');
writeFileSync(out, JSON.stringify(data));
console.log(`item-families.json: ${data.families.length} семейств, ${Object.keys(data.items).length} предметов`);
