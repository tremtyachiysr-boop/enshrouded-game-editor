import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { ImageQueue, runImages } from '../../scripts/lib/images';
import { ENS_EXE, newestWork, parseSteamBuild } from '../../scripts/lib/paths';
import { decodePng } from '../../scripts/lib/png';
import { blurRgba, crop, downscaleLanczos3, gaussKernel, upscaleNearest } from '../../scripts/lib/raster';

describe('операции над пикселями', () => {
  it('вырезание окна', () => {
    const src = Uint8Array.from({ length: 4 * 3 * 2 }, (_, i) => i); // 4×3, 2 канала
    expect([...crop(src, 4, 3, 2, 1, 1, 2, 2)]).toEqual([10, 11, 12, 13, 18, 19, 20, 21]);
    expect(crop(src, 4, 3, 2, 0, 0, 4, 3)).toEqual(src);
    expect(() => crop(src, 4, 3, 2, 3, 0, 2, 1)).toThrow(/выходит/);
  });

  it('увеличение «ближайший сосед»: пиксель -> квадрат k×k', () => {
    const src = Uint8Array.from([1, 2, 3, 4, 5, 6, 7, 8]); // 2×2, 2 канала
    expect([...upscaleNearest(src, 2, 2, 2, 2)]).toEqual([
      1, 2, 1, 2, 3, 4, 3, 4,
      1, 2, 1, 2, 3, 4, 3, 4,
      5, 6, 5, 6, 7, 8, 7, 8,
      5, 6, 5, 6, 7, 8, 7, 8,
    ]);
    expect(upscaleNearest(src, 2, 2, 2, 1)).toEqual(src);
    expect(() => upscaleNearest(src, 2, 2, 2, 1.5)).toThrow();
  });

  it('ядро Гаусса σ = 1,2 — пять отсчётов в долях 1/128', () => {
    expect(gaussKernel(1.2)).toEqual({ taps: [11, 31, 44, 31, 11], exp: 7 });
    const wide = gaussKernel(3);
    expect(wide.taps.length).toBe(11);
    expect(wide.taps).toEqual([...wide.taps].reverse());
    expect(Math.abs(wide.taps.reduce((a, b) => a + b, 0) - 2 ** wide.exp)).toBeLessThanOrEqual(2);
    expect(() => gaussKernel(0)).toThrow();
  });

  it('размытие: отклик на одну точку (эталон — прежняя сборка фона карты)', () => {
    const C = 15, src = new Uint8Array(C * C * 4);
    for (let i = 0; i < C * C; i++) src[i * 4 + 3] = 255;
    src.set([255, 255, 255, 255], (7 * C + 7) * 4);
    const out = blurRgba(src, C, C, 1.2);
    const row = (y: number) => Array.from({ length: 7 }, (_, k) => out[(y * C + 4 + k) * 4]);
    expect(row(4)).toEqual([0, 0, 0, 0, 0, 0, 0]);
    expect(row(5)).toEqual([0, 2, 5, 8, 5, 2, 0]);
    expect(row(6)).toEqual([0, 5, 15, 21, 15, 5, 0]);
    expect(row(7)).toEqual([0, 8, 21, 30, 21, 8, 0]);
    expect(row(9)).toEqual(row(5));
    for (let i = 0; i < C * C; i++) expect(out[i * 4 + 3]).toBe(255);
  });

  it('размытие линии на прозрачном фоне: альфа расплывается, цвет не темнеет до чёрного', () => {
    const C = 15, src = new Uint8Array(C * C * 4);
    src.set([245, 230, 190, 255], (7 * C + 7) * 4);
    const out = blurRgba(src, C, C, 1.2);
    const px = (x: number, y: number) => [...out.subarray((y * C + x) * 4, (y * C + x) * 4 + 4)];
    expect(px(7, 7)).toEqual([246, 229, 187, 30]);
    expect(px(6, 7)).toEqual([242, 230, 194, 21]);
    expect(px(5, 5)).toEqual([255, 255, 127, 2]);
    expect(px(4, 7)).toEqual([0, 0, 0, 0]);
    // сплошная заливка не меняется, в том числе у краёв
    const solid = new Uint8Array(8 * 8 * 4);
    for (let i = 0; i < 64; i++) solid.set([245, 230, 190, 255], i * 4);
    expect(blurRgba(solid, 8, 8, 1.2)).toEqual(solid);
    expect(() => blurRgba(solid, 8, 7, 1.2)).toThrow();
  });

  it('уменьшение Ланцошем: ровное поле остаётся ровным, плавный переход — переходом', () => {
    const flat = new Uint8Array(64 * 64 * 3).fill(137);
    expect(downscaleLanczos3(flat, 64, 64, 3, 32, 32)).toEqual(new Uint8Array(32 * 32 * 3).fill(137));
    const ramp = new Uint8Array(64 * 64);
    for (let y = 0; y < 64; y++) for (let x = 0; x < 64; x++) ramp[y * 64 + x] = 2 * x + 60;
    const half = downscaleLanczos3(ramp, 64, 64, 1, 32, 32);
    expect(half.length).toBe(32 * 32);
    // вдали от краёв — среднее пары столбцов (2x и 2x+1): 4x + 61
    for (let x = 4; x < 28; x++) expect(Math.abs(half[10 * 32 + x]! - (4 * x + 61))).toBeLessThanOrEqual(1);
    for (let y = 1; y < 32; y++) expect(half[y * 32 + 16]).toBe(half[16]); // по вертикали поле ровное
    // чёрно-белая граница: фильтр резкий, с небольшим выбросом, но в пределах 0…255
    const edge = new Uint8Array(32 * 32);
    for (let y = 0; y < 32; y++) for (let x = 16; x < 32; x++) edge[y * 32 + x] = 255;
    const e = downscaleLanczos3(edge, 32, 32, 1, 16, 16);
    expect([e[3], e[12]]).toEqual([0, 255]);
    expect(e[7]!).toBeLessThan(e[8]!);
    // только одна ось и «без изменений»
    expect(downscaleLanczos3(flat, 64, 64, 3, 64, 32).length).toBe(64 * 32 * 3);
    expect(downscaleLanczos3(flat, 64, 64, 3, 64, 64)).toBe(flat);
    expect(() => downscaleLanczos3(flat, 64, 64, 3, 128, 64)).toThrow();
    expect(() => downscaleLanczos3(flat, 64, 63, 3, 32, 32)).toThrow();
  });
});

describe('пути сборщиков', () => {
  it('номер сборки Steam: ENS_BUILD важнее имени папки', () => {
    expect(parseSteamBuild('27063612', 'x/выгрузка-полная-build26430625')).toBe(27063612);
    expect(parseSteamBuild(undefined, 'x/выгрузка-полная-build26430625')).toBe(26430625);
    expect(parseSteamBuild('', 'x/ens-build27063612/dump')).toBe(27063612);
    expect(() => parseSteamBuild(undefined, 'x/dump')).toThrow(/ENS_BUILD/);
    expect(() => parseSteamBuild('abc', 'x/build1')).toThrow(/ENS_BUILD/);
    expect(() => parseSteamBuild('0', 'x/build1')).toThrow(/ENS_BUILD/);
  });

  it('по умолчанию — самая новая собранная рабочая папка ens patch', () => {
    const dir = mkdtempSync(join(tmpdir(), 'ens-work-test-'));
    try {
      expect(newestWork(dir)).toBeNull();
      const done = (name: string, parts: string[]) => parts.forEach((p) => {
        mkdirSync(join(dir, name, p), { recursive: true });
        writeFileSync(join(dir, name, p, '.ens-build'), '1');
      });
      done('ens-build100', ['dump', 'map']);
      done('ens-build300', ['dump']); // слоёв карты нет — папка не готова
      mkdirSync(join(dir, 'ens-build200x'));
      expect(newestWork(dir)).toBe(join(dir, 'ens-build100'));
      done('ens-build300', ['map']);
      expect(newestWork(dir)).toBe(join(dir, 'ens-build300'));
      expect(newestWork(join(dir, 'нет'))).toBeNull();
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});

// нужен собранный ens.exe (cargo build --release -p ens-cli); без него проверка пропускается
describe.skipIf(!existsSync(ENS_EXE))('картинки через ens image', () => {
  it('сырые пиксели -> PNG и WebP одним пакетом; вписывание в квадрат', () => {
    const dir = mkdtempSync(join(tmpdir(), 'ens-image-test-'));
    try {
      const w = 6, h = 3, rgba = Uint8Array.from({ length: w * h * 4 }, (_, i) => (i * 37) & 255);
      const gray = Uint8Array.from({ length: w * h }, (_, i) => i * 10);
      runImages([
        { src: { data: rgba, width: w, height: h, channels: 4 }, out: join(dir, 'a.png') },
        { src: { data: gray, width: w, height: h, channels: 1 }, out: join(dir, 'g.png') },
        { src: { data: rgba, width: w, height: h, channels: 4 }, out: join(dir, 'a.webp'), quality: 90, alphaQuality: 100 },
      ]);
      const a = decodePng(readFileSync(join(dir, 'a.png')));
      expect([a.width, a.height, a.channels]).toEqual([w, h, 4]);
      expect(a.data).toEqual(rgba);
      const g = decodePng(readFileSync(join(dir, 'g.png')));
      expect([...g.data].filter((_, i) => i % 4 === 0)).toEqual([...gray]);
      const webp = readFileSync(join(dir, 'a.webp'));
      expect(webp.toString('ascii', 0, 4) + webp.toString('ascii', 8, 12)).toBe('RIFFWEBP');
      // PNG на входе + вписать в квадрат 4: 6×3 -> 4×2 по центру, поля прозрачные
      runImages([{ src: join(dir, 'a.png'), contain: 4, out: join(dir, 'small.png') }]);
      const s = decodePng(readFileSync(join(dir, 'small.png')));
      expect([s.width, s.height, s.channels]).toEqual([4, 4, 4]);
      expect([...s.data.subarray(0, 16)]).toEqual(new Array(16).fill(0));
      expect([...s.data.subarray(48)]).toEqual(new Array(16).fill(0));
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  it('ошибка задания — исключение; пустая очередь — без вызова', () => {
    const q = new ImageQueue();
    q.run();
    expect(() => q.add({ src: { data: new Uint8Array(5), width: 2, height: 2, channels: 3 }, out: 'x.webp' })).toThrow(/не подходят/);
    q.add({ src: join(tmpdir(), 'ens-image-нет-такого-файла.png'), out: join(tmpdir(), 'ens-image-out.webp') });
    expect(q.size).toBe(1);
    expect(() => q.run()).toThrow();
    expect(q.size).toBe(0);
  });
});
