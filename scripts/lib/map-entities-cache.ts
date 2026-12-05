// Кэш сущностей карты для Node: компактный бинарник <слои карты>/entities-cache.bin (~10 МБ), привязан к имени папки выгрузки
// и к списку правил (VEG): новая выгрузка или правки правил -> пересбор (≈1–2 мин), иначе берётся кэш.
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { PROPS, VEG, extractEntities, type Entities } from './map-entities';
import type { MapSource } from './map-source';

function ruleKey(exportDir: string): string {
  let h = 2166136261;
  for (const ch of JSON.stringify(VEG.map((v) => v.re.source)) + PROPS.source) h = Math.imul(h ^ ch.charCodeAt(0), 16777619);
  return `${basename(exportDir)}|v1|${(h >>> 0).toString(16)}`;
}

function writeCache(path: string, key: string, e: Entities) {
  const kb = Buffer.from(key, 'utf8');
  const n = e.x.length, np = e.px.length;
  const head = Buffer.alloc(16 + kb.length + ((4 - (kb.length % 4)) % 4));
  head.write('ENT1', 0, 'ascii'); head.writeUInt32LE(kb.length, 4); head.writeUInt32LE(n, 8); head.writeUInt32LE(np, 12); kb.copy(head, 16);
  const sb = Uint8Array.from(e.s, (v) => Math.round(v * 100));
  const raw = (a: ArrayBufferView) => Buffer.from(a.buffer, a.byteOffset, a.byteLength);
  const pad = (len: number) => Buffer.alloc((4 - (len % 4)) % 4);
  writeFileSync(path, Buffer.concat([head, raw(e.x), raw(e.z), raw(e.k), pad(n), raw(sb), pad(n), raw(e.px), raw(e.pz)]));
}

function readCache(path: string, key: string): Entities | null {
  if (!existsSync(path)) return null;
  const b = readFileSync(path);
  if (b.length < 16 || b.toString('ascii', 0, 4) !== 'ENT1') return null;
  const kl = b.readUInt32LE(4), n = b.readUInt32LE(8), np = b.readUInt32LE(12);
  if (b.toString('utf8', 16, 16 + kl) !== key) return null;
  let o = 16 + kl + ((4 - (kl % 4)) % 4);
  const f32 = (len: number) => { const a = new Float32Array(len); Buffer.from(a.buffer).set(b.subarray(o, o + len * 4)); o += len * 4; return a; };
  const u8 = (len: number) => { const a = Uint8Array.from(b.subarray(o, o + len)); o += len + ((4 - (len % 4)) % 4); return a; };
  const x = f32(n), z = f32(n), k = u8(n), sb = u8(n), px = f32(np), pz = f32(np);
  return { x, z, k, s: Float32Array.from(sb, (v) => v / 100), px, pz };
}

/** Сущности мира: из кэша (если он от этой выгрузки), иначе один проход по выгрузке + запись кэша. heights — 1280², строка 0 = север. */
export async function loadEntitiesCached(src: MapSource, exportDir: string, layersDir: string, heights: Uint16Array): Promise<Entities> {
  const key = ruleKey(exportDir);
  const path = join(layersDir, 'entities-cache.bin');
  const hit = readCache(path, key);
  if (hit) return hit;
  console.log('сущности: кэша нет (или новая выгрузка) — читаю выгрузку, ~1–2 мин…');
  const e = await extractEntities(src, heights, console.log);
  writeCache(path, key, e);
  console.log(`сущности: растительность/камни ${e.x.length}, постройки ${e.px.length}; кэш записан`);
  return e;
}
