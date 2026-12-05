// Фон карты «как местность»: готовой картинки в игре нет (карту рисует шейдер), поэтому рисуем сами из слоёв игры.
// Слои `данные-игры/ассеты-карта` (все — строка 0 = север): высота 1280² (16 бит, 1/16 м), DetailHeight-тень 2560²,
// FogZone R 1280², вода 1280² (WaterChunkResource), биомы (из build-map). Плюс настоящие позиции деревьев/кустов/камней/построек
// (scripts/lib/map-entities.ts).
// Рендер идёт по окну мира (x0, zTop, span м, N пикселей): сейчас целый мир 2560², потом можно плитки 1 м.
// Детерминированно: шум — хеш решётки, случайность предметов — хеш их номера. Только типизированные массивы.
// Без node:* — работает и в фоновом потоке окна: слои читаются через MapSource.
import { VEG, extractEntities, type Entities } from './map-entities';
import { gray16Of, gray8Of, type MapSource } from './map-source';
import { TEX_NAMES, TEX_SET, loadTex, texSample, type Tex } from './map-textures';

// земля из настоящих текстур игры (вариант B2 пробы textures-trial): период 4 м, контраст детали ×1.6 (скалы ещё ×1.5), пятна травы
const TEX_P = 4, TEX_DC = 1.6, TEX_ROCK_DC = 1.5, TEX_PATCH = 0.8;

const W = 10240;
const R = 1280; // исходные сетки: клетки по 8 м
const VOID_H = 9085 / 16; // плоское дно за краем суши, м

type RGB = [number, number, number];
const BIOMES = ['Grassland', 'Steppes', 'Desert', 'Deepforest', 'ColdHeights', 'TallTrees', 'Wetland', 'AncientLand'];
//        сочная трава      сухая трава       скала             земля под деревьями
const PAL: RGB[][] = [
  [[100, 150, 56], [148, 172, 80], [126, 122, 108], [84, 110, 50]], // Grassland
  [[168, 152, 64], [198, 182, 98], [150, 132, 94], [140, 128, 60]], // Steppes
  [[204, 168, 148], [230, 204, 184], [172, 134, 116], [170, 140, 112]], // Desert
  [[80, 128, 46], [118, 150, 62], [108, 110, 98], [62, 98, 40]], // Deepforest
  [[112, 112, 92], [138, 132, 108], [118, 118, 120], [92, 94, 78]], // ColdHeights
  [[68, 90, 36], [106, 118, 50], [94, 96, 82], [54, 70, 30]], // TallTrees
  [[112, 148, 58], [158, 174, 86], [118, 120, 102], [88, 116, 50]], // Wetland
  [[40, 34, 40], [62, 50, 58], [28, 26, 30], [34, 30, 34]], // AncientLand
];
// скалы в зелёных биомах темнее (мшистый камень, а не светлый песок)
const PALX: RGB[][] = PAL.map((p, k) => p.map((c, ci) => (ci === 2 && [0, 1, 3, 5, 6].includes(k) ? (c.map((v) => v * 0.72) as RGB) : c)));
const VOID: RGB =[78, 46, 104], SHROUD: RGB = [94, 52, 128], SNOW: RGB = [238, 240, 244];
const WATER_D: RGB = [52, 118, 160], WATER_S: RGB = [96, 164, 192];
const LAVA: RGB = [178, 68, 26], LAVA_H: RGB = [226, 132, 48];
const HEATHER: RGB = [118, 92, 74], JUNIPER: RGB = [88, 98, 56]; // долины Альбаневских вершин: вереск — бурые, можжевельник — оливковые
const SNOW_COLD = 1340, SNOW_GRASS = 1085;

// ---------- шум ----------
function hsh(ix: number, iy: number, seed: number): number {
  let h = Math.imul(ix, 374761393) ^ Math.imul(iy, 668265263) ^ Math.imul(seed, -1640531535);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967295;
}
function vnoise(x: number, y: number, seed: number): number {
  const xi = Math.floor(x), yi = Math.floor(y), fx = x - xi, fy = y - yi;
  const u = fx * fx * (3 - 2 * fx), v = fy * fy * (3 - 2 * fy);
  const a = hsh(xi, yi, seed), b = hsh(xi + 1, yi, seed), c = hsh(xi, yi + 1, seed), d = hsh(xi + 1, yi + 1, seed);
  return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
}
function fbm(X: number, Z: number, wl: number, oct: number, seed: number): number {
  let s = 0, amp = 0.5, nrm = 0, f = 1 / wl;
  for (let o = 0; o < oct; o++) { s += amp * vnoise(X * f, Z * f, seed + o); nrm += amp; amp *= 0.5; f *= 2; }
  return s / nrm;
}
const clamp = (v: number, a: number, b: number) => (v < a ? a : v > b ? b : v);
const smooth = (e0: number, e1: number, v: number) => { const t = clamp((v - e0) / (e1 - e0), 0, 1); return t * t * (3 - 2 * t); };

// ---------- сетки ----------
/** Гауссово размытие (раздельное, края — повтор крайних значений). */
function blur(a: Float32Array, w: number, h: number, sigma: number): Float32Array {
  const r = Math.max(1, Math.floor(sigma * 3 + 0.5));
  const k = new Float32Array(2 * r + 1);
  let sum = 0;
  for (let i = -r; i <= r; i++) { k[i + r] = Math.exp(-0.5 * (i / sigma) ** 2); sum += k[i + r]!; }
  for (let i = 0; i < k.length; i++) k[i]! /= sum;
  const tmp = new Float32Array(w * h), out = new Float32Array(w * h);
  for (let y = 0; y < h; y++) {
    const o = y * w;
    for (let x = 0; x < w; x++) {
      let s = 0;
      for (let i = -r; i <= r; i++) s += k[i + r]! * a[o + clamp(x + i, 0, w - 1)]!;
      tmp[o + x] = s;
    }
  }
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      let s = 0;
      for (let i = -r; i <= r; i++) s += k[i + r]! * tmp[clamp(y + i, 0, h - 1) * w + x]!;
      out[y * w + x] = s;
    }
  }
  return out;
}
/** Билинейная выборка сетки R² (строка 0 = север) по мировым координатам, м. */
function sample(A: Float32Array, X: number, Z: number): number {
  const u = clamp(X / W * R - 0.5, 0, R - 1.001), v = clamp((W - Z) / W * R - 0.5, 0, R - 1.001);
  const ui = u | 0, vi = v | 0, tu = u - ui, tv = v - vi, i = vi * R + ui;
  const a = A[i]!, b = A[i + 1]!, c = A[i + R]!, d = A[i + R + 1]!;
  return a + (b - a) * tu + (c - a) * tv + (a - b - c + d) * tu * tv;
}
function sampleN(A: Float32Array, n: number, X: number, Z: number): number {
  const u = clamp(X / W * n - 0.5, 0, n - 1.001), v = clamp((W - Z) / W * n - 0.5, 0, n - 1.001);
  const ui = u | 0, vi = v | 0, tu = u - ui, tv = v - vi, i = vi * n + ui;
  const a = A[i]!, b = A[i + 1]!, c = A[i + n]!, d = A[i + n + 1]!;
  return a + (b - a) * tu + (c - a) * tv + (a - b - c + d) * tu * tv;
}
function sampleU8(A: Uint8Array, n: number, X: number, Z: number): number {
  const u = clamp(X / W * n - 0.5, 0, n - 1.001), v = clamp((W - Z) / W * n - 0.5, 0, n - 1.001);
  const ui = u | 0, vi = v | 0, tu = u - ui, tv = v - vi, i = vi * n + ui;
  const a = A[i]!, b = A[i + 1]!, c = A[i + n]!, d = A[i + n + 1]!;
  return a + (b - a) * tu + (c - a) * tv + (a - b - c + d) * tu * tv;
}
/** Первый канал слоя (PNG 8 бит) со стороной size. */
const gray = async (src: MapSource, path: string, size: number): Promise<Uint8Array> => gray8Of(await src.layer(path), size, path);

/** Высоты мира: 1280², 16 бит, 1/16 м, строка 0 = север. */
export const loadHeights = async (src: MapSource): Promise<Uint16Array> => gray16Of(await src.layer('world-baseheight-16bit-1280'), R, 'world-baseheight-16bit-1280');

export type BackgroundInput = {
  heights: Uint16Array; // 1280², строка 0 = север
  biomes: string[]; // 1280², строка 0 = север
  voidH?: number; // не используется (дно считаем по 9085/16)
};

export const DETAIL_N = 10240; // DetailHeight целиком: 1 м/пикс

/** Читает DetailHeight 1 м (10240², строка 0 = север) из слоёв `detail-1m/{col}_{row}` (их делает `ens map-layers`). */
export async function loadDetail1m(src: MapSource, buf?: Uint8Array): Promise<Uint8Array> {
  const out = buf ?? new Uint8Array(DETAIL_N * DETAIL_N);
  for (let c = 0; c < 10; c++) for (let r = 0; r < 10; r++) {
    const t = await gray(src, `detail-1m/${c}_${r}`, 1024);
    for (let y = 0; y < 1024; y++) out.set(t.subarray(y * 1024, y * 1024 + 1024), (r * 1024 + y) * DETAIL_N + c * 1024);
  }
  return out;
}
/** Уменьшение в 2 раза (по среднему): 5120², 2 м/пикс. */
export function halveDetail(full: Uint8Array): Uint8Array {
  const n = DETAIL_N / 2, out = new Uint8Array(n * n);
  for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
    const i = 2 * y * DETAIL_N + 2 * x;
    out[y * n + x] = (full[i]! + full[i + 1]! + full[i + DETAIL_N]! + full[i + DETAIL_N + 1]! + 2) >> 2;
  }
  return out;
}

/** Всё, что считается один раз на мир и не зависит от окна. */
export type WorldLayers = {
  Hm: Float32Array; SLOPE: Float32Array; TPI: Float32Array; WAT: Float32Array | null; FOG: Float32Array;
  SH: Float32Array; shN: number; SHF: Uint8Array | null; SHH: Uint8Array | null; BW: Float32Array[]; ents: Entities;
  tex: Map<string, Tex>; // текстуры земли игры (map-textures.ts)
};

/** detail: уже прочитанный DetailHeight 1 м (и его половина) — для окон мельче 4 м/пикс; если не дан, тени берутся из 4 м.
 *  entities: готовые сущности (кэш Node или общие на все плитки); не даны — читаются из выгрузки (дорого). */
export async function loadWorldLayers(src: MapSource, inp: BackgroundInput, detail?: { full: Uint8Array; half: Uint8Array } | null, entities?: Entities): Promise<WorldLayers> {
  const { heights, biomes } = inp;
  const Hm = Float32Array.from(heights, (v) => v / 16);
  // уклон (тангенс) и положение в рельефе (высота − среднее по ~110 м; ложбины < 0)
  const SLOPE = new Float32Array(R * R);
  for (let y = 0; y < R; y++) for (let x = 0; x < R; x++) {
    const x0 = Math.max(0, x - 1), x1 = Math.min(R - 1, x + 1), y0 = Math.max(0, y - 1), y1 = Math.min(R - 1, y + 1);
    const gx = (Hm[y * R + x1]! - Hm[y * R + x0]!) / (x1 - x0), gy = (Hm[y1 * R + x]! - Hm[y0 * R + x]!) / (y1 - y0);
    SLOPE[y * R + x] = Math.hypot(gx, gy) / 8;
  }
  const bl = blur(Hm, R, R, 14);
  const TPI = new Float32Array(R * R);
  for (let i = 0; i < R * R; i++) TPI[i] = Hm[i]! - bl[i]!;
  const fogRaw = await gray(src, 'world-fogzone-R-1280', R);
  const FOG = blur(Float32Array.from(fogRaw), R, R, 1.5);
  const watRaw = await gray(src, 'world-water-1280', R);
  const WAT = blur(Float32Array.from(watRaw, (v) => (v > 0 ? 1 : 0)), R, R, 1.6);
  const shN = 2560;
  const shRaw = await gray(src, 'world-detailshade-2560', shN);
  const SH = Float32Array.from(shRaw, (v) => (v - 127) / 127);
  // веса биомов: размытая маска каждого (σ 2 клетки)
  const idx = Uint8Array.from(biomes, (b) => Math.max(0, BIOMES.indexOf(b)));
  const BW = BIOMES.map((_, k) => blur(Float32Array.from(idx, (v) => (v === k ? 1 : 0)), R, R, 2));
  const ents = entities ?? await extractEntities(src, heights);
  const tex = await loadTex(src, TEX_NAMES);
  return { Hm, SLOPE, TPI, WAT, FOG, SH, shN, SHF: detail?.full ?? null, SHH: detail?.half ?? null, BW, ents, tex };
}

export type Window = { x0: number; zTop: number; span: number; N: number }; // окно мира: левый край, верхний край (z), размер, м; пикселей N×N

/** Рендер окна мира в RGB-буфер N×N×3 (строка 0 = север). */
export function renderWindow(L: WorldLayers, win: Window): Uint8Array {
  const tc = new Float64Array(3);
  const cls = [new Float64Array(3), new Float64Array(3), new Float64Array(3), new Float64Array(3)];
  const snowTex = L.tex.get('snow')!;
  const { x0, zTop: zt, span, N } = win;
  const mpp = span / N, NN = N * N;
  const e = L.ents;
  // тени рельефа: окна мельче 4 м/пикс берут DetailHeight 1 м (для ~2 м — его уменьшенную половину)
  const shArr = L.SHF && mpp < 1.5 ? L.SHF : L.SHH && mpp < 3 ? L.SHH : null;
  const shArrN = shArr === L.SHF ? DETAIL_N : DETAIL_N / 2;

  // ---------- полог из настоящих деревьев, кустов, камней ----------
  const asum = new Float32Array(NN), can = new Float32Array(NN), tsum = new Float32Array(NN);
  const cr = new Float32Array(NN), cg = new Float32Array(NN), cb_ = new Float32Array(NN);
  const dHeather = new Float32Array(NN), dJuniper = new Float32Array(NN);
  const kRad = VEG.map((v) => v.radius), kH = VEG.map((v) => v.height), kTree = VEG.map((v) => (v.layer === 'tree' ? 1 : 0));
  const kHeather = VEG.map((v) => v.tag === 'heather'), kJuniper = VEG.map((v) => v.tag === 'juniper');
  for (let n = 0; n < e.x.length; n++) {
    const fx = (e.x[n]! - x0) / mpp, fy = (zt - e.z[n]!) / mpp;
    if (fx < -12 || fx > N + 12 || fy < -12 || fy > N + 12) continue;
    const k = e.k[n]!, sc = e.s[n]!;
    const r1 = hsh(n, 1, 7), r2 = hsh(n, 2, 7), r3 = hsh(n, 3, 7);
    const br = 0.82 + 0.36 * r1, col = VEG[k]!.color;
    const cR = col[0] * br * (0.94 + 0.12 * r2), cG = col[1] * br, cB = col[2] * br;
    const rp = kRad[k]! * sc * (0.85 + 0.3 * r3) / mpp, hg = kH[k]! * sc, ist = kTree[k]!;
    const r = Math.max(rp, 0.56), area = Math.min(1, (rp / 0.56) ** 2);
    const w = Math.ceil(rp + 0.5), ix = Math.floor(fx), iy = Math.floor(fy);
    if (kHeather[k] || kJuniper[k]) {
      const qx = ix, qy = iy;
      if (qx >= 0 && qx < N && qy >= 0 && qy < N) (kHeather[k] ? dHeather : dJuniper)[qy * N + qx]! += 1;
    }
    for (let dy = -w; dy <= w; dy++) {
      const qy = iy + dy;
      if (qy < 0 || qy >= N) continue;
      for (let dx = -w; dx <= w; dx++) {
        const qx = ix + dx;
        if (qx < 0 || qx >= N) continue;
        const d = Math.hypot(qx + 0.5 - fx, qy + 0.5 - fy);
        const a = clamp(r - d + 0.5, 0, 1) * area;
        if (a <= 0) continue;
        const q = qy * N + qx;
        asum[q]! += a; cr[q]! += cR * a; cg[q]! += cG * a; cb_[q]! += cB * a; tsum[q]! += a * ist;
        const hh = hg * Math.sqrt(clamp(1 - (d / (r + 0.5)) ** 2, 0, 1)) * Math.min(1, a * 1.5);
        if (hh > can[q]!) can[q] = hh;
      }
    }
  }
  const tcl = new Float32Array(NN);
  for (let i = 0; i < NN; i++) tcl[i] = Math.min(1, tsum[i]!);
  // тень от крон — на юго-восток (сдвиг без заворота); земля под лесом темнее
  const sh = Math.max(1, Math.round(5 / mpp));
  const shifted = new Float32Array(NN);
  for (let y = sh; y < N; y++) for (let x = sh; x < N; x++) shifted[y * N + x] = tcl[(y - sh) * N + x - sh]!;
  const shadow = blur(shifted, N, N, Math.max(0.6, 2.5 / mpp));
  const under = blur(tcl, N, N, Math.max(1, 10 / mpp));
  // постройки/руины: плотность объектов — бледные пятна
  const pd0 = new Float32Array(NN);
  for (let n = 0; n < e.px.length; n++) {
    const qx = Math.floor((e.px[n]! - x0) / mpp), qy = Math.floor((zt - e.pz[n]!) / mpp);
    if (qx >= 0 && qx < N && qy >= 0 && qy < N) pd0[qy * N + qx]! += 1;
  }
  const pd = blur(pd0, N, N, Math.max(0.8, 3 / mpp));
  // плотность вереска и можжевельника (на 100 м²): окраска долин Альбаневских вершин
  const sigD = Math.max(1, 14 / mpp), dens = 100 / (mpp * mpp);
  const dH = blur(dHeather, N, N, sigD), dJ = blur(dJuniper, N, N, sigD);
  // объём кроны: градиент карты высот (свет с северо-запада)
  const canB = blur(can, N, N, 0.6), can2 = blur(can, N, N, 2);

  // ---------- по пикселям ----------
  const out = new Uint8Array(NN * 3);
  const w8 = new Float64Array(8);
  const L8 = BIOMES.length;
  for (let py = 0; py < N; py++) {
    const Z = zt - (py + 0.5) * mpp;
    for (let px = 0; px < N; px++) {
      const i = py * N + px, X = x0 + (px + 0.5) * mpp;
      const h = sampleN(L.Hm, R, X, Z);
      const land = smooth(VOID_H + 4, VOID_H + 26, h);
      const cloud = fbm(X, Z, 140, 5, 71);
      let r: number, g: number, b: number;
      if (land <= 0) {
        const vt = 0.8 + 0.34 * cloud + 0.1 * (fbm(X, Z, 26, 3, 73) - 0.5);
        out[i * 3] = clamp(Math.round(VOID[0] * vt), 0, 255); out[i * 3 + 1] = clamp(Math.round(VOID[1] * vt), 0, 255); out[i * 3 + 2] = clamp(Math.round(VOID[2] * vt), 0, 255);
        continue;
      }
      const slope = sample(L.SLOPE, X, Z), shade = shArr ? (sampleU8(shArr, shArrN, X, Z) - 127) / 127 : sampleN(L.SH, L.shN, X, Z), tpi = sample(L.TPI, X, Z);
      const nBig = fbm(X, Z, 280, 5, 11), nMid = fbm(X, Z, 60, 4, 23), nFine = fbm(X, Z, Math.max(6, mpp * 2.5), 3, 37);
      // границы биомов: размытые + «рваные» (искажение координат шумом)
      const Xw = X + (fbm(X, Z, 180, 3, 51) - 0.5) * 90, Zw = Z + (fbm(X, Z, 180, 3, 61) - 0.5) * 90;
      let tot = 1e-6;
      for (let k = 0; k < L8; k++) { w8[k] = sample(L.BW[k]!, Xw, Zw); tot += w8[k]!; }
      let lr = 0, lg = 0, lb = 0, dr = 0, dg = 0, db = 0, rr = 0, rg = 0, rb = 0, sr = 0, sg = 0, sb = 0;
      for (let k = 0; k < L8; k++) {
        const wk = w8[k]! / tot; w8[k] = wk;
        const p = PAL[k]!;
        lr += wk * p[0]![0]; lg += wk * p[0]![1]; lb += wk * p[0]![2];
        dr += wk * p[1]![0]; dg += wk * p[1]![1]; db += wk * p[1]![2];
        rr += wk * p[2]![0]; rg += wk * p[2]![1]; rb += wk * p[2]![2];
        sr += wk * p[3]![0]; sg += wk * p[3]![1]; sb += wk * p[3]![2];
      }
      const wGrass = w8[0]!, wCold = w8[4]!, wAnc = w8[7]!;
      // земля: классы (сочная, сухая, скала, под деревьями) — текстуры игры по весам биомов, цвет — наша палитра × деталь текстуры.
      // Сочная/сухая трава пятнами; ложбины сочнее, гребни суше
      const antiMix = smooth(0.35, 0.65, fbm(X, Z, TEX_P * 5, 2, 131));
      const patchN = fbm(X, Z, 38, 3, 141) - 0.5; // крупные мягкие пятна сочной/сухой травы
      const dryness = clamp(0.5 + (nBig - 0.5) * 1.6 + (nMid - 0.5) * 0.7 + clamp(tpi / 25, -0.4, 0.4) + patchN * TEX_PATCH * 2.2, 0, 1);
      const strata = (0.9 + 0.2 * fbm(X + h * 3, Z + h * 3, 25, 3, 71)) * (1 + wCold * (0.1 + 0.12 * Math.sin(h * 1.3 + 7 * nMid))); // в горах светлее и со слоистостью
      // скала: по уклону (шероховатость DetailHeight — совсем слабо, иначе серые «кольца» вокруг холмов)
      const rough = Math.abs(shade);
      let rk = smooth(1.25, 2.0, slope + rough * 0.04 + (nMid - 0.5) * 0.35);
      if (wCold > 0.01) rk = Math.max(rk, wCold * smooth(0.3, 0.8, slope + rough * 0.15 + (nMid - 0.5) * 0.3));
      const us = clamp(under[i]! * 1.2, 0, 0.75) * (1 - rk); // земля под пологом
      for (let c = 0; c < 4; c++) { cls[c]![0] = cls[c]![1] = cls[c]![2] = 0; }
      let wsum = 0;
      for (let k = 0; k < L8; k++) {
        const wk = w8[k]!; if (wk < 0.03) continue;
        wsum += wk;
        const set = TEX_SET[k]!;
        for (let c = 0; c < 4; c++) {
          if (c === 2 && rk <= 0.004) continue;
          if (c === 3 && us <= 0.01) continue;
          if (c === 0 && dryness >= 0.995) continue;
          if (c === 1 && dryness <= 0.005) continue;
          const tx = L.tex.get(set[c]!)!;
          texSample(tx, X, Z, TEX_P, mpp, antiMix, tc);
          const pc = PALX[k]![c]!;
          const dl = (0.3 * tc[0]! + 0.59 * tc[1]! + 0.11 * tc[2]!) / tx.lum;
          const cdc = c === 2 ? TEX_DC * TEX_ROCK_DC : TEX_DC, wr = c === 2 ? 0.85 : 0.5;
          const dd = (v: number) => clamp(1 + (v - 1) * cdc, 0.35, 2.0);
          cls[c]![0] += wk * pc[0] * dd((1 - wr) * dl + wr * tc[0]! / tx.mean[0]);
          cls[c]![1] += wk * pc[1] * dd((1 - wr) * dl + wr * tc[1]! / tx.mean[1]);
          cls[c]![2] += wk * pc[2] * dd((1 - wr) * dl + wr * tc[2]! / tx.mean[2]);
        }
      }
      const iw = 1 / Math.max(wsum, 1e-6);
      const lush = cls[0]!, dry = cls[1]!, rock = cls[2]!, und = cls[3]!;
      r = (lush[0]! + (dry[0]! - lush[0]!) * dryness) * iw; g = (lush[1]! + (dry[1]! - lush[1]!) * dryness) * iw; b = (lush[2]! + (dry[2]! - lush[2]!) * dryness) * iw;
      const fm = 1;
      // Альбаневские вершины: долины бурые (вереск) и оливковые (можжевельник) по плотности кустов
      if (wCold > 0.01) {
        const tH = smooth(0.15, 1.2, dH[i]! * dens) * wCold * 0.8, tJ = smooth(0.15, 1.2, dJ[i]! * dens) * wCold * 0.8;
        r += (HEATHER[0] * fm - r) * tH; g += (HEATHER[1] * fm - g) * tH; b += (HEATHER[2] * fm - b) * tH;
        r += (JUNIPER[0] * fm - r) * tJ; g += (JUNIPER[1] * fm - g) * tJ; b += (JUNIPER[2] * fm - b) * tJ;
      }
      if (rk > 0.004) { r += (rock[0]! * iw * strata - r) * rk; g += (rock[1]! * iw * strata - g) * rk; b += (rock[2]! * iw * strata - b) * rk; }
      if (us > 0.01) { r += (und[0]! * iw - r) * us; g += (und[1]! * iw - g) * us; b += (und[2]! * iw - b) * us; }
      // постройки/руины: бледные пятна
      const built = clamp(pd[i]! * (mpp * mpp / 16) * 1.6, 0, 0.6);
      const bR = 158 * (1 - wAnc) + 112 * wAnc, bG = 150 * (1 - wAnc) + 96 * wAnc, bB = 138 * (1 - wAnc) + 120 * wAnc;
      r += (bR - r) * built; g += (bG - g) * built; b += (bB - b) * built;
      // лава и кристаллы Колыбели (процедурно, настоящих данных нет): жилы шума в ложбинах, немного и тёмные
      let lava = 0;
      if (wAnc > 0.02) {
        const veins = 1 - Math.abs(fbm(X, Z, 170, 4, 91) - 0.5) * 2;
        lava = wAnc * smooth(0.952, 0.985, veins + clamp(-tpi / 40, 0, 0.1) - smooth(1150, 1500, h) * 0.5) * (1 - smooth(0.5, 0.9, slope)) * 0.6;
        if (lava > 0) {
          const t = smooth(0.965, 0.995, veins);
          r += (LAVA[0] + (LAVA_H[0] - LAVA[0]) * t - r) * lava; g += (LAVA[1] + (LAVA_H[1] - LAVA[1]) * t - g) * lava; b += (LAVA[2] + (LAVA_H[2] - LAVA[2]) * t - b) * lava;
        }
        const cry = wAnc * smooth(0.70, 0.78, fbm(X, Z, 45, 3, 95)) * smooth(0.5, 0.6, fbm(X, Z, 300, 2, 96)) * 0.55;
        r += (120 - r) * cry; g += (92 - g) * cry; b += (150 - b) * cry;
      }
      // снег: своя линия у биома, рваный край, на крутых склонах меньше
      const line = wCold * SNOW_COLD + wGrass * SNOW_GRASS + (1 - wCold - wGrass) * 4000 + (nMid - 0.5) * 150 + (nFine - 0.5) * 50;
      const snow = smooth(line, line + 90, h) * (1 - 0.75 * smooth(0.75, 1.5, slope + rough * 0.2));
      if (snow > 0.01) {
        texSample(snowTex, X, Z, TEX_P * 2, mpp, 0, tc);
        const sd = clamp((0.3 * tc[0]! + 0.59 * tc[1]! + 0.11 * tc[2]!) / snowTex.lum, 0.85, 1.08);
        r += (SNOW[0] * sd - r) * snow * 0.95; g += (SNOW[1] * sd - g) * snow * 0.95; b += (SNOW[2] * sd - b) * snow * 0.95;
      }
      // свет: мелкий рельеф (DetailHeight) + тени крон; лава светится сама
      const lit = 1 + shade * 1.55;
      const lf = 1 + (lit * (1 - 0.33 * shadow[i]! * (1 - snow * 0.5)) - 1) * (1 - lava * 0.8);
      r *= lf; g *= lf; b *= lf;
      // полог: цвет сущностей + объём
      const al = 1 - Math.exp(-1.6 * asum[i]!);
      if (al > 0.002) {
        const inv = 1 / Math.max(asum[i]!, 1e-4);
        const x1 = Math.min(N - 1, px + 1), x0_ = Math.max(0, px - 1), y1 = Math.min(N - 1, py + 1), y0 = Math.max(0, py - 1);
        const gxc = (canB[py * N + x1]! - canB[py * N + x0_]!) / (x1 - x0_), gyc = (canB[y1 * N + px]! - canB[y0 * N + px]!) / (y1 - y0);
        const cl = clamp((gxc + gyc) / mpp * 0.5, -0.45, 0.5);
        const top = clamp(can[i]! / Math.max(can2[i]!, 1e-3) - 0.6, 0, 0.8) * 0.3;
        const vf = (0.70 + top + cl) * (0.9 + 0.2 * lit), ts = snow * 0.55;
        const vr = cr[i]! * inv * vf, vg = cg[i]! * inv * vf, vb = cb_[i]! * inv * vf;
        r += (vr + (SNOW[0] - vr) * ts - r) * al; g += (vg + (SNOW[1] - vg) * ts - g) * al; b += (vb + (SNOW[2] - vb) * ts - b) * al;
      }
      // вода (маска из WaterChunkResource, 8 м; край сглажен и изрезан шумом)
      if (L.WAT) {
        const wv = sample(L.WAT, X, Z) + (nFine - 0.5) * 0.25;
        if (wv > 0.25) {
          const wm = smooth(0.42, 0.58, wv), deep = smooth(0.6, 1.0, wv), wf = 0.96 + 0.08 * nFine;
          const ed = smooth(0.25, 0.42, wv) * (1 - wm) * 0.6 * 0.2; // тёмная кромка берега
          r *= 1 - ed; g *= 1 - ed; b *= 1 - ed;
          const wr = (WATER_S[0] + (WATER_D[0] - WATER_S[0]) * deep) * wf, wg = (WATER_S[1] + (WATER_D[1] - WATER_S[1]) * deep) * wf, wb = (WATER_S[2] + (WATER_D[2] - WATER_S[2]) * deep) * wf;
          const wa = wm * (1 - 0.75 * tcl[i]!);
          r += (wr - r) * wa; g += (wg - g) * wa; b += (wb - b) * wa;
        }
      }
      // Пелена на суше и пустота
      // у южной кромки (x 5200..6100, z < 1800) низкая равнина (≤ 150 м над пустотой) — тоже под Пеленой (иначе там яркая полоса без Пелены)
      const edgeLow = X > 5200 && X < 6100 && Z < 1800 ? 1 - smooth(VOID_H + 60, VOID_H + 150, h) : 0;
      const fog = Math.max(smooth(110, 200, sample(L.FOG, X, Z)), edgeLow) * land * 0.82;
      if (fog > 0) {
        const sf = (0.8 + 0.42 * cloud) * (0.85 + 0.3 * lit);
        r += (SHROUD[0] * sf - r) * fog; g += (SHROUD[1] * sf - g) * fog; b += (SHROUD[2] * sf - b) * fog;
      }
      if (land < 1) {
        const vt = 0.8 + 0.34 * cloud + 0.1 * (fbm(X, Z, 26, 3, 73) - 0.5);
        r = VOID[0] * vt + (r - VOID[0] * vt) * land; g = VOID[1] * vt + (g - VOID[1] * vt) * land; b = VOID[2] * vt + (b - VOID[2] * vt) * land;
      }
      out[i * 3] = clamp(Math.round(r), 0, 255); out[i * 3 + 1] = clamp(Math.round(g), 0, 255); out[i * 3 + 2] = clamp(Math.round(b), 0, 255);
    }
  }
  return out;
}

/** Основной мир (остальные сцены — служебные). */
export const WORLD = '509feadb-4c60-425f-9c7c-deeefd9b6920';

/** Вход рендера из слоёв карты и выгрузки: высоты и биомы (BiomeMapResource, там строка 0 = юг -> переворачиваем). */
export async function loadBackgroundInput(src: MapSource): Promise<BackgroundInput> {
  const biomeRes = await src.one('BiomeMapResource', `${WORLD}_6287e034_0.json`) as { biomeMap: string[] };
  const biomes = new Array<string>(R * R);
  for (let y = 0; y < R; y++) for (let x = 0; x < R; x++) biomes[y * R + x] = biomeRes.biomeMap[(R - 1 - y) * R + x]!;
  return { heights: await loadHeights(src), biomes };
}

/** Целый мир N×N (RGB, строка 0 = север). */
export async function renderBackground(src: MapSource, inp: BackgroundInput, N: number, entities?: Entities): Promise<Uint8Array> {
  const L = await loadWorldLayers(src, inp, null, entities);
  return renderWindow(L, { x0: 0, zTop: W, span: W, N });
}
