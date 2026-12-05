// Единственное место, где сборщики scripts/ узнают, откуда читать данные игры и куда писать.
// Входы задаются переменными окружения (их ставит `ens patch`); без них — самая новая рабочая папка
// `данные-игры/ens-build<N>` (её собирает `ens patch`), а если её нет — прежние папки эталонов.
//   ENS_DUMP   — выгрузка `ens dump`: <Тип>/<guid>_<хеш>_<часть>.json
//   ENS_LOCA   — строки `ens assets loca`: <Язык>.json
//   ENS_ASSETS — `ens assets ui/fonts`: ui/*.png, fonts/*, manifest.json
//   ENS_MAP    — слои карты `ens map-layers`
//   ENS_BUILD  — buildid Steam (иначе — из имени папки выгрузки, `build<число>`)
//   ENS_EXE    — путь к ens.exe (картинки: `ens image`)
import { existsSync, readdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/** Папка editor/. */
export const EDITOR = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
/** Корень проекта (родитель editor/). */
export const ROOT = join(EDITOR, '..');
const GAME = join(ROOT, 'данные-игры');

const env = (name: string, fallback: string): string => {
  const v = process.env[name];
  return v ? resolve(v) : fallback;
};

/** Самая новая рабочая папка `ens patch` (`ens-build<N>` с метками готовности dump и map), иначе null. */
export function newestWork(gameDir: string): string | null {
  if (!existsSync(gameDir)) return null;
  const builds = readdirSync(gameDir)
    .map((n) => ({ n, b: Number(/^ens-build(\d+)$/.exec(n)?.[1]) }))
    .filter(({ n, b }) => b > 0 && ['dump', 'map'].every((d) => existsSync(join(gameDir, n, d, '.ens-build'))))
    .sort((x, y) => y.b - x.b);
  return builds[0] ? join(gameDir, builds[0].n) : null;
}
const WORK = newestWork(GAME);

export const DUMP = env('ENS_DUMP', WORK ? join(WORK, 'dump') : join(GAME, 'выгрузка-полная-build27063612'));
export const LOCA = env('ENS_LOCA', WORK ? join(WORK, 'loca') : join(GAME, 'локализация'));
export const ASSETS = env('ENS_ASSETS', WORK ? join(WORK, 'assets') : join(GAME, 'ассеты'));
export const MAP = env('ENS_MAP', WORK ? join(WORK, 'map') : join(GAME, 'ассеты-карта'));
export const ENS_EXE = env('ENS_EXE', join(EDITOR, 'src-tauri', 'target', 'release', process.platform === 'win32' ? 'ens.exe' : 'ens'));

/** Выход сборщиков. */
export const OUT_DATA = join(EDITOR, 'src', 'data');
export const OUT_ASSETS = join(EDITOR, 'src', 'assets');

/** buildid Steam: число из `build` (ENS_BUILD), иначе из имени папки выгрузки. */
export function parseSteamBuild(build: string | undefined, dumpDir: string): number {
  if (build !== undefined && build !== '') {
    if (!/^\d+$/.test(build) || Number(build) === 0) throw new Error(`ENS_BUILD: нужен номер сборки Steam, а дано «${build}»`);
    return Number(build);
  }
  const n = Number(/build(\d+)/.exec(dumpDir)?.[1]);
  if (!n) throw new Error(`Нет номера сборки: задайте ENS_BUILD (в имени папки выгрузки его нет: ${dumpDir})`);
  return n;
}

export const steamBuild = (): number => parseSteamBuild(process.env.ENS_BUILD, DUMP);
