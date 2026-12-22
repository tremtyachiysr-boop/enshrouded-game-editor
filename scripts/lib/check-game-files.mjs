// Проверка выпуска «1.0»: в exe нет материалов игры (их программа берёт из установленной игры при первом запуске).
// Страница (dist/) вшивается в exe сжатой, поэтому её проверяем по папке dist; сам exe — по байтам (то, что могло
// попасть через include_bytes/include_str в Rust).
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const fail = (lines) => {
  console.error(lines.join('\n'));
  process.exit(1);
};

/** Отрывок из середины файла (64 байта) — по нему файл узнаётся внутри exe. */
const sample = (file) => {
  const b = readFileSync(file);
  if (b.length < 256) return null;
  const at = Math.floor(b.length / 2);
  return b.subarray(at, at + 64);
};

export function checkNoGameFiles(exe) {
  // 1. Страница: никаких WebP (все картинки игры и карты — из кэша) и шрифтов OTF (Harmonique);
  //    данных редактора нет — по внутренним именам предметов из эталона.
  const assets = readdirSync('dist/assets');
  // Свои картинки (не из игры) вшиваем: лежат рядом со стилем вкладки, `src/ui/<вкладка>/img` (14.12).
  const own = /^(flame_level_badge|flame-user|state-outline-(secondary|danger|info))-[\w-]+\.webp$/;
  const images = assets.filter((n) => /\.(webp|otf)$/i.test(n) && !own.test(n));
  if (images.length) fail(['В странице есть картинки или шрифт игры:', ...images.slice(0, 20)]);
  // Без эталона (публичный репозиторий: src/data не входит) сверять не с чем — эти данные и не могли попасть в сборку.
  if (existsSync('src/data/items.json')) {
    const items = JSON.parse(readFileSync('src/data/items.json', 'utf8'));
    const marks = items.filter((_, i) => i % 400 === 0).map((it) => `"${it.debugName}"`).filter((m) => m.length > 8);
    const js = assets.filter((n) => n.endsWith('.js')).map((n) => readFileSync(`dist/assets/${n}`, 'utf8'));
    const hits = marks.filter((m) => js.some((t) => t.includes(m)));
    if (hits.length > 1) fail([`В странице остались данные редактора (меток ${hits.length} из ${marks.length}).`]);
  } else {
    console.log('Проверка: эталона src/data нет — сверка страницы с данными редактора пропущена.');
  }

  // 2. Сам exe: файлы данных эталона, высоты земли, таблицы стопок, слои и картинки карты.
  const bin = readFileSync(exe);
  const files = [
    ...readdirSync('src/data').filter((n) => n.endsWith('.json')).map((n) => `src/data/${n}`),
    'crates/ens-live/data/ground-1280.u16.zst',
    ...readdirSync('crates/ens-live/profiles').filter((n) => n.endsWith('-stacks.json')).map((n) => `crates/ens-live/profiles/${n}`),
    'src/assets/map/world.webp',
    'src/assets/map/borders.webp',
  ].filter((f) => existsSync(f));
  // Наши списки, оставленные вшитыми.
  const ours = new Set(['src/data/unobtainable-items.json', 'src/data/backpack-capacities.json']);
  const found = [];
  for (const f of files) {
    if (ours.has(f)) continue;
    const s = sample(resolve(f));
    if (s && bin.includes(s)) found.push(f);
  }
  // Таблица стопок с записями (пустая `{"maxStack":{}}` — наше значение по умолчанию в коде).
  if (/"maxStack":\{"\d/.test(bin.toString('latin1'))) found.push('таблица стопок (maxStack)');
  if (found.length) fail(['В exe вшиты материалы игры:', ...found]);
  console.log(`Проверка: материалов игры в exe нет (страница: ${assets.length} файлов; exe: ${files.length - ours.size} файлов эталона).`);
}
