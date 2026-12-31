// Общие части карты для «Карты» и окна миникарты: значки, плитки детализации, правило видимости меток.
// Без текстов программы и названий из игры: окно миникарты грузит только данные карты.
import { useEffect, useSyncExternalStore } from 'react';
import { isStateless, mapData, type PointState } from '../../core/rules/map';
import type { MapGroup, MapPoint } from '../../core/data/map-types';
import { MAP_PX, TILE_PX, iconUrl, subscribeTiles, tileUrl, tilesVersion } from './map-assets';

export type View = { k: number; tx: number; ty: number };
export const W2P = MAP_PX / mapData.size; // метры -> пиксели фона

/** Видна ли метка при фильтре карты (выключенные группы, «скрыть пройденное», «только найденное», «только ненайденное»). */
export function pointVisible(p: MapPoint, s: PointState | undefined, off: Set<string>, prefs: { hideDone: boolean; onlyFound: boolean; onlyMissing?: boolean }): boolean {
  if (off.has(p.g)) return false;
  if (isStateless(p)) return true; // места предметов и боссов: состояния нет — переключатели по состоянию их не прячут
  if (prefs.hideDone && s === 'done') return false;
  if (prefs.onlyFound && s === 'hidden') return false;
  if (prefs.onlyMissing && s !== 'hidden') return false;
  return true;
}

/** Значок группы: картинка игры; у групп с tint — тот же значок одним цветом (цвет — в map.css из theme.css). */
export function MarkIcon({ g }: { g: MapGroup }) {
  const src = iconUrl(g.icon!);
  if (g.tint) return <span className={`map-tint map-tint--${g.tint}`} style={{ ['--icon' as string]: `url("${src}")` }} />;
  return <img src={src} alt="" draggable={false} />;
}

/** Значок своего алтаря Пламени (метка на карте и группа в фильтре). */
export function AltarIcon() {
  return <svg viewBox="-12 -12 24 24" aria-hidden="true"><path d="M0 -9 C2 -4 7 -2 6 3 C5.5 7 2.5 9 0 9 C-2.5 9 -5.5 7 -6 3 C-6.5 -0.5 -4 -2.5 -3 -4 C-2.5 -2 -1.5 -1 -0.5 -1 C0.5 -3.5 -1 -6 0 -9 Z" /></svg>;
}


/** Плитки уровня lv, попавшие в окно (pad — запас в метрах вокруг окна). */
function tilesInView(lv: 1 | 2, view: View, w: number, h: number, pad: number) {
  const x0 = -view.tx / view.k / W2P, x1 = (w - view.tx) / view.k / W2P;
  const yTop = -view.ty / view.k / W2P, yBot = (h - view.ty) / view.k / W2P; // метры от севера
  const m = TILE_PX * lv; // метров на плитку
  const n = Math.round(mapData.size / m);
  const c0 = Math.max(0, Math.floor((x0 - pad) / m)), c1 = Math.min(n - 1, Math.floor((x1 + pad) / m));
  const r0 = Math.max(0, Math.floor((yTop - pad) / m)), r1 = Math.min(n - 1, Math.floor((yBot + pad) / m));
  const out: { c: number; r: number; src: string }[] = [];
  for (let r = r0; r <= r1; r++) for (let c = c0; c <= c1; c++) {
    const src = tileUrl(lv, c, r);
    if (src) out.push({ c, r, src });
  }
  return out;
}

/** Заранее загруженные и расшифрованные плитки (последние 48 ≈ 200 МБ): тот же URL в <img> показывается сразу. */
const tileCache = new Map<string, HTMLImageElement>();
function warmTile(src: string) {
  const had = tileCache.get(src);
  if (had) { tileCache.delete(src); tileCache.set(src, had); return; }
  const im = new Image();
  im.decoding = 'async';
  im.src = src;
  void im.decode().catch(() => {});
  tileCache.set(src, im);
  while (tileCache.size > 48) tileCache.delete(tileCache.keys().next().value!);
}

/** Видимые плитки детализации: 2 м/пикс — со среднего приближения, 1 м/пикс — поверх, на сильном.
 *  Показываются попавшие в окно; общий фон 4 м всегда под ними (пока плитка грузится, дыры нет).
 *  Заранее (до порога и с запасом в плитку вокруг окна) грузятся плитки, которые понадобятся при зуме и сдвиге. */
export function Tiles({ view, w, h }: { view: View; w: number; h: number }) {
  useSyncExternalStore(subscribeTiles, tilesVersion); // новая плитка из фона — перерисовать
  const pxPerM = view.k * W2P; // экранных пикселей на метр
  const levels: (1 | 2)[] = pxPerM >= 0.55 ? [2, 1] : pxPerM >= 0.28 ? [2] : [];
  const warm: (1 | 2)[] = pxPerM >= 0.2 ? (pxPerM >= 0.4 ? [2, 1] : [2]) : [];
  const warmKey = warm.map((lv) => tilesInView(lv, view, w, h, TILE_PX * lv).map((t) => t.src).join(',')).join('|');
  useEffect(() => { for (const s of warmKey.split(/[|,]/)) if (s) warmTile(s); }, [warmKey]);
  if (!levels.length) return null;
  const out: React.ReactNode[] = [];
  for (const lv of levels) {
    const side = TILE_PX * lv * W2P;
    for (const { c, r, src } of tilesInView(lv, view, w, h, TILE_PX * lv / 2)) { // запас в полплитки — края не мигают при сдвиге
      out.push(<img key={`${lv}-${c}-${r}`} className="map-tile" src={src} decoding="async" alt="" draggable={false}
        style={{ left: c * side, top: r * side, width: side, height: side }} />);
    }
  }
  return <>{out}</>;
}
