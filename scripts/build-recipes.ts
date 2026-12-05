// Только рецепты (src/data/recipes.json) — без пересборки остальных каталогов; то же делает build-data.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { ASSETS, DUMP, LOCA, OUT_DATA } from './lib/paths';
import { folderSource } from './lib/folder-source';
import { buildRecipes } from './lib/recipe-data';

const data = buildRecipes(folderSource(DUMP, LOCA, ASSETS));
const out = join(OUT_DATA, 'recipes.json');
writeFileSync(out, JSON.stringify(data));
console.log(`recipes.json: ${data.recipes.length} рецептов, ${data.flags.length} флагов, ${data.stations.length} станций`);
