// Окно миникарты (своё окно Tauri, `index.html?minimap=1`): игрок в центре круга, наша карта и наши значки
// движутся вокруг него, север всегда сверху. Своих действий нет (решения 31.12): все настройки — в программе,
// мышь всегда проходит сквозь окно в игру (это делает Rust).
// Позиция — те же события «Онлайн», что у большой карты (`live://player`); вид и метки шлёт окно программы.
import { useEffect, useMemo, useRef, useState } from 'react';
import { emitTo, listen } from '@tauri-apps/api/event';
import { mapData } from '../../core/rules/map';
import type { LivePlayer, LiveStatus, MinimapFeed, MinimapWindowState } from '../../platform/types';
import { MAP_PX, bordersUrl, iconUrl, worldUrl } from '../map/map-assets';
import { AltarIcon, MarkIcon, Tiles, W2P } from '../map/map-layer';
import { Glide, arrowAngleDeg, inView, layerTransform, type Pose } from './geometry';
import { clampScale } from './settings';
import '../fonts.css';
import '../theme.css';
import '../map/map.css';
import './minimap.css';

/** Столько без новой позиции — стрелку убираем (как на большой карте). */
const STALE_MS = 3000;
const groups = new Map(mapData.groups.map((g) => [g.id, g]));
const doneIcon = iconUrl('mapmarker_completed');

/** Толщина кольца рамки от диаметра. */
export const ringWidth = (d: number): number => Math.round(Math.min(30, Math.max(14, d * 0.075)));

export function MinimapWindow() {
  const [feed, setFeed] = useState<MinimapFeed | null>(null);
  const [win, setWin] = useState<MinimapWindowState>({ shown: true });
  const [player, setPlayer] = useState<LivePlayer | null>(null);
  const [last, setLast] = useState<LivePlayer | null>(null);
  const [side, setSide] = useState(() => Math.min(window.innerWidth, window.innerHeight));
  const shown = useRef(true);
  shown.current = win.shown;
  // Плавное движение: между точками «Онлайн» карта едет покадрово (requestAnimationFrame), а не прыжками.
  const glide = useRef(new Glide());
  const [pose, setPose] = useState<Pose | null>(null);
  const raf = useRef(0);

  useEffect(() => {
    let stale: ReturnType<typeof setTimeout> | undefined;
    const frame = () => {
      const now = performance.now();
      setPose(glide.current.at(now));
      raf.current = glide.current.moving(now) ? requestAnimationFrame(frame) : 0;
    };
    const offs = Promise.all([
      listen<MinimapFeed>('minimap://feed', (e) => setFeed(e.payload)),
      listen<MinimapWindowState>('minimap://state', (e) => setWin(e.payload)),
      listen<LivePlayer>('live://player', (e) => {
        if (!shown.current) return; // спрятана — не перерисовываем
        clearTimeout(stale);
        stale = setTimeout(() => setPlayer(null), STALE_MS);
        setPlayer(e.payload);
        setLast(e.payload);
        const now = performance.now();
        glide.current.push(e.payload, now);
        setPose(glide.current.at(now));
        if (!raf.current && glide.current.moving(now)) raf.current = requestAnimationFrame(frame);
      }),
      listen<LiveStatus>('live://status', (e) => { if (e.payload.game !== 'ready') setPlayer(null); }),
    ]);
    // Подписались — просим у окна программы вид и метки.
    void offs.then(() => emitTo('main', 'minimap://ready')).catch(() => {});
    const onResize = () => setSide(Math.min(window.innerWidth, window.innerHeight));
    window.addEventListener('resize', onResize);
    return () => {
      clearTimeout(stale);
      cancelAnimationFrame(raf.current);
      window.removeEventListener('resize', onResize);
      void offs.then((a) => a.forEach((off) => off())).catch(() => {});
    };
  }, []);

  // Масштаб — из настроек в окне программы.
  const s = clampScale(feed?.view.scale ?? 0.5);

  // На экране — плавное положение; метки отбираем по последней точке (запас обзора покрывает разницу).
  const where = pose ?? player ?? last;
  const target = player ?? last;
  const arrow = where ? arrowAngleDeg(where.yaw) : 0;

  const d = side;
  const r = d / 2;
  const ring = ringWidth(d);
  const k = s / W2P; // экранных пикселей на пиксель фона
  const pin = Math.round(Math.min(28, Math.max(16, d / 11)));

  // Метки в круге (с запасом), только те, что видны на большой карте.
  const pins = useMemo(() => {
    if (!feed || !target) return [];
    const out: { i: number; st: string }[] = [];
    feed.points.forEach((i, n) => {
      const p = mapData.points[i];
      if (p && inView(target, p, s, r, 1.4)) out.push({ i, st: feed.states[n] ?? 'h' });
    });
    return out;
  }, [feed, target, s, r]);

  const transparency = feed?.view.transparency ?? 0;
  return (
    <div
      className={`mm${player ? '' : ' is-lost'}`}
      style={{ width: d, height: d, opacity: (100 - transparency) / 100, ['--ring' as string]: `${ring}px`, ['--pin' as string]: `${pin}px` }}
      onMouseDown={(e) => e.preventDefault()}
      onContextMenu={(e) => e.preventDefault()}
      data-testid="minimap"
    >
      <div className="mm-disc">
        {where && (
          <div className="mm-world" style={{ transform: layerTransform(where, mapData.size, W2P, s, 0, r) }} data-testid="minimap-world">
            <div className="mm-map" style={{ transform: `scale(${k})` }}>
              <img className="mm-bg" src={worldUrl} width={MAP_PX} height={MAP_PX} alt="" draggable={false} />
              <Tiles view={{ k, tx: r - where.x * W2P * k, ty: r - (mapData.size - where.z) * W2P * k }} w={d} h={d} />
              {feed?.view.borders && <img className="mm-borders" src={bordersUrl} width={MAP_PX} height={MAP_PX} alt="" draggable={false} />}
            </div>
            {pins.map(({ i, st }) => {
              const p = mapData.points[i]!;
              const g = groups.get(p.g);
              if (!g?.icon) return null;
              return (
                <div key={i} className={`mm-pin mm-pin--${st}`}
                  style={{ transform: `translate(${p.x * W2P * k}px, ${(mapData.size - p.z) * W2P * k}px)` }}>
                  <MarkIcon g={g} />
                  {st === 'd' && doneIcon && <img className="mm-pin__done" src={doneIcon} alt="" draggable={false} />}
                </div>
              );
            })}
            {feed?.altars?.map((a) => (
              <div key={`${a.x}:${a.z}`} className="mm-pin mm-altar"
                style={{ transform: `translate(${a.x * W2P * k}px, ${(mapData.size - a.z) * W2P * k}px)` }}>
                <AltarIcon />
              </div>
            ))}
          </div>
        )}
        <div className="mm-vignette" />
      </div>
      {player && (
        <svg className="mm-player" viewBox="-20 -20 40 40" style={{ transform: `rotate(${arrow}deg)` }} data-testid="minimap-player">
          <path d="M0 -17 L11 13 L0 6 L-11 13 Z" />
        </svg>
      )}
      <Ring d={d} ring={ring} />
    </div>
  );
}

/** Рамка в стиле игры: тёмное кольцо с золотыми линиями, риски через 15°, буквы сторон света шрифтом игры. */
function Ring({ d, ring }: { d: number; ring: number }) {
  // Рамка в стиле меню игры: сиренево-серая металлическая полоса, двойные золотые линии по краям,
  // ромбы-отметки (как бегунки и компас игры), буквы сторон света шрифтом игры.
  const r = d / 2;
  const mid = r - ring / 2;
  const marks = useMemo(() => Array.from({ length: 24 }, (_, i) => i * 15).filter((a) => a % 90 !== 0), []);
  const letters: [string, number][] = [['N', 0], ['E', 90], ['S', 180], ['W', 270]];
  const big = ring * 0.17, small = ring * 0.07;
  return (
    <svg className="mm-ring" viewBox={`0 0 ${d} ${d}`} width={d} height={d} aria-hidden="true">
      <defs>
        <linearGradient id="mm-band" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#9a97b5" />
          <stop offset="0.45" stopColor="#6c6987" />
          <stop offset="1" stopColor="#45425d" />
        </linearGradient>
      </defs>
      <circle className="mm-ring__band" cx={r} cy={r} r={mid} strokeWidth={ring} stroke="url(#mm-band)" />
      <circle className="mm-ring__shade" cx={r} cy={r} r={r - ring - 2} />
      <circle className="mm-ring__gold" cx={r} cy={r} r={r - 1} />
      <circle className="mm-ring__gold mm-ring__gold--thin" cx={r} cy={r} r={r - 3.5} />
      <circle className="mm-ring__gold mm-ring__gold--thin" cx={r} cy={r} r={r - ring + 2.5} />
      <circle className="mm-ring__gold" cx={r} cy={r} r={r - ring} />
      <g className="mm-ring__dial">
        {marks.map((a) => {
          const k = a % 45 === 0 ? big : small;
          return (
            <path key={a} className={a % 45 === 0 ? 'mm-ring__mark mm-ring__mark--big' : 'mm-ring__mark'}
              d={`M${r} ${r - mid - k}L${r + k * 0.75} ${r - mid}L${r} ${r - mid + k}L${r - k * 0.75} ${r - mid}Z`}
              transform={`rotate(${a} ${r} ${r})`} />
          );
        })}
        {letters.map(([l, a]) => {
          const rad = (a * Math.PI) / 180;
          const x = r + mid * Math.sin(rad), y = r - mid * Math.cos(rad);
          return (
            <g key={l} transform={`translate(${x} ${y})`}>
              <text className={`mm-ring__letter${l === 'N' ? ' mm-ring__letter--north' : ''}`} style={{ fontSize: ring * 0.8 }}
                textAnchor="middle" dominantBaseline="central">{l}</text>
            </g>
          );
        })}
      </g>
    </svg>
  );
}
