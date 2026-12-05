// Плитки подробной карты в сборке «ресурсы из игры»: рисуются в фоне после запуска редактора, если их нет
// в кэше (один раз на версию игры, около десяти минут). Пока плиток нет, карта показывает общий фон.
// Ошибки не мешают работе: попытка повторится при следующем запуске.
import { invoke } from '@tauri-apps/api/core';
import type { GameInfo } from './loader';
import { GAMEDATA_BASE } from './protocol';
import { addTile } from './tile-set';
import type { TilesIn, TilesOut } from './tiles-worker';

type Todo = { build: number; missing: string[] };

/** Сколько ждать следующей плитки (одна рисуется секунды; первая — после чтения слоёв карты). */
const WATCHDOG_MS = 180_000;

/** Отметить плитки, что уже есть в кэше (до загрузки редактора). */
export async function loadTileList(): Promise<Todo | null> {
  const todo = await invoke<Todo>('game_data_tiles_todo').catch(() => null);
  if (!todo) return null;
  const missing = new Set(todo.missing);
  for (const [lv, n] of [[2, 5], [1, 10]] as const) {
    for (let r = 0; r < n; r++) for (let c = 0; c < n; c++) {
      const rel = `map/tiles/${lv}/${c}_${r}.webp`;
      if (!missing.has(rel)) addTile(rel);
    }
  }
  return todo;
}

/** Дорисовать недостающие плитки в фоне. */
export async function drawMissingTiles(todo: Todo): Promise<void> {
  if (!todo.missing.length) return;
  let info: GameInfo;
  try {
    info = await invoke<GameInfo>('game_data_open');
  } catch {
    return; // игра недоступна — карта остаётся без плиток
  }
  const puts: Promise<unknown>[] = [];
  try {
    if (info.build !== todo.build) return; // игра обновилась: плитки нарисует следующее извлечение
    await new Promise<void>((resolve) => {
      const w = new Worker(new URL('./tiles-worker.ts', import.meta.url), { type: 'module' });
      let timer = 0;
      const finish = (why?: string) => {
        clearTimeout(timer);
        if (why) console.warn(`плитки карты: ${why}`);
        w.terminate();
        resolve();
      };
      const arm = () => {
        clearTimeout(timer);
        timer = window.setTimeout(() => finish('фоновый поток не отвечает'), WATCHDOG_MS);
      };
      arm();
      w.onmessage = (e: MessageEvent<TilesOut>) => {
        const m = e.data;
        if (m.kind === 'tile') {
          arm();
          const headers = {
            'x-rel': m.rel, 'x-width': String(m.width), 'x-height': String(m.height), 'x-channels': String(m.channels),
            'x-quality': String(m.quality), 'x-alpha-quality': '0',
          };
          const ack = () => w.postMessage({ kind: 'ack' } satisfies TilesIn);
          puts.push(invoke('game_data_put_tile', m.data, { headers }).then(() => addTile(m.rel), (err) => console.warn(`плитка ${m.rel}: ${err}`)).finally(ack));
        } else finish(m.kind === 'error' ? m.message : undefined);
      };
      w.onerror = (e) => finish(e.message || 'сбой фонового потока');
      w.postMessage({ kind: 'start', base: GAMEDATA_BASE, missing: todo.missing } satisfies TilesIn);
    });
  } finally {
    // Сначала дописать начатые плитки, потом закрыть игру (иначе запись откажет).
    await Promise.allSettled(puts);
    await invoke('game_data_close').catch(() => {});
  }
}
