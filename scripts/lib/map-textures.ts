// Настоящие текстуры земли игры для фона карты:
// цвет нашей палитры × деталь текстуры (яркость и цветовые отношения). PNG — <слои карты>/materials
// (текстуры SimpleWorldMaterialResource, их выгружает `ens map-layers`). Выборка трилинейная, с повтором.
import { rgb8Of, type MapSource } from './map-source';
import { downscaleLanczos3 } from './raster';

export type RGB = [number, number, number];
export type Tex = { lv: Uint8Array[]; sz: number[]; mean: RGB; lum: number };
const BASE = 1024;
export const TEX_LOD_BIAS = -1; // чуть резче стандартного mip (B2)
const clamp = (v: number, a: number, b: number) => (v < a ? a : v > b ? b : v);

export async function loadTex(src: MapSource, names: string[]): Promise<Map<string, Tex>> {
  const m = new Map<string, Tex>();
  for (const n of names) {
    // текстуры игры 2048² (изредка 1024²) приводим к 1024²: фильтр Ланцоша (обоснование — в raster.ts), альфа не нужна
    const png = await src.layer(`materials/${n}`);
    if (png.width < BASE || png.height < BASE) throw new Error(`текстура ${n}: ${png.width}×${png.height}, а нужно не меньше ${BASE}×${BASE}`);
    const raw = downscaleLanczos3(rgb8Of(png), png.width, png.height, 3, BASE, BASE);
    const lv: Uint8Array[] = [raw], sz = [BASE];
    while (sz[sz.length - 1]! > 4) {
      const a = lv[lv.length - 1]!, s0 = sz[sz.length - 1]!, s1 = s0 >> 1, b = new Uint8Array(s1 * s1 * 3);
      for (let y = 0; y < s1; y++) for (let x = 0; x < s1; x++) for (let c = 0; c < 3; c++) {
        const i = ((2 * y) * s0 + 2 * x) * 3 + c;
        b[(y * s1 + x) * 3 + c] = (a[i]! + a[i + 3]! + a[i + s0 * 3]! + a[i + s0 * 3 + 3]! + 2) >> 2;
      }
      lv.push(b); sz.push(s1);
    }
    const top = lv[lv.length - 1]!, n3 = top.length / 3;
    let r = 0, g = 0, b = 0;
    for (let i = 0; i < n3; i++) { r += top[i * 3]!; g += top[i * 3 + 1]!; b += top[i * 3 + 2]!; }
    r /= n3; g /= n3; b /= n3;
    m.set(n, { lv, sz, mean: [r, g, b], lum: 0.3 * r + 0.59 * g + 0.11 * b });
  }
  return m;
}

const _t = new Float64Array(3);
/** Билинейно + трилинейно (по mip), с повтором; u,v — в тайлах. Результат в _t. */
function texTap(t: Tex, u: number, v: number, lod: number): void {
  const l0 = clamp(Math.floor(lod), 0, t.lv.length - 1), l1 = Math.min(t.lv.length - 1, l0 + 1), fl = l0 === l1 ? 0 : clamp(lod - l0, 0, 1);
  _t[0] = _t[1] = _t[2] = 0;
  for (let k = 0; k < 2; k++) {
    const l = k ? l1 : l0, wk = k ? fl : 1 - fl;
    if (wk <= 0) continue;
    const n = t.sz[l]!, a = t.lv[l]!, m = n - 1;
    const fx = (u - Math.floor(u)) * n - 0.5, fy = (v - Math.floor(v)) * n - 0.5;
    const xi = Math.floor(fx), yi = Math.floor(fy), tx = fx - xi, ty = fy - yi;
    const x0 = xi & m, x1 = (xi + 1) & m, y0 = yi & m, y1 = (yi + 1) & m;
    const i00 = (y0 * n + x0) * 3, i10 = (y0 * n + x1) * 3, i01 = (y1 * n + x0) * 3, i11 = (y1 * n + x1) * 3;
    for (let c = 0; c < 3; c++) {
      const top = a[i00 + c]! + (a[i10 + c]! - a[i00 + c]!) * tx, bot = a[i01 + c]! + (a[i11 + c]! - a[i01 + c]!) * tx;
      _t[c]! += (top + (bot - top) * ty) * wk;
    }
  }
}
// против видимого повтора: вторая выборка повёрнута, другого масштаба и смещена; смешивание по низкочастотному шуму
const CR = Math.cos(0.64), SR = Math.sin(0.64), S2 = 0.63;
/** Текстура в мировой точке X,Z (м): период P м, mpp — метров на пиксель окна (выбор mip), mix — доля второй выборки. */
export function texSample(t: Tex, X: number, Z: number, P: number, mpp: number, mix: number, out: Float64Array): void {
  const lod = Math.log2(Math.max(1e-3, BASE * mpp / P)) + TEX_LOD_BIAS;
  texTap(t, X / P, Z / P, lod);
  const a0 = _t[0]!, a1 = _t[1]!, a2 = _t[2]!;
  if (mix <= 0.001) { out[0] = a0; out[1] = a1; out[2] = a2; return; }
  texTap(t, (X * CR - Z * SR) / (P * S2) + 0.37, (X * SR + Z * CR) / (P * S2) + 0.61, lod - Math.log2(S2));
  out[0] = a0 + (_t[0]! - a0) * mix; out[1] = a1 + (_t[1]! - a1) * mix; out[2] = a2 + (_t[2]! - a2) * mix;
}

// какие текстуры игры стоят за классами земли в каждом биоме: [сочная, сухая, скала, под деревьями]
export const TEX_SET: string[][] = [
  ['grass_grassland', 'grass_steppes', 'stone_grassland', 'soil_improved'], // Grassland
  ['grass_steppes', 'highgrass_steppes_dry', 'cliff_greenhill', 'soil'], // Steppes
  ['dirt_desert', 'sand_desert', 'stone_desert', 'dirt_desert'], // Desert
  ['highgrass_grassland', 'grass_grassland', 'stone_deepforest', 'dirt_deepforest'], // Deepforest
  ['floor_coldheights', 'dirt_coldheights', 'stone_top_grassland', 'dirt_coldheights'], // ColdHeights
  ['highgrass_grassland', 'grass_grassland', 'stone_top_grassland', 'dirt_deepforest'], // TallTrees
  ['highgrass_wetland', 'grass_wetland', 'stone_grassland', 'soil'], // Wetland
  ['highgrass_ancient', 'dirt_ancient', 'stone_ancient', 'soil_basalt'], // AncientLand
];
export const TEX_NAMES = [...new Set([...TEX_SET.flat(), 'snow'])];
