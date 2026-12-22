// Общие типы и проверки загрузчика «ресурсы из игры» (окно и фоновый поток).
import type { FontJob, TexJob } from '../../scripts/lib/asset-jobs';

/** Адрес протокола Rust-части (Windows: http://<схема>.localhost). */
export const GAMEDATA_BASE = 'http://gamedata.localhost';

/** Файлы данных, которые считаются из игры (как DATA_FILES в src-tauri/src/game_data/mod.rs).
 *  `assets.json` — список картинок кэша ({ui, skills, items}); остальные — как src/data. */
export const DATA_FILES = [
  'game-version.json', 'items.json', 'item-rules.json', 'skilltree.json', 'knowledge.json', 'skilltree-ui.json',
  'item-skill-bonus.json', 'stats.json', 'stats-ui.json', 'item-info.json', 'item-families.json', 'recipes.json',
  'loca.ru.json', 'loca.en.json', 'assets.json', 'map.json', 'fast-travel.json',
  'loca.de.json', 'loca.es.json', 'loca.fr.json', 'loca.it.json', 'loca.pl.json', 'loca.pt.json', 'loca.tr.json', 'loca.uk.json', 'loca.th.json', 'loca.ja.json', 'loca.zh-cn.json', 'loca.zh-tw.json', 'loca.ko.json',
] as const;

export type WorkerIn = { base: string; build: number; steamBuild: number };
export type WorkerOut =
  | { kind: 'progress'; done: number; total: number }
  /** Картинка карты (сырые пиксели) — главный поток передаёт её Rust-части (`game_data_put_image`). */
  | { kind: 'image'; rel: string; data: Uint8Array; width: number; height: number; channels: 1 | 3 | 4; quality: number; alphaQuality: number }
  | { kind: 'done'; files: Record<string, string>; images: TexJob[]; fonts: FontJob[] }
  | { kind: 'error'; message: string };

/**
 * Проверка здравого смысла после расчёта: если игра поменяла устройство так, что сборщики прошли,
 * но данных почти нет, — это «версия не поддерживается», а не полупустой кэш.
 */
export function checkData(data: Record<string, unknown>): void {
  const len = (name: string): number => {
    const v = data[name];
    if (Array.isArray(v)) return v.length;
    if (v && typeof v === 'object') return Object.keys(v).length;
    return 0;
  };
  const need: [string, number][] = [
    ['items.json', 4000], ['skilltree.json', 100], ['loca.ru.json', 5000], ['loca.en.json', 5000],
    ['assets.json', 3], ['map.json', 1], ['fast-travel.json', 1], ['item-info.json', 1], ['recipes.json', 1], ['item-families.json', 1], ['stats.json', 1], ['skilltree-ui.json', 1],
  ];
  for (const f of DATA_FILES) if (!(f in data)) throw new Error(`нет ${f}`);
  for (const [f, min] of need) if (len(f) < min) throw new Error(`${f}: мало данных (${len(f)} < ${min})`);
}
