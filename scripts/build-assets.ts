// Отбор ассетов игры для интерфейса: PNG -> WebP (качество 90, альфа сохраняется) + шрифты.
// Пишет src/assets/{ui,skills,fonts}/* и src/assets/manifest.json. Игровые файлы только читаются.
import { copyFileSync, cpSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { SkillNodeDef } from '../src/core/data/types';
import { FONTS, type Texture } from './lib/asset-select';
import { uiSkillJobs } from './lib/asset-jobs';
import { ImageQueue } from './lib/images';
import { ASSETS as GAME_ASSETS, OUT_ASSETS as FINAL, OUT_DATA } from './lib/paths';

const OUT = FINAL + '.tmp'; // генерируем во временную папку и в конце подменяем свои папки

const gameManifest = JSON.parse(readFileSync(join(GAME_ASSETS, 'manifest.json'), 'utf8')) as { textures: Texture[] };

rmSync(OUT, { recursive: true, force: true });
for (const d of ['ui', 'skills', 'fonts']) mkdirSync(join(OUT, d), { recursive: true });

// Список картинок — общий с первым запуском программы (scripts/lib/asset-jobs.ts); сжатие — одним вызовом `ens image`.
const nodes = JSON.parse(readFileSync(join(OUT_DATA, 'skilltree.json'), 'utf8')) as SkillNodeDef[];
const { jobs, ui, skills } = uiSkillJobs(gameManifest.textures, nodes);
const images = new ImageQueue();
for (const j of jobs) images.add({ src: join(GAME_ASSETS, j.src), out: join(OUT, j.out), contain: j.contain, quality: j.quality, alphaQuality: j.alphaQuality });
const skillFiles = new Set(jobs.filter((j) => j.out.startsWith('skills/')).map((j) => j.out)).size;

const fonts: Record<string, string> = {};
for (const [key, file] of Object.entries(FONTS)) {
  const ext = file.slice(file.lastIndexOf('.'));
  fonts[key] = `fonts/${key}${ext}`;
  copyFileSync(join(GAME_ASSETS, 'fonts', file), join(OUT, fonts[key]));
}

images.run();
writeFileSync(join(OUT, 'manifest.json'), JSON.stringify({ ui, skills, fonts }, null, 1));
// Подменяем только свои папки: items/ (build-item-icons.ts) и map/ (build-map*.ts) не трогаем и не двигаем —
// их могут держать открытыми другие программы (dev-сервер), и перенос всей папки assets тогда падает.
mkdirSync(FINAL, { recursive: true });
for (const d of ['ui', 'skills', 'fonts']) {
  rmSync(join(FINAL, d), { recursive: true, force: true });
  try {
    renameSync(join(OUT, d), join(FINAL, d));
  } catch {
    cpSync(join(OUT, d), join(FINAL, d), { recursive: true });
  }
}
copyFileSync(join(OUT, 'manifest.json'), join(FINAL, 'manifest.json'));
rmSync(OUT, { recursive: true, force: true });
console.log(`ui ${Object.keys(ui).length}, навыков ${Object.keys(skills).length} (файлов ${skillFiles}), шрифтов ${Object.keys(fonts).length}`);
