// Плитки фона карты для приближения: src/assets/map/tiles/{2|1}/{col}_{row}.webp (1024×1024 px).
//   уровень 2: 2 м/пикс, сетка 5×5 (плитка = 2048 м); уровень 1: 1 м/пикс, сетка 10×10 (плитка = 1024 м).
// Запуск: npx tsx scripts/build-map-tiles.ts [--level 1|2] [--q 88]   (долго: параллельно по ядрам, worker_threads).
// Рендер плитки — scripts/lib/map-tiles.ts (над MapSource, без node:*, один поток); здесь только потоки, кэш сущностей и запись файлов.
import { mkdirSync, rmSync, statSync } from 'node:fs';
import { cpus } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Worker, isMainThread, parentPort, workerData } from 'node:worker_threads';
import { DETAIL_N, halveDetail, loadDetail1m, loadHeights } from './lib/map-background';
import { loadEntitiesCached } from './lib/map-entities-cache';
import { mapFolderSource } from './lib/map-folder-source';
import { immediateSink } from './lib/map-sink';
import { TILE_LEVELS, prepareTileContext, renderTile, tileRel } from './lib/map-tiles';
import { DUMP as G, LOCA, MAP as LAYERS, OUT_ASSETS } from './lib/paths';

const OUT = join(OUT_ASSETS, 'map', 'tiles');
type Job = { level: 1 | 2; col: number; row: number };

const src = mapFolderSource(G, LOCA, LAYERS);

if (!isMainThread) {
  const { jobs, counter, detail, half, quality } = workerData as { jobs: Job[]; counter: SharedArrayBuffer; detail: SharedArrayBuffer; half: SharedArrayBuffer; quality: number };
  const entities = await loadEntitiesCached(src, G, LAYERS, await loadHeights(src));
  const ctx = await prepareTileContext(src, { entities, detail: { full: new Uint8Array(detail), half: new Uint8Array(half) } });
  const next = new Int32Array(counter);
  const sink = immediateSink(OUT_ASSETS, () => {});
  for (;;) {
    const i = Atomics.add(next, 0, 1);
    if (i >= jobs.length) break;
    const { level, col, row } = jobs[i]!;
    // плитка — пакет из одной картинки: потоков и так по числу ядер, а держать на диске сотни сырых плиток незачем
    sink(tileRel(level, col, row), renderTile(ctx, level, col, row), quality, 0);
    parentPort!.postMessage({ job: jobs[i], bytes: statSync(join(OUT_ASSETS, tileRel(level, col, row))).size });
  }
  parentPort!.postMessage({ done: true });
} else {
  const arg = (k: string) => { const i = process.argv.indexOf(k); return i >= 0 ? process.argv[i + 1] : undefined; };
  const only = arg('--level'), quality = Number(arg('--q') ?? 88);
  const levels = TILE_LEVELS.filter((l) => !only || String(l.id) === only);
  const jobs: Job[] = [];
  for (const level of levels) {
    rmSync(join(OUT, String(level.id)), { recursive: true, force: true });
    mkdirSync(join(OUT, String(level.id)), { recursive: true });
    for (let row = 0; row < level.grid; row++) for (let col = 0; col < level.grid; col++) jobs.push({ level: level.id, col, row });
  }
  const t0 = Date.now();
  const detail = new SharedArrayBuffer(DETAIL_N * DETAIL_N);
  await loadDetail1m(src, new Uint8Array(detail));
  const half = new SharedArrayBuffer((DETAIL_N / 2) ** 2);
  new Uint8Array(half).set(halveDetail(new Uint8Array(detail)));
  console.log(`DetailHeight 1 м загружен за ${((Date.now() - t0) / 1000).toFixed(1)} с; плиток ${jobs.length}`);
  const counter = new SharedArrayBuffer(4);
  const nw = Math.max(1, Math.min(jobs.length, Number(arg('--workers') ?? Math.max(1, cpus().length - 2))));
  const totals: Record<number, number> = {};
  let done = 0;
  await Promise.all(Array.from({ length: nw }, () => new Promise<void>((res, rej) => {
    const w = new Worker(fileURLToPath(import.meta.url), { workerData: { jobs, counter, detail, half, quality }, execArgv: process.execArgv });
    w.on('message', (m: { done?: boolean; job?: Job; bytes?: number }) => {
      if (m.done) { res(); return; }
      totals[m.job!.level] = (totals[m.job!.level] ?? 0) + m.bytes!;
      if (++done % 10 === 0 || done === jobs.length) console.log(`${done}/${jobs.length}  ${((Date.now() - t0) / 1000).toFixed(0)} с`);
    });
    w.on('error', rej);
    w.on('exit', (c) => { if (c) rej(new Error(`worker ${c}`)); });
  })));
  for (const l of levels) console.log(`уровень ${l.id}: ${(totals[l.id]! / 1048576).toFixed(1)} МБ`);
  console.log(`готово за ${((Date.now() - t0) / 1000).toFixed(0)} с`);
}
