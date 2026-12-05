// Фоновый поток окна: рисует недостающие плитки подробной карты (scripts/lib/map-tiles.ts) по слоям открытой
// игры (протокол gamedata) и отдаёт пиксели главному потоку — тот передаёт их Rust-части в кэш.
// В очереди на запись — не больше двух плиток (главный поток подтверждает каждую).
import { prepareTileContext, renderTile, TILE_QUALITY } from '../../scripts/lib/map-tiles';
import { protocolMapSource } from './map-protocol-source';

export type TilesIn = { kind: 'start'; base: string; missing: string[] } | { kind: 'ack' };
export type TilesOut =
  | { kind: 'tile'; rel: string; data: Uint8Array; width: number; height: number; channels: 3; quality: number }
  | { kind: 'done' }
  | { kind: 'error'; message: string };

const post = (m: TilesOut, transfer: Transferable[] = []) => (self as unknown as Worker).postMessage(m, transfer);
const MAX_IN_FLIGHT = 2;
let inFlight = 0;
let wake: (() => void) | null = null;

async function run(base: string, missing: string[]) {
  const ctx = await prepareTileContext(protocolMapSource(base));
  for (const rel of missing) {
    const m = /^map\/tiles\/([12])\/(\d+)_(\d+)\.webp$/.exec(rel);
    if (!m) continue;
    while (inFlight >= MAX_IN_FLIGHT) await new Promise<void>((r) => (wake = r));
    const px = renderTile(ctx, Number(m[1]) as 1 | 2, Number(m[2]), Number(m[3]));
    const data = px.data.slice();
    inFlight++;
    post({ kind: 'tile', rel, data, width: px.width, height: px.height, channels: 3, quality: TILE_QUALITY }, [data.buffer]);
  }
}

self.onmessage = async (e: MessageEvent<TilesIn>) => {
  if (e.data.kind === 'ack') {
    inFlight--;
    wake?.();
    wake = null;
    return;
  }
  try {
    await run(e.data.base, e.data.missing);
    post({ kind: 'done' });
  } catch (err) {
    post({ kind: 'error', message: err instanceof Error ? err.message : String(err) });
  }
};
