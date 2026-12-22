// Названия из игры на остальных языках -> src/data/loca.<код>.json (после build-data, build-map, build-fast-travel).
// Логика — scripts/lib/lang-data.ts (та же, что при первом запуске программы).
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { LOCA, OUT_DATA as OUT } from './lib/paths';
import { buildLangFile, EXTRA_LANGS, pairTexts } from './lib/lang-data';

const read = (p: string) => JSON.parse(readFileSync(p, 'utf8'));
const data: Record<string, unknown> = {};
for (const f of readdirSync(OUT)) if (f.endsWith('.json') && !f.startsWith('loca.')) data[f] = read(join(OUT, f));
const texts = pairTexts(data);
const keys = Object.keys(read(join(OUT, 'loca.en.json')));
const en = read(join(LOCA, 'En_Us.json'));
for (const l of EXTRA_LANGS) {
  const p = join(OUT, l.file);
  writeFileSync(p, JSON.stringify(buildLangFile(en, read(join(LOCA, `${l.game}.json`)), keys, texts)));
  console.log(`${l.file}: ${(statSync(p).size / 1024).toFixed(0)} КБ`);
}
console.log(`строк-пар: ${texts.size}, ключей: ${keys.length}`);
