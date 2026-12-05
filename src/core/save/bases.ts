// Свои алтари Пламени из сейва мира (только чтение). У каждой базы свой блок `base00`, `base01`, …;
// после 16 байт id в нём лежат min(x,y,z) и max(x,y,z) области строительства (i32, полуметры),
// алтарь — в её центре. Проверено 29.11 на одном мире с одной базой: центр 3733,5 / 842 / 1462 м,
// игрок на этой базе в живой игре — 3733 / 843 / 1463. Мир без базы блока не имеет.
// Несколько баз сразу на живом сейве не проверялись. Всё непохожее на область — пропускаем.
import type { OpenedSave } from '../../platform/types';

export type Altar = { x: number; y: number; z: number };

/** Имена блоков баз: тела этих блоков запрашиваются при открытии мира для карты. */
export const BASE_BLOCKS = Array.from({ length: 100 }, (_, i) => `base${String(i).padStart(2, '0')}`);
const UNITS_PER_METER = 2;
/** Наибольшая сторона области в полуметрах (с большим запасом: 1000 м). */
const MAX_SIDE = 2000;
const MAP_METERS = 10240;

export function altarFromBase(p: Uint8Array): Altar | null {
  if (p.length < 40) return null;
  const v = new DataView(p.buffer, p.byteOffset, p.byteLength);
  const at = (i: number) => v.getInt32(16 + i * 4, true);
  const min = [at(0), at(1), at(2)] as const;
  const max = [at(3), at(4), at(5)] as const;
  const side = [max[0] - min[0], max[1] - min[1], max[2] - min[2]] as const;
  if (side.some((s) => s <= 0 || s > MAX_SIDE) || side[0] !== side[2]) return null;
  const center = (i: 0 | 1 | 2) => (min[i] + max[i]) / 2 / UNITS_PER_METER;
  const x = center(0), y = center(1), z = center(2);
  if (x <= 0 || x >= MAP_METERS || z <= 0 || z >= MAP_METERS || y < -500 || y > 3000) return null;
  return { x, y, z };
}

/** Алтари из тел блоков баз открытого файла мира. */
export function altarsOf(opened: OpenedSave): Altar[] {
  return BASE_BLOCKS.flatMap((name) => {
    const p = opened.payloads[name];
    const altar = p ? altarFromBase(p) : null;
    return altar ? [altar] : [];
  });
}
