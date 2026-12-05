// Телепорт «как в игре» (решение 03.12): щелчок рядом с открываемым шпилем или своим алтарём Пламени —
// цель — точка приземления быстрого перемещения игры, а не земля под курсором.
// Шпили: площадка перемещения на верхушке + первая точка приземления её шаблона (`src/data/fast-travel.json`,
// строит `scripts/build-fast-travel.ts` из выгрузки игры). Ключ — номер метки в `map.json`.
// Свой алтарь: в сейве мира есть только область строительства (её центр по высоте — не алтарь), поэтому
// для алтаря — точка над центром области по x/z, высота — как раньше, по земле (y = null); точное смещение
// игрока у алтаря — замер в игре.
import data from '../../data/fast-travel.json';
import type { Altar } from '../../core/save/bases';
import { mapData } from '../../core/rules/map';

/** y = null — высоту берёт трейнер по земле (как обычный телепорт). */
export type Landing = { x: number; y: number | null; z: number; kind: 'spire' | 'altar' | 'point' };

/** Насколько близко к метке (м) должен быть щелчок, чтобы взять точку приземления. */
export const SNAP_M = 40;

type Pt = { x: number; y: number; z: number };
const POINTS = data.points as Record<string, Pt>;

/** Метки шпилей с точкой приземления: координаты метки карты и точка приземления. */
export const SPIRES: { mx: number; mz: number; land: Pt }[] = Object.entries(POINTS).flatMap(([i, land]) => {
  const p = mapData.points[Number(i)];
  return p ? [{ mx: p.x, mz: p.z, land }] : [];
});

/** Ближайшая точка быстрого перемещения к щелчку (x, z) не дальше `snap` метров; нет — null. */
export function landingNear(x: number, z: number, altars: Altar[] | null, snap = SNAP_M): Landing | null {
  let best: Landing | null = null;
  let bestD = snap;
  for (const s of SPIRES) {
    const d = Math.hypot(s.mx - x, s.mz - z);
    if (d <= bestD) { bestD = d; best = { ...s.land, kind: 'spire' }; }
  }
  for (const a of altars ?? []) {
    const d = Math.hypot(a.x - x, a.z - z);
    if (d <= bestD) { bestD = d; best = { x: a.x, y: null, z: a.z, kind: 'altar' }; }
  }
  return best;
}
