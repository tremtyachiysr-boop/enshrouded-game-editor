// Выгрузка всех текстов программы (ru и en) плоским JSON — основа для перевода: tsx scripts/export-i18n.ts <папка>
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { baseTexts } from '../src/i18n/base';

const dir = process.argv[2] ?? '.';
mkdirSync(dir, { recursive: true });
for (const l of ['ru', 'en'] as const) writeFileSync(join(dir, `${l}.json`), `${JSON.stringify(baseTexts(l), null, 1)}\n`);
console.log(Object.keys(baseTexts('en')).length);
