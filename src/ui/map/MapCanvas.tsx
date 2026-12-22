import { pairText } from '../../core/data/game-text';
// Холст карты: фон + границы + туман + метки в одном слое с transform (плавно и дёшево при перемещении).
// Метки и подписи — в отдельном слое (только сдвиг, позиции × масштаб): не растягиваются и остаются чёткими.
// Масштаб не меньше «заполнить окно»: за край карты не уводится, пустоты вокруг нет.
import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { isStateless, mapData, type PointState } from '../../core/rules/map';
import type { MapGroup } from '../../core/data/map-types';
import { t, type Lang } from '../../i18n';
import type { Altar } from '../../core/save/bases';
import type { LivePlayer } from '../../platform/types';
import { unwrapDegrees } from './heading';
import { MAP_PX, TILE_PX, bordersUrl, iconUrl, subscribeTiles, tileUrl, tilesVersion, worldUrl } from './map-assets';
import { groupName, pointName } from './map-names';
import { hiddenLabels, nameLines, type LabelBox } from './region-name';

type Prefs = { regions: boolean; borders: boolean; hideDone: boolean; onlyFound: boolean; onlyMissing?: boolean; fog?: boolean };
type View = { k: number; tx: number; ty: number };

const MAX_K = 5; // ≈1,25 экранного пикселя на метр — на плитках 1 м видна каждая крона
const W2P = MAP_PX / mapData.size; // метры -> пиксели фона
const groups = new Map(mapData.groups.map((g) => [g.id, g]));
const doneIcon = iconUrl('mapmarker_completed');
/** Позиция метки: пиксели фона × масштаб (--k на слое меток). При зуме меняется только --k — React метки не перерисовывает. */
const at = (x: number, z: number) => ({ ['--px' as string]: x * W2P, ['--py' as string]: (mapData.size - z) * W2P }) as React.CSSProperties;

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

export function MapCanvas({ lang, states, off, prefs, focusGroup, fresh, fog, hasSave, player, altars, onPointMenu, onFog, full = false, onFull, onSide, sideOpen = false }: {
  /** Карта развёрнута на всё окно программы; кнопка-переключатель (нет onFull — кнопки нет). */
  full?: boolean; onFull?: () => void;
  /** В развёрнутой карте: показать/скрыть панель фильтра. */
  onSide?: () => void; sideOpen?: boolean;
  lang: Lang; states: PointState[]; off: Set<string>; prefs: Prefs; focusGroup: string | null;
  fresh: Set<number>; fog: Uint8Array | null; hasSave: boolean;
  /** Игрок в запущенной игре («Онлайн»); null — метки нет. */
  player: LivePlayer | null;
  /** Свои алтари Пламени из сейва мира («Онлайн»); null — не показываем. */
  altars: Altar[] | null;
  /** Правый щелчок по карте: точка мира (x, z, метры) и место щелчка на экране. Нет — меню нет. */
  onPointMenu?: (x: number, z: number, clientX: number, clientY: number) => void;
  /** Кнопка ☁: туман включён/выключен (выбор хранит страница карты). */
  onFog?: (on: boolean) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<{ w: number; h: number } | null>(null);
  const [view, setView] = useState<View | null>(null);
  const [hover, setHover] = useState<number | null>(null);
  const showFog = prefs.fog ?? true;
  // пока карта движется, слой фона — на видеокарте (плавно); после остановки — перерисовка в полную чёткость
  const [moving, setMoving] = useState(false);
  const bgRef = useRef<HTMLImageElement>(null);
  useEffect(() => { void bgRef.current?.decode().catch(() => {}); }, []); // расшифровать фон заранее, не на первом зуме

  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => { const r = el.getBoundingClientRect(); if (r.width && r.height) setSize({ w: r.width, h: r.height }); });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const minK = size ? Math.max(size.w, size.h) / MAP_PX : 0.3;
  const clampView = useCallback((v: View): View => {
    if (!size) return v;
    const k = Math.min(MAX_K, Math.max(minK, v.k));
    const span = MAP_PX * k;
    return { k, tx: Math.min(0, Math.max(size.w - span, v.tx)), ty: Math.min(0, Math.max(size.h - span, v.ty)) };
  }, [size, minK]);

  // первый показ — вся карта по центру; при смене размера окна — снова в рамки
  useEffect(() => {
    if (!size) return;
    setView((v) => clampView(v ?? { k: minK, tx: (size.w - MAP_PX * minK) / 2, ty: (size.h - MAP_PX * minK) / 2 }));
  }, [size, minK, clampView]);

  const drag = useRef<{ x: number; y: number; tx: number; ty: number; moved: boolean } | null>(null);
  // плавный масштаб — анимация в JS кадр за кадром: фон и метки двигаются строго вместе
  const viewRef = useRef(view);
  viewRef.current = view;
  const target = useRef<View | null>(null); // (устар.) — оставлен для stopAnim
  const raf = useRef(0);
  const stopAnim = () => { cancelAnimationFrame(raf.current); target.current = null; anim.current = null; };
  const stopWheel = () => { cancelAnimationFrame(wheelRaf.current); wheel.current = null; };
  useEffect(() => () => cancelAnimationFrame(raf.current), []);
  // Анимация масштаба вокруг точки (cx, cy): в каждом кадре точка карты под ней стоит на месте
  // (масштаб — по экспоненте, сдвиг выводится из масштаба), затем ограничение рамками.
  // Новое событие колеса не перезапускает движение с нуля: цель копится, старт — текущий кадр.
  const anim = useRef<{ from: View; k1: number; cx: number; cy: number; t0: number; fit?: View } | null>(null);
  const frame = useCallback((now: number) => {
    const a = anim.current;
    if (!a) return;
    const e = Math.min(1, (now - a.t0) / 260);
    const q = 1 - (1 - e) ** 3;
    let v: View;
    if (a.fit) {
      v = { k: a.from.k * (a.fit.k / a.from.k) ** q, tx: a.from.tx + (a.fit.tx - a.from.tx) * q, ty: a.from.ty + (a.fit.ty - a.from.ty) * q };
    } else {
      const k = a.from.k * (a.k1 / a.from.k) ** q;
      const f = k / a.from.k;
      v = clampView({ k, tx: a.cx - (a.cx - a.from.tx) * f, ty: a.cy - (a.cy - a.from.ty) * f });
    }
    setView(v);
    viewRef.current = v;
    if (e < 1) raf.current = requestAnimationFrame(frame);
    else { anim.current = null; target.current = null; if (!drag.current) setMoving(false); }
  }, [clampView]);
  const startAnim = useCallback((next: NonNullable<typeof anim.current>) => {
    cancelAnimationFrame(raf.current);
    anim.current = next;
    setMoving(true);
    raf.current = requestAnimationFrame(frame);
  }, [frame]);
  const animateTo = useCallback((to: View) => {
    const from = viewRef.current;
    if (!from) { setView(to); return; }
    startAnim({ from, k1: to.k, cx: 0, cy: 0, t0: performance.now(), fit: to });
  }, [startAnim]);

  const zoomAt = useCallback((factor: number, cx: number, cy: number) => {
    const cur = viewRef.current;
    if (!cur) return;
    const goal = anim.current && !anim.current.fit ? anim.current.k1 : cur.k; // серия щелчков копит цель
    const k1 = Math.min(MAX_K, Math.max(minK, goal * factor));
    if (Math.abs(k1 - cur.k) < 1e-6 && !anim.current) return;
    startAnim({ from: cur, k1, cx, cy, t0: performance.now() });
  }, [minK, startAnim]);

  // Колесо: копим целевой масштаб, карта каждый кадр плавно его догоняет (без перезапусков анимации).
  // Шаг считается от текущего кадра, поэтому точка под курсором стоит на месте, даже если курсор сдвинулся.
  const wheel = useRef<{ goal: number; cx: number; cy: number } | null>(null);
  const wheelRaf = useRef(0);
  const wheelStep = useCallback(() => {
    const w = wheel.current, cur = viewRef.current;
    if (!w || !cur) return;
    const lk = Math.log(cur.k), lg = Math.log(w.goal);
    const done = Math.abs(lg - lk) < 0.004;
    const k = done ? w.goal : Math.exp(lk + (lg - lk) * 0.28); // ~28% пути за кадр — мягкое замедление
    const f = k / cur.k;
    const v = clampView({ k, tx: w.cx - (w.cx - cur.tx) * f, ty: w.cy - (w.cy - cur.ty) * f });
    viewRef.current = v;
    setView(v);
    if (done) { wheel.current = null; if (!drag.current) setMoving(false); return; }
    wheelRaf.current = requestAnimationFrame(wheelStep);
  }, [clampView]);
  useEffect(() => () => cancelAnimationFrame(wheelRaf.current), []);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const cur = viewRef.current;
      if (!cur) return;
      if (anim.current) { cancelAnimationFrame(raf.current); anim.current = null; } // кнопочная анимация уступает колесу
      const r = el.getBoundingClientRect();
      const dy = e.deltaMode === 1 ? e.deltaY * 40 : e.deltaMode === 2 ? e.deltaY * 400 : e.deltaY;
      const step = Math.exp(-Math.max(-300, Math.min(300, dy)) * 0.0022); // щелчок колеса (100) ≈ ×1.25
      const base = wheel.current?.goal ?? cur.k;
      const goal = Math.min(MAX_K, Math.max(minK, base * step));
      const first = !wheel.current;
      wheel.current = { goal, cx: e.clientX - r.left, cy: e.clientY - r.top };
      if (first) { setMoving(true); wheelRaf.current = requestAnimationFrame(wheelStep); }
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, [minK, wheelStep]);

  // перетаскивание
  const onDown = (e: React.PointerEvent) => {
    if (e.button !== 0 || !view) return;
    stopAnim();
    stopWheel();
    drag.current = { x: e.clientX, y: e.clientY, tx: view.tx, ty: view.ty, moved: false };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  };
  const onMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    const dx = e.clientX - d.x, dy = e.clientY - d.y;
    if (!d.moved && Math.hypot(dx, dy) < 3) return;
    if (!d.moved) setMoving(true);
    d.moved = true;
    setHover(null);
    setView((v) => (v ? clampView({ k: v.k, tx: d.tx + dx, ty: d.ty + dy }) : v));
  };
  const onUp = () => { drag.current = null; if (!anim.current) setMoving(false); };
  const onDouble = (e: React.MouseEvent) => {
    const r = box.current!.getBoundingClientRect();
    zoomAt(e.shiftKey ? 1 / 2 : 2, e.clientX - r.left, e.clientY - r.top);
  };
  // Правый щелчок: экран → метры мира (обратное к `at`: экран = x·W2P·k + tx, (size − z)·W2P·k + ty).
  const onContext = onPointMenu ? (e: React.MouseEvent) => {
    e.preventDefault();
    const v = viewRef.current, r = box.current?.getBoundingClientRect();
    if (!v || !r) return;
    const x = (e.clientX - r.left - v.tx) / (v.k * W2P);
    const z = mapData.size - (e.clientY - r.top - v.ty) / (v.k * W2P);
    onPointMenu(x, z, e.clientX, e.clientY);
  } : undefined;
  const center = (factor: number) => size && zoomAt(factor, size.w / 2, size.h / 2);
  const fit = () => {
    if (!size) return;
    animateTo(clampView({ k: minK, tx: (size.w - MAP_PX * minK) / 2, ty: (size.h - MAP_PX * minK) / 2 }));
  };

  const zoom = view ? view.k / minK : 1; // 1 = вся карта
  const visible = useCallback((i: number) => {
    const p = mapData.points[i]!;
    if (off.has(p.g)) return false;
    if (isStateless(p)) return true; // места предметов и боссов: состояния нет — переключатели по состоянию их не прячут
    const s = states[i];
    if (prefs.hideDone && s === 'done') return false;
    if (prefs.onlyFound && s === 'hidden') return false;
    if (prefs.onlyMissing && s !== 'hidden') return false;
    return true;
  }, [off, states, prefs.hideDone, prefs.onlyFound, prefs.onlyMissing]);

  // Какие подписи скрыть: размеры измеряем на экране, места считаем по масштабу (при сдвиге карты они не меняются)
  const marks = useRef<HTMLDivElement>(null);
  const [hiddenKeys, setHiddenKeys] = useState<Set<string>>(() => new Set());
  const labelK = view?.k;
  useLayoutEffect(() => {
    const root = marks.current;
    if (!root || labelK === undefined) return;
    const measure = (key: string) => { const e = root.querySelector<HTMLElement>(`[data-label="${key}"]`); return e ? { w: e.offsetWidth, h: e.offsetHeight } : null; };
    const boxes: LabelBox[] = [];
    for (const { key, a } of regionLabels(lang)) {
      const s = prefs.regions ? measure(key) : null;
      if (s) boxes.push({ key, x: a.x * W2P * labelK, y: (mapData.size - a.z) * W2P * labelK, ...s });
    }
    for (const a of altars ?? []) { // подпись алтаря под значком: ниже центра на 23…35 px
      const key = `a:${a.x}:${a.z}`, s = measure(key);
      if (s) boxes.push({ key, x: a.x * W2P * labelK, y: (mapData.size - a.z) * W2P * labelK + 29, w: s.w, h: s.h });
    }
    const next = hiddenLabels(boxes);
    setHiddenKeys((old) => (old.size === next.size && [...next].every((k) => old.has(k)) ? old : next));
  }, [labelK, lang, prefs.regions, altars, size]);

  return (
    <div
      ref={box} className={`map-view${drag.current?.moved ? ' is-dragging' : ''}`}
      onPointerDown={onDown} onPointerMove={onMove} onPointerUp={onUp} onPointerCancel={onUp} onDoubleClick={onDouble} onContextMenu={onContext}
      data-zoom={zoom >= 3.6 ? 'close' : zoom >= 2.2 ? 'near' : zoom >= 1.4 ? 'mid' : 'far'}
    >
      {view && (
        <div
          className={`map-layer${moving ? ' is-moving' : ''}`}
          style={{ transform: `translate(${view.tx}px, ${view.ty}px) scale(${view.k})` }}
        >
          <img ref={bgRef} className="map-bg" src={worldUrl} decoding="async" width={MAP_PX} height={MAP_PX} alt="" draggable={false} />
          {size && <Tiles view={view} w={size.w} h={size.h} />}
          {prefs.borders && <img className="map-borders" src={bordersUrl} width={MAP_PX} height={MAP_PX} alt="" draggable={false} />}
          {showFog && fog && <FogLayer fog={fog} />}
        </div>
      )}
      {/* метки и подписи — отдельный слой без масштабирования (только сдвиг): чёткие на любом масштабе */}
      {view && (
        <div ref={marks} className={`map-marks${moving ? ' is-moving' : ''}`} style={{ transform: `translate(${view.tx}px, ${view.ty}px)`, ['--k' as string]: view.k }}>
          {prefs.regions && regionLabels(lang).map(({ key, r, a }) => (
            <div key={key} data-label={key} className={`map-region${hiddenKeys.has(key) ? ' is-hidden' : ''}`} style={at(a.x, a.z)}>
              <span className="map-region__cap">{t('map.region', lang)}</span>
              <span className="map-region__name">{nameLines(pairText(r, lang), lang, r.en).map((ln, i) => <span key={i} className="map-region__line">{ln}</span>)}</span>
            </div>
          ))}
          <Pins lang={lang} states={states} visible={visible} focusGroup={focusGroup} fresh={fresh} onHover={setHover} />
          {altars?.map((a) => (
            <div key={`${a.x}:${a.z}`} className="map-altar" style={at(a.x, a.z)} data-testid="map-altar">
              <AltarIcon />
              <span data-label={`a:${a.x}:${a.z}`} className={hiddenKeys.has(`a:${a.x}:${a.z}`) ? 'is-hidden' : undefined}>{t('map.altars.name', lang)}</span>
            </div>
          ))}
          {player && <PlayerMarker player={player} lang={lang} />}
        </div>
      )}
      {view && hover !== null && visible(hover) && <PinTip i={hover} view={view} lang={lang} state={states[hover]!} hasSave={hasSave} />}
      {full && onSide && (
        <button type="button" className={`kit-icon-button map-side-tab${sideOpen ? ' is-on' : ''}`} aria-pressed={sideOpen} onClick={onSide} data-testid="map-side-tab"
          title={t(sideOpen ? 'map.filter.hide' : 'map.filter.show', lang)} aria-label={t(sideOpen ? 'map.filter.hide' : 'map.filter.show', lang)}
          onPointerDown={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
          <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M2 4h12M2 8h12M2 12h12" /></svg>
        </button>
      )}
      <div className="map-tools" onPointerDown={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()} onContextMenu={(e) => e.stopPropagation()}>
        <button type="button" className="kit-icon-button" onClick={() => center(1.6)} title={t('map.zoomIn', lang)} aria-label={t('map.zoomIn', lang)}>+</button>
        <button type="button" className="kit-icon-button" onClick={() => center(1 / 1.6)} title={t('map.zoomOut', lang)} aria-label={t('map.zoomOut', lang)}>−</button>
        {/* вся карта: рамка с точкой в центре */}
        <button type="button" className="kit-icon-button" onClick={fit} title={t('map.fit', lang)} aria-label={t('map.fit', lang)} data-testid="map-fit">
          <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><rect x="1.5" y="1.5" width="13" height="13" /><circle cx="8" cy="8" r="1.6" fill="currentColor" stroke="none" /></svg>
        </button>
        {onFull && (
          <button type="button" className="kit-icon-button" aria-pressed={full} onClick={onFull} data-testid="map-full"
            title={t(full ? 'map.full.close' : 'map.full.open', lang)} aria-label={t(full ? 'map.full.close' : 'map.full.open', lang)}>
            <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
              <path d={full ? 'M6 1v5H1M10 1v5h5M6 15v-5H1M10 15v-5h5' : 'M1 6V1h5M15 6V1h-5M1 10v5h5M15 10v5h-5'} />
            </svg>
          </button>
        )}
        {fog && (
          <button type="button" className={`kit-icon-button${showFog ? ' is-on' : ''}`} aria-pressed={showFog} onClick={() => onFog?.(!showFog)} title={t('map.fog', lang)} aria-label={t('map.fog', lang)}>☁</button>
        )}
      </div>
    </div>
  );
}

const Pins = memo(function Pins({ lang, states, visible, focusGroup, fresh, onHover }: {
  lang: Lang; states: PointState[]; visible: (i: number) => boolean; focusGroup: string | null; fresh: Set<number>;
  onHover: (i: number | null) => void;
}) {
  return (
    <>
      {mapData.points.map((p, i) => {
        if (!visible(i)) return null;
        const g = groups.get(p.g)!;
        const st = states[i]!;
        const style = at(p.x, p.z);
        const cls = `${focusGroup ? (focusGroup === p.g ? ' is-focus' : ' is-dim') : ''}${fresh.has(i) ? ' is-fresh' : ''}`;
        if (!g.icon) {
          return <div key={i} className={`map-place${cls}`} style={style}>{pointName(p, lang)}</div>;
        }
        // неоткрытые — та же иконка, серая (CSS), полностью видимая
        return (
          <div
            key={i} className={`map-pin map-pin--${st} map-pin--${p.g}${cls}`} style={style}
            onPointerEnter={() => onHover(i)} onPointerLeave={() => onHover(null)}
          >
            <MarkIcon g={g} />
            {st === 'done' && doneIcon && <img className="map-pin__done" src={doneIcon} alt="" draggable={false} />}
          </div>
        );
      })}
    </>
  );
});

/** Метка игрока: тот же пересчёт координат, что у точек (`at`), стрелка — по курсу. Поверх всего. */
function PlayerMarker({ player, lang }: { player: LivePlayer; lang: Lang }) {
  const angle = useRef<number | null>(null);
  angle.current = unwrapDegrees(angle.current, Math.round((player.yaw * 1800) / Math.PI) / 10);
  return (
    <div className="map-player" style={at(player.x, player.z)} role="img" aria-label={t('map.player', lang)} data-testid="map-player">
      <svg className="map-player__arrow" viewBox="-20 -20 40 40" style={{ transform: `rotate(${angle.current}deg)` }} data-testid="map-player-arrow">
        <path d="M0 -17 L11 13 L0 6 L-11 13 Z" />
      </svg>
    </div>
  );
}

function PinTip({ i, view, lang, state, hasSave }: { i: number; view: View; lang: Lang; state: PointState; hasSave: boolean }) {
  const p = mapData.points[i]!;
  const g = groups.get(p.g)!;
  const name = pointName(p, lang);
  const gn = groupName(g, lang);
  const x = p.x * W2P * view.k + view.tx, y = (mapData.size - p.z) * W2P * view.k + view.ty;
  return (
    <div className="map-tip" style={{ left: x, top: y }} role="tooltip">
      <strong>{name || gn}</strong>
      {name && name !== gn && <span className="map-tip__group">{gn}</span>}
      {hasSave && !g.stateless && <span className={`map-tip__state map-tip__state--${state}`}>{t(`map.state.${state}`, lang)}</span>}
      {p.sp ? <span className="map-tip__sp">{t('map.skillPoint', lang, { n: p.sp })}</span> : null}
    </div>
  );
}

/** Туман войны: неоткрытое затемнено (как в игре), открытое — чистое. */
function FogLayer({ fog }: { fog: Uint8Array }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const img = useMemo(() => {
    const d = new ImageData(1280, 1280);
    for (let i = 0; i < fog.length; i++) {
      const o = i * 4;
      d.data[o] = 22; d.data[o + 1] = 14; d.data[o + 2] = 34;
      d.data[o + 3] = Math.round((255 - fog[i]!) * 0.62);
    }
    return d;
  }, [fog]);
  useEffect(() => { ref.current?.getContext('2d')?.putImageData(img, 0, 0); }, [img]);
  return <canvas ref={ref} className="map-fog" width={1280} height={1280} />;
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
function Tiles({ view, w, h }: { view: View; w: number; h: number }) {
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

/** Подписи регионов (по одной на место). Порядок — важность: при наложении скрывается та, что дальше в списке. */
function regionLabels(_lang: Lang) {
  return mapData.regions.flatMap((r) => r.at.map((a, j) => ({ key: `r:${r.id}-${j}`, r, a })));
}
