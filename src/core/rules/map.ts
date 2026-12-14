// Режим «Карта»: состояние точек по сейву (только чтение).
// done  — «пройдено»: флаг знаний ≠ 0 (Корни/Колодцы, обелиски, палаты, крепости…; см. research.md карты);
// found — место найдено: у метки есть флаг «открыто игроком» (visibleStateQuery) — берём его; у остальных
//   (рыбалка, служебные места…) флага нет — клетка тумана войны под точкой открыта;
// hidden — ещё не найдено. Без тумана в сейве всё, что не пройдено и без флага, считаем найденным.
// Сверка 02.12 по сейвам песочницы: флаг стоит только там, где туман уже открыт (33 из 33 и 2 из 2),
// но туман бывает открыт и «мимоходом» — флаг строже и совпадает с тем, что игра рисует на карте.
import raw from '../../data/map.json';
import type { MapData, MapPoint } from '../data/map-types';
import { knowledgeValue, type KnowledgeBlock } from '../save/knowledge-view';

export const mapData = raw as MapData;

export type PointState = 'done' | 'found' | 'hidden';

const FOG_SIDE = 1280;
const CELL = mapData.size / FOG_SIDE; // 8 м

/** Открыта ли клетка тумана под точкой мира (x — восток, z — север). Строка 0 тумана = север. */
export function fogOpen(fog: Uint8Array, x: number, z: number): boolean {
  const col = Math.min(FOG_SIDE - 1, Math.max(0, Math.floor(x / CELL)));
  const row = Math.min(FOG_SIDE - 1, Math.max(0, Math.floor((mapData.size - z) / CELL)));
  return fog[row * FOG_SIDE + col]! > 127;
}

export type MapSave = { player: KnowledgeBlock; world: KnowledgeBlock | null; fog: Uint8Array | null };

export function pointDone(p: MapPoint, s: MapSave): boolean {
  if (!p.done) return false;
  const { id, player } = p.done;
  // флаг мира, если мир не открыт, ищем у игрока (игра часто дублирует знания)
  const k = player ? s.player : s.world ?? s.player;
  return knowledgeValue(k, id) !== 0;
}

/** Флаг «открыто игроком» стоит (знания игрока; не явно игрока — ещё и знания мира). */
export function pointSeen(p: MapPoint, s: MapSave): boolean {
  if (!p.vis) return false;
  const { id, player } = p.vis;
  return knowledgeValue(s.player, id) !== 0 || (!player && !!s.world && knowledgeValue(s.world, id) !== 0);
}

/** Группы без состояния в сейве (места предметов, боссы): точка всегда «как есть», в счёт найденного не входит. */
const stateless = new Set(mapData.groups.filter((g) => g.stateless).map((g) => g.id));
export const isStateless = (p: MapPoint) => stateless.has(p.g);

export function pointState(p: MapPoint, s: MapSave): PointState {
  if (stateless.has(p.g)) return 'found';
  if (pointDone(p, s)) return 'done';
  if (p.vis) return pointSeen(p, s) ? 'found' : 'hidden';
  if (!s.fog) return 'found';
  return fogOpen(s.fog, p.x, p.z) ? 'found' : 'hidden';
}

export type GroupStats = { total: number; done: number; found: number; completable: number };

/** Состояния всех точек и счётчики по группам. */
export function mapStates(s: MapSave | null): { states: PointState[]; stats: Map<string, GroupStats> } {
  const stats = new Map<string, GroupStats>(mapData.groups.map((g) => [g.id, { total: 0, done: 0, found: 0, completable: 0 }]));
  const states = mapData.points.map((p) => {
    const st: PointState = s ? pointState(p, s) : 'found';
    const g = stats.get(p.g)!;
    g.total++;
    if (p.done) g.completable++;
    if (st === 'done') g.done++;
    if (st !== 'hidden') g.found++;
    return st;
  });
  return { states, stats };
}

/** Доля открытой карты (0..1). */
export function fogShare(fog: Uint8Array): number {
  let open = 0;
  for (const b of fog) if (b > 127) open++;
  return open / fog.length;
}
