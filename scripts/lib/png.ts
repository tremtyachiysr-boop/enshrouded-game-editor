// Свой декодер PNG для сборщиков (слои карты, текстуры земли): zlib из Node, остальное здесь.
// Умеет: серый, серый+альфа, RGB, RGBA; 8 и 16 бит на канал; все пять фильтров строк.
// Не умеет (явный отказ): чересстрочные PNG (Adam7), палитру, серый 1/2/4 бита.
// Контрольные суммы кусков проверяются. Цвет не трогаем: gAMA/iCCP/sRGB игнорируются — нужны сырые числа.
import { inflateSync } from 'node:zlib';

export type Png = {
  width: number;
  height: number;
  /** 1 — серый, 2 — серый+альфа, 3 — RGB, 4 — RGBA. */
  channels: 1 | 2 | 3 | 4;
  depth: 8 | 16;
  /** Отсчёты подряд (строка 0 сверху): Uint8Array при 8 битах, Uint16Array при 16. */
  data: Uint8Array | Uint16Array;
};

const SIGNATURE = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
const CHANNELS: Record<number, 1 | 2 | 3 | 4> = { 0: 1, 2: 3, 4: 2, 6: 4 };

let crcTable: Uint32Array | null = null;
function crc32(buf: Uint8Array, from: number, to: number): number {
  if (!crcTable) {
    crcTable = new Uint32Array(256);
    for (let n = 0; n < 256; n++) {
      let c = n;
      for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
      crcTable[n] = c >>> 0;
    }
  }
  let c = 0xffffffff;
  for (let i = from; i < to; i++) c = crcTable[(c ^ buf[i]!) & 0xff]! ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

export function decodePng(file: Uint8Array): Png {
  if (file.length < 8 || SIGNATURE.some((b, i) => file[i] !== b)) throw new Error('PNG: нет подписи файла');
  const view = new DataView(file.buffer, file.byteOffset, file.byteLength);
  let at = 8;
  let head: { width: number; height: number; depth: number; color: number } | null = null;
  const idat: Uint8Array[] = [];
  let ended = false;
  while (!ended) {
    if (at + 12 > file.length) throw new Error('PNG: файл оборван');
    const len = view.getUint32(at);
    const type = String.fromCharCode(file[at + 4]!, file[at + 5]!, file[at + 6]!, file[at + 7]!);
    const body = at + 8, end = body + len;
    if (end + 4 > file.length) throw new Error(`PNG: кусок ${type} оборван`);
    if (crc32(file, at + 4, end) !== view.getUint32(end)) throw new Error(`PNG: контрольная сумма куска ${type} не сходится`);
    if (!head && type !== 'IHDR') throw new Error('PNG: первый кусок не IHDR');
    if (type === 'IHDR') {
      if (head || len !== 13) throw new Error('PNG: неверный IHDR');
      head = { width: view.getUint32(body), height: view.getUint32(body + 4), depth: file[body + 8]!, color: file[body + 9]! };
      if (file[body + 10] !== 0 || file[body + 11] !== 0) throw new Error('PNG: неизвестный способ сжатия или фильтра');
      if (file[body + 12] !== 0) throw new Error('PNG: чересстрочные файлы (Adam7) не поддерживаются');
    } else if (type === 'IDAT') {
      idat.push(file.subarray(body, end));
    } else if (type === 'IEND') {
      ended = true;
    }
    at = end + 4;
  }
  if (!head) throw new Error('PNG: нет IHDR');
  const { width, height, depth, color } = head;
  const channels = CHANNELS[color];
  if (!channels) throw new Error(color === 3 ? 'PNG: палитра не поддерживается' : `PNG: неизвестный вид цвета ${color}`);
  if (depth !== 8 && depth !== 16) throw new Error(`PNG: ${depth} бит на канал не поддерживается (нужно 8 или 16)`);
  if (width === 0 || height === 0) throw new Error('PNG: нулевой размер');
  if (!idat.length) throw new Error('PNG: нет данных (IDAT)');

  const bpp = channels * (depth / 8); // байт на пиксель
  const stride = width * bpp;
  const packed = idat.length === 1 ? idat[0]! : Buffer.concat(idat);
  let raw: Buffer;
  try {
    raw = inflateSync(packed);
  } catch (e) {
    throw new Error(`PNG: данные не распаковались (${(e as Error).message})`);
  }
  if (raw.length !== (stride + 1) * height) throw new Error(`PNG: распаковано ${raw.length} байт, а нужно ${(stride + 1) * height}`);

  // снимаем фильтры на месте: строка y начинается в raw[y·(stride+1)] с байта вида фильтра
  const px = new Uint8Array(stride * height);
  for (let y = 0; y < height; y++) {
    const src = y * (stride + 1) + 1, dst = y * stride, up = dst - stride;
    const filter = raw[src - 1]!;
    switch (filter) {
      case 0:
        px.set(raw.subarray(src, src + stride), dst);
        break;
      case 1:
        for (let i = 0; i < stride; i++) px[dst + i] = raw[src + i]! + (i >= bpp ? px[dst + i - bpp]! : 0);
        break;
      case 2:
        for (let i = 0; i < stride; i++) px[dst + i] = raw[src + i]! + (y ? px[up + i]! : 0);
        break;
      case 3:
        for (let i = 0; i < stride; i++) {
          const a = i >= bpp ? px[dst + i - bpp]! : 0, b = y ? px[up + i]! : 0;
          px[dst + i] = raw[src + i]! + ((a + b) >> 1);
        }
        break;
      case 4:
        for (let i = 0; i < stride; i++) {
          const a = i >= bpp ? px[dst + i - bpp]! : 0, b = y ? px[up + i]! : 0, c = i >= bpp && y ? px[up + i - bpp]! : 0;
          const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c);
          px[dst + i] = raw[src + i]! + (pa <= pb && pa <= pc ? a : pb <= pc ? b : c);
        }
        break;
      default:
        throw new Error(`PNG: неизвестный фильтр строки ${filter}`);
    }
  }
  if (depth === 8) return { width, height, channels, depth, data: px };
  const wide = new Uint16Array(width * height * channels); // в файле старший байт первый
  for (let i = 0; i < wide.length; i++) wide[i] = (px[2 * i]! << 8) | px[2 * i + 1]!;
  return { width, height, channels, depth, data: wide };
}

/** Один канал картинки отдельным массивом (того же типа, что data). */
export function pngChannel(png: Png, channel: number): Uint8Array | Uint16Array {
  if (channel < 0 || channel >= png.channels) throw new Error(`PNG: канала ${channel} нет (каналов ${png.channels})`);
  if (png.channels === 1) return png.data;
  const n = png.width * png.height;
  const out = png.depth === 8 ? new Uint8Array(n) : new Uint16Array(n);
  for (let i = 0; i < n; i++) out[i] = png.data[i * png.channels + channel]!;
  return out;
}

/** Первый канал PNG с 8 битами (серый слой карты). size — ожидаемая сторона квадрата. */
export function gray8(file: Uint8Array, size?: number): Uint8Array {
  const png = decodePng(file);
  if (png.depth !== 8) throw new Error('PNG: ожидались 8 бит на канал');
  if (size !== undefined && (png.width !== size || png.height !== size)) throw new Error(`PNG: размер ${png.width}×${png.height}, а нужен ${size}×${size}`);
  return pngChannel(png, 0) as Uint8Array;
}

/** Серый PNG с 16 битами (высоты). */
export function gray16(file: Uint8Array, size?: number): Uint16Array {
  const png = decodePng(file);
  if (png.depth !== 16 || png.channels !== 1) throw new Error('PNG: ожидался серый с 16 битами');
  if (size !== undefined && (png.width !== size || png.height !== size)) throw new Error(`PNG: размер ${png.width}×${png.height}, а нужен ${size}×${size}`);
  return png.data as Uint16Array;
}

/** RGB 8 бит (альфа отбрасывается, серый раскрывается). */
export function rgb8(png: Png): Uint8Array {
  if (png.depth !== 8) throw new Error('PNG: ожидались 8 бит на канал');
  const n = png.width * png.height, d = png.data, c = png.channels;
  if (c === 3) return d as Uint8Array;
  const out = new Uint8Array(n * 3);
  for (let i = 0; i < n; i++) {
    out[i * 3] = d[i * c]!;
    out[i * 3 + 1] = d[i * c + (c === 4 ? 1 : 0)]!;
    out[i * 3 + 2] = d[i * c + (c === 4 ? 2 : 0)]!;
  }
  return out;
}
