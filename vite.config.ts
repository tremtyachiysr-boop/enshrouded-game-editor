import { defineConfig, type Plugin } from 'vite';
import react from '@vitejs/plugin-react';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

// Сборка для exe: `tauri build` запускает `npm run build` с переменными TAURI_ENV_*.
const appBuild = !!process.env.TAURI_ENV_PLATFORM;
// Сборка exe (выпуск «1.0»): данные, картинки, шрифт Harmonique и карта игры не вшиты — их при первом запуске
// считает программа из установленной игры (src/boot/). Режим разработки (`npm run dev`) и тесты — на эталоне
// src/data и src/assets с диска.

const SRC_DATA = resolve(dirname(fileURLToPath(import.meta.url)), 'src', 'data');
/** Файлы, которые в сборке «из игры» берутся из кэша (как DATA_FILES в src/boot/protocol.ts). */
const GAME_DATA_FILES = new Set([
  'game-version.json', 'items.json', 'item-rules.json', 'skilltree.json', 'knowledge.json', 'skilltree-ui.json',
  'item-skill-bonus.json', 'stats.json', 'stats-ui.json', 'item-info.json', 'item-families.json', 'recipes.json',
  'loca.ru.json', 'loca.en.json', 'map.json', 'fast-travel.json',
  'loca.de.json', 'loca.es.json', 'loca.fr.json', 'loca.it.json', 'loca.pl.json', 'loca.pt.json', 'loca.tr.json', 'loca.uk.json', 'loca.th.json', 'loca.ja.json', 'loca.zh-cn.json', 'loca.zh-tw.json', 'loca.ko.json',
]);

const BUNDLED = resolve(dirname(fileURLToPath(import.meta.url)), 'src', 'ui', 'assets', 'bundled');
const ASSETS_CACHE = resolve(dirname(fileURLToPath(import.meta.url)), 'src', 'boot', 'assets-cache.ts');
const MAP_ASSETS = resolve(dirname(fileURLToPath(import.meta.url)), 'src', 'ui', 'map', 'map-assets');
const MAP_ASSETS_CACHE = resolve(dirname(fileURLToPath(import.meta.url)), 'src', 'boot', 'map-assets-cache.ts');
const GAMEDATA_CACHE = 'http://gamedata.localhost/cache/';
/** `url('../../assets/ui/x.webp')`, `url('../assets/fonts/Harmonique-…')` в CSS → кэш. */
const GAME_CSS_URL = /url\('(?:\.\.\/)+assets\/((?:ui\/[\w.-]+\.webp)|(?:fonts\/Harmonique-[\w.-]+))'\)/g;

/**
 * Сборка «из игры»: импорт `src/data/<имя>.json` превращается в модуль `globalThis.__ENS_DATA__['<имя>']`
 * (данные загружает src/boot/loader.ts до загрузки редактора); точка входа — src/boot/main-game-data.tsx.
 */
function gameData(): Plugin {
  const PREFIX = '\0ens-data:';
  return {
    name: 'ese-game-data',
    enforce: 'pre',
    resolveId(source, importer) {
      if (!importer) return null;
      // Картинки игры: вместо вшитых (bundled.ts) — из кэша (src/boot/assets-cache.ts).
      const target = resolve(dirname(importer), source).replace(/\.ts$/, '');
      if (target === BUNDLED) return ASSETS_CACHE;
      // Фон, границы и значки карты — из кэша (src/boot/map-assets-cache.ts).
      if (target === MAP_ASSETS) return MAP_ASSETS_CACHE;
      if (!source.endsWith('.json')) return null;
      const file = resolve(dirname(importer), source);
      const name = file.slice(SRC_DATA.length + 1);
      if (dirname(file) !== SRC_DATA || !GAME_DATA_FILES.has(name)) return null;
      return PREFIX + name.replace(/\.json$/, '');  // без .json: иначе за модуль возьмётся vite:json
    },
    load(id) {
      if (!id.startsWith(PREFIX)) return null;
      const name = id.slice(PREFIX.length) + '.json';
      const key = JSON.stringify(name);
      return [
        'const d = globalThis.__ENS_DATA__;',
        `if (!d || !(${key} in d)) throw new Error('данные не загружены: ' + ${key});`,
        `export default d[${key}];`,
      ].join('\n');
    },
    // Картинки и шрифт Harmonique в CSS — из кэша по протоколу gamedata (Noto Serif остаётся вшитым).
    transform(code, id) {
      if (!/\.css(\?|$)/.test(id)) return null;
      const out = code.replace(GAME_CSS_URL, (_, rel: string) => `url('${GAMEDATA_CACHE}${rel}')`);
      return out === code ? null : { code: out, map: null };
    },
    // order: 'pre' — до того, как сборка прочитает адрес скрипта из index.html.
    transformIndexHtml: { order: 'pre', handler: (html) => html.replace('/src/main.tsx', '/src/boot/main-game-data.tsx') },
  };
}

export default defineConfig(({ command }) => {
  const isGameData = command === 'build' && appBuild;
  return {
  plugins: [react(), ...(isGameData ? [gameData()] : [])],
  define: {
    __APP_BUILD__: JSON.stringify(isGameData),
    __GAME_DATA__: JSON.stringify(isGameData),
  },
  // Rust-часть и её сборку не отслеживаем: при пересборке exe занят, и наблюдатель Vite падал с EBUSY
  server: { watch: { ignored: ['**/src-tauri/**'] } },
  build: {
    target: 'es2022',
    // иконки предметов (тысячи мелких WebP) не встраиваем в JS data-URI
    assetsInlineLimit: (file) => (file.includes('/assets/items/') ? false : undefined),
  },
};
});
