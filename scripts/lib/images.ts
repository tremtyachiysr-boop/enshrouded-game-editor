// Картинки сборщиков: очередь заданий и один вызов `ens image` на пакет (WebP, PNG, «вписать в квадрат»).
// Формат файла заданий — crates/ens-pipeline/src/images.rs. Сырые пиксели кладутся во временную папку.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { ENS_EXE } from './paths';

export type RawPixels = { data: Uint8Array; width: number; height: number; channels: 1 | 3 | 4 };
export type ImageJob = {
  /** Путь к PNG либо сырые пиксели (8 бит на канал, строка 0 сверху). */
  src: string | RawPixels;
  /** Вписать в квадрат со стороной N (поля прозрачные). */
  contain?: number;
  /** Куда писать; формат — по расширению (.png — PNG, иначе WebP). */
  out: string;
  quality?: number;
  alphaQuality?: number;
};

type FileJob = { src: string; raw?: { width: number; height: number; channels: number }; contain?: number; out: string; quality?: number; alphaQuality?: number };

export class ImageQueue {
  private jobs: FileJob[] = [];
  private dir: string | null = null;

  get size(): number { return this.jobs.length; }

  private tmp(): string {
    return (this.dir ??= mkdtempSync(join(tmpdir(), 'ens-image-')));
  }

  add(job: ImageJob): void {
    const { src, out, ...rest } = job;
    if (typeof src === 'string') {
      this.jobs.push({ src: resolve(src), out: resolve(out), ...rest });
      return;
    }
    const { data, width, height, channels } = src;
    if (data.length !== width * height * channels) throw new Error(`${out}: ${data.length} байт не подходят к ${width}×${height} при ${channels} каналах`);
    const file = join(this.tmp(), `${this.jobs.length}.raw`);
    writeFileSync(file, data);
    this.jobs.push({ src: file, raw: { width, height, channels }, out: resolve(out), ...rest });
  }

  /** Забывает задания и убирает временную папку. */
  clear(): void {
    if (this.dir) rmSync(this.dir, { recursive: true, force: true });
    this.dir = null;
    this.jobs = [];
  }

  /** Выполняет все задания одним вызовом `ens image` и очищает очередь. Ошибка любого задания — исключение. */
  run(): void {
    try {
      if (!this.jobs.length) return;
      if (!existsSync(ENS_EXE)) throw new Error(`Нет ${ENS_EXE}: соберите его (cargo build --release -p ens-cli) или задайте ENS_EXE`);
      const file = join(this.tmp(), 'jobs.json');
      writeFileSync(file, JSON.stringify({ jobs: this.jobs }));
      execFileSync(ENS_EXE, ['image', file], { stdio: ['ignore', 'ignore', 'pipe'], encoding: 'utf8' }); // при отказе текст ошибок ens попадает в исключение
    } finally {
      this.clear();
    }
  }
}

/** Пакет заданий одним вызовом. */
export function runImages(jobs: ImageJob[]): void {
  const q = new ImageQueue();
  try {
    for (const j of jobs) q.add(j);
  } catch (e) {
    q.clear();
    throw e;
  }
  q.run();
}
