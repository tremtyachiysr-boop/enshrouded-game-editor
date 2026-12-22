// Загрузчик сборки «ресурсы из игры»: состояние кэша, извлечение данных из игры, загрузка данных в общий объект.
// Модули `src/data/<имя>.json` в этой сборке подменяются на `globalThis.__ENS_DATA__[<имя>]` (vite.config.ts),
// поэтому редактор импортируется только после `loadData`.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { FontJob, TexJob } from '../../scripts/lib/asset-jobs';
import { DATA_FILES, GAMEDATA_BASE, type WorkerIn, type WorkerOut } from './protocol';
import { VERIFIED_BUILD } from '../../scripts/lib/verified-build';

export type GameInfo = { dir: string; build: number; steamBuild: number; kfcSize: number; kfcModified: number };
export type Status = {
  state: 'ready' | 'extract' | 'no-game' | 'bad-game';
  game: GameInfo | null;
  problem: 'no-exe' | 'no-kfc' | 'no-version' | null;
  manual: boolean;
  fallback: number | null;
  dir: string | null;
};

export const gameDataStatus = () => invoke<Status>('game_data_status');
export const setGameDir = (dir: string | null) => invoke<Status>('game_data_set_dir', { dir });

/** Сколько ждать очередного шага фонового потока (на медленном диске один тип читается дольше). */
const WATCHDOG_MS = 180_000;

/** Ошибка извлечения: где сломалось (для текста окна). */
export class ExtractError extends Error {
  constructor(readonly stage: 'open' | 'read' | 'save', message: string) {
    super(message);
  }
}

/** Извлечь данные из игры в кэш. `progress(доля 0..1)`. Возвращает версию игры, кэш которой готов. */
export async function extract(progress: (part: number) => void): Promise<number> {
  let info: GameInfo;
  try {
    info = await invoke<GameInfo>('game_data_open');
  } catch (e) {
    throw new ExtractError('open', String(e));
  }
  progress(0.05);
  type Done = Extract<WorkerOut, { kind: 'done' }>;
  let out: Done;
  // Картинки карты уходят в Rust-часть по мере готовности; запись кэша — после всех.
  const puts: Promise<unknown>[] = [];
  let putError: Error | null = null;
  try {
    out = await new Promise<Done>((resolve, reject) => {
      const w = new Worker(new URL('./data-worker.ts', import.meta.url), { type: 'module' });
      // Сторож: фоновый поток молчит слишком долго (ответ Rust-части потерян) — прерываем, окно покажет ошибку.
      let timer = 0;
      const stop = (err?: Error, done?: Done) => {
        clearTimeout(timer);
        w.terminate();
        if (err) reject(err);
        else resolve(done!);
      };
      const arm = () => {
        clearTimeout(timer);
        timer = window.setTimeout(() => stop(new Error('фоновый поток не отвечает')), WATCHDOG_MS);
      };
      arm();
      w.onmessage = (e: MessageEvent<WorkerOut>) => {
        const m = e.data;
        if (m.kind === 'image') {
          arm();
          const headers = {
            'x-rel': m.rel, 'x-width': String(m.width), 'x-height': String(m.height), 'x-channels': String(m.channels),
            'x-quality': String(m.quality), 'x-alpha-quality': String(m.alphaQuality),
          };
          // Картинка не записалась — прерываем сразу, не дожидаясь конца расчёта.
          puts.push(invoke('game_data_put_image', m.data, { headers }).catch((err) => {
            putError ??= new Error(String(err));
            stop(putError);
          }));
        } else if (m.kind === 'progress') {
          arm();
          progress(0.05 + 0.75 * (m.done / m.total));
        } else if (m.kind === 'done') stop(undefined, m);
        else stop(new Error(m.message));
      };
      w.onerror = (e) => stop(new Error(e.message || 'сбой фонового потока'));
      const msg: WorkerIn = { base: GAMEDATA_BASE, build: info.build, steamBuild: info.steamBuild };
      w.postMessage(msg);
    });
    await Promise.all(puts);
    if (putError) throw putError;
  } catch (e) {
    await invoke('game_data_close').catch(() => {});
    throw new ExtractError('read', e instanceof Error ? e.message : String(e));
  }
  // Картинки рисуются из игры при записи кэша (несколько тысяч): ход — событием Rust-части.
  const unlisten = await listen<{ done: number; total: number }>('game-data-progress', (e) =>
    progress(0.8 + 0.2 * (e.payload.done / Math.max(1, e.payload.total))),
  ).catch(() => () => {});
  try {
    const args: { files: Record<string, string>; images: TexJob[]; fonts: FontJob[] } = { files: out.files, images: out.images, fonts: out.fonts };
    const build = await invoke<number>('game_data_commit', args);
    progress(1);
    return build;
  } catch (e) {
    await invoke('game_data_close').catch(() => {});
    throw new ExtractError('save', String(e));
  } finally {
    unlisten();
  }
}

declare global {
  // eslint-disable-next-line no-var
  var __ENS_DATA__: Record<string, unknown> | undefined;
  /** Части данных игры, пропущенные при подготовке (`skipped` манифеста кэша). */
  // eslint-disable-next-line no-var
  var __ENS_SKIPPED__: string[] | undefined;
}

/** Забыть кэш версии игры, который не открылся: следующая попытка считает данные из игры заново. */
export const forgetCache = (build: number) => invoke('game_data_forget', { build });

/** Причина сбоя одной строкой: текст ошибки как есть. */
export const errorText = (e: unknown): string => {
  if (e instanceof ExtractError) return `${e.stage}: ${e.message}`;
  if (e instanceof Error) return e.message || e.name;
  return String(e);
};

/** Записать причину сбоя в журнал первого запуска; путь журнала или null, если записать не вышло. */
export async function logFailure(where: string, e: unknown, build?: number): Promise<string | null> {
  console.error('first run:', e);
  const line = `${where}${build ? ` (версия игры ${build})` : ''}: ${errorText(e)}`;
  return invoke<string>('game_data_log', { line }).catch(() => null);
}

/** Выбрать кэш версии игры и загрузить все файлы данных в общий объект. */
export async function loadData(build: number): Promise<void> {
  // Необязательные части, которые при подготовке не получились: окно программы скажет о них при запуске.
  const skipped = await invoke<string[] | null>('game_data_use', { build });
  globalThis.__ENS_SKIPPED__ = Array.isArray(skipped) ? skipped : [];
  const entries = await Promise.all(
    DATA_FILES.map(async (name) => {
      const r = await fetch(`${GAMEDATA_BASE}/cache/data/${name}`);
      if (!r.ok) throw new Error(`${name}: ${r.status}`);
      return [name, await r.json()] as const;
    }),
  );
  const data: Record<string, unknown> = Object.fromEntries(entries);
  // Файл поддержки этой версии игры отмечает «сейвы проверены» — без нового exe.
  // Файл отвечает за свою версию игры: отметка действует, только если данные — от той же версии.
  const verified = await invoke<number | null>('support_save_verified').catch(() => null);
  const gv = data['game-version.json'] as { build: number; verifiedBuild: number } | undefined;
  // Проверенная версия — от этого exe, а не из кэша: кэш мог извлечь прежний exe со своим числом
  // (иначе после обновления программы окно «Другая версия игры» на той же игре).
  if (gv) data['game-version.json'] = { ...gv, verifiedBuild: verified !== null && verified === gv.build ? gv.build : VERIFIED_BUILD };
  globalThis.__ENS_DATA__ = data;
}
