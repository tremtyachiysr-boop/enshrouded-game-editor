// Простые операции над пикселями для сборщиков карты (раньше их делала сторонняя библиотека):
// вырезание окна, увеличение «ближайший сосед», размытие по Гауссу, уменьшение фильтром Ланцоша.
// Все массивы — 8 бит на канал, строка 0 сверху, каналы подряд.

/** Вырезает окно w×h с левым верхним углом (left, top). */
export function crop(src: Uint8Array, width: number, height: number, channels: number, left: number, top: number, w: number, h: number): Uint8Array {
  if (left < 0 || top < 0 || w <= 0 || h <= 0 || left + w > width || top + h > height) throw new Error(`окно ${left},${top} ${w}×${h} выходит за картинку ${width}×${height}`);
  const out = new Uint8Array(w * h * channels);
  for (let y = 0; y < h; y++) {
    const from = ((top + y) * width + left) * channels;
    out.set(src.subarray(from, from + w * channels), y * w * channels);
  }
  return out;
}

/** Увеличение в целое число раз без сглаживания: каждый пиксель становится квадратом k×k. */
export function upscaleNearest(src: Uint8Array, width: number, height: number, channels: number, k: number): Uint8Array {
  if (!Number.isInteger(k) || k < 1) throw new Error(`увеличение: множитель ${k}`);
  const W = width * k, out = new Uint8Array(W * height * k * channels);
  for (let y = 0; y < height; y++) {
    const row = y * k * W * channels;
    for (let x = 0; x < width; x++) {
      const s = (y * width + x) * channels;
      for (let j = 0; j < k; j++) for (let c = 0; c < channels; c++) out[row + (x * k + j) * channels + c] = src[s + c]!;
    }
    for (let j = 1; j < k; j++) out.copyWithin(row + j * W * channels, row, row + W * channels);
  }
  return out;
}

/**
 * Ядро Гаусса в целых числах, как его строит libvips (так размывала прежняя сборка):
 * отсчёты exp(−d²/2σ²) берутся, пока не упадут ниже 0,2, умножаются на 20 и округляются
 * ([5, 14, 20, 14, 5] для σ = 1,2), затем нормируются и переводятся в доли 1/2^exp с 7 значащими битами
 * ([11, 31, 44, 31, 11] / 128). Итог свёртки: (Σ пиксель·вес + половина) >> exp.
 */
export function gaussKernel(sigma: number, minAmpl = 0.2): { taps: number[]; exp: number } {
  if (!(sigma > 0)) throw new Error(`размытие: σ = ${sigma}`);
  const s2 = 2 * sigma * sigma, max = Math.min(5000, Math.floor(8 * sigma));
  let x = 0;
  for (; x < max; x++) if (Math.exp(-(x * x) / s2) < minAmpl) break;
  const r = Math.max(x - 1, 0);
  const raw: number[] = [];
  for (let d = -r; d <= r; d++) raw.push(Math.round(20 * Math.exp(-(d * d) / s2)));
  const sum = raw.reduce((p, q) => p + q, 0);
  const shift = Math.ceil(Math.log2(Math.max(...raw) / sum) + 1), exp = 7 - shift;
  if (exp < 1) throw new Error(`размытие: σ = ${sigma} слишком мала`);
  return { taps: raw.map((v) => Math.round((v / sum) * 2 ** exp)), exp };
}

/** Раздельная целочисленная свёртка одного канала: по горизонтали, затем по вертикали; после каждого прохода — округление. Края — повтор. */
function convolve(src: Uint8Array, width: number, height: number, taps: number[], exp: number): Uint8Array {
  const r = taps.length >> 1, half = 1 << (exp - 1), tmp = new Uint8Array(src.length), out = new Uint8Array(src.length);
  const fit = (v: number) => (v > 255 ? 255 : v);
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
    let a = half;
    for (let k = -r; k <= r; k++) a += taps[k + r]! * src[y * width + Math.min(width - 1, Math.max(0, x + k))]!;
    tmp[y * width + x] = fit(a >> exp);
  }
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
    let a = half;
    for (let k = -r; k <= r; k++) a += taps[k + r]! * tmp[Math.min(height - 1, Math.max(0, y + k)) * width + x]!;
    out[y * width + x] = fit(a >> exp);
  }
  return out;
}

/**
 * Размытие RGBA по Гауссу (σ в пикселях). Цвет перед размытием умножается на альфу и после делится
 * обратно — иначе на прозрачных краях проступает чёрный. Счёт целочисленный, 8 бит: так считала
 * прежняя сборка, и на её входах результат совпадает с ней до пикселя.
 */
export function blurRgba(src: Uint8Array, width: number, height: number, sigma: number): Uint8Array {
  if (src.length !== width * height * 4) throw new Error('размытие: размер массива не подходит');
  const { taps, exp } = gaussKernel(sigma);
  const n = width * height;
  const plane = (c: number) => {
    const p = new Uint8Array(n);
    if (c === 3) for (let i = 0; i < n; i++) p[i] = src[i * 4 + 3]!;
    else for (let i = 0; i < n; i++) p[i] = Math.floor(src[i * 4 + c]! * src[i * 4 + 3]! / 255);
    return convolve(p, width, height, taps, exp);
  };
  const out = new Uint8Array(src.length);
  const a = plane(3);
  for (let c = 0; c < 3; c++) {
    const p = plane(c);
    // деление обратно — в числах одинарной точности (множитель 255/альфа), дробная часть отбрасывается
    for (let i = 0; i < n; i++) out[i * 4 + c] = a[i]! > 0 ? Math.min(255, Math.floor(Math.fround(Math.fround(255 / a[i]!) * p[i]!))) : 0;
  }
  for (let i = 0; i < n; i++) out[i * 4 + 3] = a[i]!;
  return out;
}

/** Веса Ланцоша (a = 3) для уменьшения в shrink раз: целые, в долях 1/4096; первый отсчёт — floor(X) − half. */
function lanczosTaps(shrink: number, frac: number): { taps: Int32Array; half: number } {
  const A = 3, n = 2 * Math.round(A * shrink) + 1, half = n >> 1;
  const w = new Float64Array(n);
  let sum = 0;
  for (let i = 0; i < n; i++) {
    const xp = (i - half - frac) / shrink;
    const l = xp === 0 ? 1 : xp < -A || xp > A ? 0 : (A * Math.sin(Math.PI * xp) * Math.sin(Math.PI * xp / A)) / (Math.PI * Math.PI * xp * xp);
    w[i] = l; sum += l;
  }
  // дробная часть веса отбрасывается (не округляется): так считала прежняя сборка, результат совпадает с ней до пикселя
  return { taps: Int32Array.from(w, (v) => Math.trunc((v / sum) * 4096)), half };
}

/** Уменьшение вдоль одной оси (step — шаг между соседними отсчётами этой оси, в элементах массива). */
function reduceAxis(src: Uint8Array, lines: number, len: number, newLen: number, lineStep: number, step: number, channels: number, dst: Uint8Array, dstLineStep: number, dstStep: number): void {
  const shrink = len / newLen;
  const cache = new Map<number, { taps: Int32Array; half: number }>();
  for (let o = 0; o < newLen; o++) {
    const X = (o + 0.5) * shrink - 0.5, ix = Math.floor(X);
    const frac = Math.round((X - ix) * 64) / 64; // шаг 1/64 пикселя
    let k = cache.get(frac);
    if (!k) cache.set(frac, (k = lanczosTaps(shrink, frac)));
    const { taps, half } = k;
    for (let l = 0; l < lines; l++) for (let c = 0; c < channels; c++) {
      let a = 0;
      for (let i = 0; i < taps.length; i++) {
        const p = Math.min(len - 1, Math.max(0, ix - half + i));
        a += taps[i]! * src[l * lineStep + p * step + c]!;
      }
      const v = (a + 2048) >> 12;
      dst[l * dstLineStep + o * dstStep + c] = v < 0 ? 0 : v > 255 ? 255 : v;
    }
  }
}

/**
 * Уменьшение фильтром Ланцоша (a = 3), ядро растянуто на коэффициент уменьшения: сначала по вертикали,
 * потом по горизонтали, целочисленно (веса в 1/4096, округление к ближайшему), края — повтор.
 * Выбран он, а не усреднение 2×2: у Ланцоша деталь текстуры резче (усреднение — это уже следующий
 * уровень mip, получилась бы картинка мягче прежней), и это тот же фильтр, каким текстуры уменьшались раньше.
 */
export function downscaleLanczos3(src: Uint8Array, width: number, height: number, channels: number, newWidth: number, newHeight: number): Uint8Array {
  if (src.length !== width * height * channels) throw new Error('уменьшение: размер массива не подходит');
  if (newWidth > width || newHeight > height || newWidth < 1 || newHeight < 1) throw new Error(`уменьшение: ${width}×${height} → ${newWidth}×${newHeight}`);
  if (newWidth === width && newHeight === height) return src;
  let cur = src, h = height;
  if (newHeight !== height) {
    const v = new Uint8Array(width * newHeight * channels);
    // «линии» — столбцы: шаг между линиями = channels, шаг вдоль оси = строка
    reduceAxis(cur, width, height, newHeight, channels, width * channels, channels, v, channels, width * channels);
    cur = v; h = newHeight;
  }
  if (newWidth !== width) {
    const o = new Uint8Array(newWidth * h * channels);
    reduceAxis(cur, h, width, newWidth, width * channels, channels, channels, o, newWidth * channels, channels);
    cur = o;
  }
  return cur;
}
