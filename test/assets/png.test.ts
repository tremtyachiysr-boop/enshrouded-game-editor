import { deflateSync } from 'node:zlib';
import { describe, expect, it } from 'vitest';
import { decodePng, gray16, gray8, pngChannel, rgb8 } from '../../scripts/lib/png';

// ---- маленький кодировщик PNG для тестов: вид цвета, глубина, фильтр каждой строки, число кусков IDAT ----
function crc32(buf: Uint8Array): number {
  let c = 0xffffffff;
  for (const b of buf) {
    c ^= b;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  }
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type: string, data: Uint8Array): Buffer {
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const out = Buffer.alloc(body.length + 8);
  out.writeUInt32BE(data.length, 0);
  body.copy(out, 4);
  out.writeUInt32BE(crc32(body), body.length + 4);
  return out;
}
const SIG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
type Opts = { width: number; height: number; color: number; depth: number; bytes: Uint8Array; filter?: (y: number) => number; idatParts?: number; interlace?: number; claimHeight?: number };

function encode(o: Opts): Buffer {
  const channels = ({ 0: 1, 2: 3, 3: 1, 4: 2, 6: 4 } as Record<number, number>)[o.color]!;
  const bpp = Math.max(1, (channels * o.depth) / 8), stride = Math.ceil((o.width * channels * o.depth) / 8);
  const raw = Buffer.alloc((stride + 1) * o.height);
  for (let y = 0; y < o.height; y++) {
    const f = o.filter?.(y) ?? 0, at = y * (stride + 1);
    raw[at] = f;
    for (let i = 0; i < stride; i++) {
      const x = o.bytes[y * stride + i]!;
      const a = i >= bpp ? o.bytes[y * stride + i - bpp]! : 0, b = y ? o.bytes[(y - 1) * stride + i]! : 0, c = i >= bpp && y ? o.bytes[(y - 1) * stride + i - bpp]! : 0;
      const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c);
      const pred = [0, a, b, (a + b) >> 1, pa <= pb && pa <= pc ? a : pb <= pc ? b : c][f]!;
      raw[at + 1 + i] = (x - pred) & 0xff;
    }
  }
  const z = deflateSync(raw);
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(o.width, 0); ihdr.writeUInt32BE(o.claimHeight ?? o.height, 4);
  ihdr[8] = o.depth; ihdr[9] = o.color; ihdr[12] = o.interlace ?? 0;
  const parts = o.idatParts ?? 1, size = Math.ceil(z.length / parts);
  const idat = Array.from({ length: parts }, (_, k) => chunk('IDAT', z.subarray(k * size, (k + 1) * size)));
  return Buffer.concat([SIG, chunk('IHDR', ihdr), chunk('tEXt', Buffer.from('k\0v')), ...idat, chunk('IEND', Buffer.alloc(0))]);
}

function noise(n: number, seed = 1): Uint8Array {
  const out = new Uint8Array(n);
  let s = seed;
  for (let i = 0; i < n; i++) { s = (Math.imul(s, 1103515245) + 12345) >>> 0; out[i] = s >>> 24; }
  return out;
}

describe('декодер PNG', () => {
  it('серый, серый+альфа, RGB, RGBA по 8 бит — со всеми фильтрами строк', () => {
    for (const [color, channels] of [[0, 1], [4, 2], [2, 3], [6, 4]] as const) {
      const width = 17, height = 11, bytes = noise(width * height * channels, color + 1);
      for (let f = 0; f <= 4; f++) {
        const png = decodePng(encode({ width, height, color, depth: 8, bytes, filter: () => f }));
        expect([png.width, png.height, png.channels, png.depth]).toEqual([width, height, channels, 8]);
        expect(png.data).toBeInstanceOf(Uint8Array);
        expect(Buffer.from(png.data.buffer, png.data.byteOffset, png.data.byteLength).equals(Buffer.from(bytes)), `вид ${color}, фильтр ${f}`).toBe(true);
      }
    }
  });

  it('разные фильтры в соседних строках и данные в нескольких кусках IDAT', () => {
    const width = 40, height = 25, bytes = noise(width * height * 4, 9);
    const png = decodePng(encode({ width, height, color: 6, depth: 8, bytes, filter: (y) => y % 5, idatParts: 4 }));
    expect(Buffer.from(png.data as Uint8Array).equals(Buffer.from(bytes))).toBe(true);
  });

  it('16 бит: серый и RGBA, старший байт первый', () => {
    const gray = decodePng(encode({ width: 3, height: 2, color: 0, depth: 16, bytes: Uint8Array.from([0x12, 0x34, 0, 1, 0xff, 0xff, 0x80, 0, 0, 0xff, 1, 0]), filter: (y) => (y ? 4 : 1) }));
    expect(gray.data).toBeInstanceOf(Uint16Array);
    expect([...gray.data]).toEqual([0x1234, 1, 0xffff, 0x8000, 0xff, 0x100]);
    const bytes = noise(5 * 4 * 8, 3);
    for (let f = 0; f <= 4; f++) {
      const rgba = decodePng(encode({ width: 5, height: 4, color: 6, depth: 16, bytes, filter: () => f }));
      expect([rgba.channels, rgba.depth, rgba.data.length]).toEqual([4, 16, 80]);
      expect([...rgba.data]).toEqual(Array.from({ length: 80 }, (_, i) => (bytes[2 * i]! << 8) | bytes[2 * i + 1]!));
    }
  });

  it('каналы и удобные чтения', () => {
    const rgba = decodePng(encode({ width: 2, height: 1, color: 6, depth: 8, bytes: Uint8Array.from([1, 2, 3, 4, 5, 6, 7, 8]) }));
    expect([...pngChannel(rgba, 0)]).toEqual([1, 5]);
    expect([...pngChannel(rgba, 3)]).toEqual([4, 8]);
    expect(() => pngChannel(rgba, 4)).toThrow(/канала/);
    expect([...rgb8(rgba)]).toEqual([1, 2, 3, 5, 6, 7]);
    const g = encode({ width: 2, height: 2, color: 0, depth: 8, bytes: Uint8Array.from([9, 8, 7, 6]) });
    expect([...gray8(g, 2)]).toEqual([9, 8, 7, 6]);
    expect([...rgb8(decodePng(g))]).toEqual([9, 9, 9, 8, 8, 8, 7, 7, 7, 6, 6, 6]);
    expect(() => gray8(g, 3)).toThrow(/размер/);
    expect(() => gray16(g)).toThrow(/16/);
    const rgb = encode({ width: 1, height: 1, color: 2, depth: 8, bytes: Uint8Array.from([10, 20, 30]) });
    expect([...gray8(rgb)]).toEqual([10]); // первый канал
    const g16 = encode({ width: 1, height: 1, color: 0, depth: 16, bytes: Uint8Array.from([1, 2]) });
    expect([...gray16(g16, 1)]).toEqual([258]);
    expect(() => gray8(g16)).toThrow(/8 бит/);
  });

  it('отказы: чересстрочный, палитра, малая глубина, порча', () => {
    const base = { width: 2, height: 2, color: 0, depth: 8, bytes: Uint8Array.from([1, 2, 3, 4]) };
    expect(() => decodePng(encode({ ...base, interlace: 1 }))).toThrow(/чересстрочные/);
    expect(() => decodePng(encode({ ...base, color: 3 }))).toThrow(/палитра/);
    expect(() => decodePng(encode({ ...base, depth: 4, bytes: Uint8Array.from([0x12, 0x34]) }))).toThrow(/4 бит/);
    expect(() => decodePng(Buffer.from('это не png'))).toThrow(/подписи/);
    const ok = encode(base);
    expect(() => decodePng(ok.subarray(0, ok.length - 5))).toThrow(/оборван/);
    const bad = Buffer.from(ok);
    bad[bad.length - 20]! ^= 1; // байт внутри IDAT
    expect(() => decodePng(bad)).toThrow(/контрольная сумма/);
    expect(() => decodePng(encode({ ...base, filter: () => 5 }))).toThrow(/фильтр/);
    // данных меньше, чем нужно по размеру из заголовка
    expect(() => decodePng(encode({ ...base, claimHeight: 3 }))).toThrow(/распаковано/);
  });
});
