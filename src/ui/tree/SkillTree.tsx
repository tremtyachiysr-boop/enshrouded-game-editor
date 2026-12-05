// Дерево навыков: SVG в игровых координатах узлов, масштаб колесом, перетаскивание, ЛКМ +1 / ПКМ −1.
// Внешний вид берётся из конфига игры (src/data/skilltree-ui.json): размеры, текстуры, цвета свечения, связи;
// подписи классов — по дуге кольца по краю дерева (ClassRing).
import {
  memo, useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState,
  type Dispatch, type KeyboardEvent as RKeyboardEvent, type MouseEvent as RMouseEvent,
} from 'react';
import type { Catalog } from '../../core/data/catalog';
import type { SkillNodeDef, UiColor } from '../../core/data/types';
import type { SkillEditRefusal } from '../../core/rules/skill-edit';
import { t, type Lang, type MessageKey } from '../../i18n';
import { skillIcon, uiImage } from '../assets/bundled';
import { Tooltip } from '../kit';
import { GameText } from '../kit/GameText';
import { nodeDescription } from '../../core/rules/skill-desc';
import type { Action, EditorState } from '../state/document-store';
import { bonusLabel, equipmentBonus, nodeVisuals, rankLabelOf, type NodeVisual } from './node-state';
import {
  CENTER, GROUP_ATTRIBUTE, alignmentOf, classRing, colorKey, cssColor, linkKind, nodeKind, treeUi,
  type ClassGroup, type ClassSector, type GroupArc,
} from './tree-ui';
import './tree.css';

const ui = (name: string | null): string | undefined => (name ? uiImage(name) : undefined);

const MIN_K = 0.12; // при наибольшем отдалении кольцо классов видно целиком
const MAX_K = 2.5;
const REFUSAL_MS = 2500;
const DRAG_PX = 4;

/** Только для тестов: сколько раз отрисовывались узлы (проверка, что панорама их не перерисовывает). */
export const renderStats = { node: 0 };

type View = { k: number; cx: number; cy: number };
/** Вид дерева между заходами на вкладку «Персонаж»: при возврате дерево там же, где его оставили
 *  (не центрируется заново — замечание пользователя 02.12). Живёт, пока открыта программа. */
let lastView: View = { k: 0.45, cx: CENTER, cy: CENTER };
/** Сколько длится плавный переезд дерева при смене размера окна, мс. */
const GLIDE_MS = 220;
const clampK = (k: number) => Math.min(MAX_K, Math.max(MIN_K, k));

export function SkillTree({ state, dispatch, cat, lang }: {
  state: EditorState; dispatch: Dispatch<Action>; cat: Catalog; lang: Lang;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<{ w: number; h: number } | null>(null);
  const [view, setView] = useState<View>(() => lastView);
  // Временный сдвиг при смене размера (плавный переезд к новому центру), пиксели экрана.
  const [glide, setGlide] = useState({ dx: 0, dy: 0 });
  const glideRef = useRef(glide);
  glideRef.current = glide;
  useEffect(() => { lastView = view; }, [view]);
  const [hover, setHover] = useState<number | null>(null);
  const [hotClass, setHotClass] = useState<number | null>(null);
  const [shownRefusal, setShownRefusal] = useState<{ nodeId: number; reason: SkillEditRefusal } | null>(null);
  const drag = useRef({ active: false, moved: false, x: 0, y: 0 });

  const visuals = useMemo(() => nodeVisuals(state, cat), [state, cat]);
  const nodes = useMemo(() => [...cat.skillNodes.values()], [cat]);
  const ring = useMemo(() => classRing(nodes), [nodes]);
  // Граница дерева: самый дальний узел от центра (+ запас). Центр вида не выходит за неё —
  // дерево нельзя утащить за края окна целиком (замечание пользователя 29.11).
  const extent = useMemo(() => Math.max(600, ...nodes.map((n) => Math.hypot(n.x - CENTER, n.y - CENTER))), [nodes]);
  const extentRef = useRef(extent);
  extentRef.current = extent;
  const keepIn = (v: View): View => {
    // центр вида — внутри круга дерева: в окне всегда остаётся часть дерева
    const e = extentRef.current;
    const dx = v.cx - CENTER, dy = v.cy - CENTER, d = Math.hypot(dx, dy);
    return d <= e ? v : { k: v.k, cx: CENTER + (dx / d) * e, cy: CENTER + (dy / d) * e };
  };
  const links = useMemo(
    () => nodes.flatMap((n) => n.links.filter((l) => l > n.id && cat.skillNodes.has(l)).map((l) => [n.id, l] as const)),
    [nodes, cat],
  );
  // Ранги купленных узлов — один раз на изменение списка навыков
  const ranks = useMemo(() => new Map((state.doc?.character.skills ?? []).map((s) => [s.id, s.rank])), [state.doc?.character.skills]);

  const bonuses = useMemo(() => equipmentBonus(state, cat), [state.doc?.character.equipment, cat]); // eslint-disable-line react-hooks/exhaustive-deps

  // Размер контейнера: измеряем до первой отрисовки, чтобы не мигал запасной размер
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    let prev: { w: number; h: number } | null = null;
    let raf = 0;
    let done: ReturnType<typeof setTimeout> | undefined;
    const measure = () => {
      // вкладка скрыта (размер 0): не меряем; при показе дерево встаёт сразу, без переезда
      if (el.clientWidth === 0 && prev) { prev = null; return; }
      const next = { w: el.clientWidth || 900, h: el.clientHeight || 640 };
      // Смена размера (развернуть / свернуть окно): в центре та же точка дерева, но без рывка —
      // дерево плавно переезжает с прежнего места за GLIDE_MS (решение пользователя 02.12).
      if (prev && (prev.w !== next.w || prev.h !== next.h) && typeof requestAnimationFrame !== 'undefined') {
        const cur = glideRef.current;
        const from = { dx: cur.dx - (next.w - prev.w) / 2, dy: cur.dy - (next.h - prev.h) / 2 };
        const start = performance.now();
        cancelAnimationFrame(raf);
        const step = (now: number) => {
          const p = Math.min(1, (now - start) / GLIDE_MS);
          const e = 1 - (1 - p) ** 3; // плавное замедление
          setGlide({ dx: from.dx * (1 - e), dy: from.dy * (1 - e) });
          if (p < 1) raf = requestAnimationFrame(step);
        };
        setGlide(from);
        raf = requestAnimationFrame(step);
        // страховка: если кадры не идут (окно скрыто), дерево всё равно встаёт на место
        clearTimeout(done);
        done = setTimeout(() => { cancelAnimationFrame(raf); setGlide({ dx: 0, dy: 0 }); }, GLIDE_MS + 80);
      }
      prev = next;
      setSize(next);
    };
    measure();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => { ro.disconnect(); cancelAnimationFrame(raf); clearTimeout(done); };
  }, []);

  // Отказ ядра: подсказка у узла на 2.5 с. Новый отказ — новый объект в состоянии, таймер перезапускается.
  const refusal = state.lastRefusal;
  useEffect(() => {
    if (refusal?.kind !== 'skill') { setShownRefusal(null); return; }
    setShownRefusal({ nodeId: refusal.nodeId, reason: refusal.reason });
    const id = setTimeout(() => setShownRefusal(null), REFUSAL_MS);
    return () => clearTimeout(id);
  }, [refusal]);

  // Колесо: масштаб вокруг курсора (слушатель не пассивный, чтобы остановить прокрутку страницы)
  const sizeRef = useRef({ w: 900, h: 640 });
  if (size) sizeRef.current = size;
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      // deltaMode: 0 — пиксели, 1 — строки (×16), 2 — страницы (×высота)
      const dy = e.deltaY * (e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? sizeRef.current.h : 1);
      const r = el.getBoundingClientRect();
      const mx = e.clientX - r.left - sizeRef.current.w / 2;
      const my = e.clientY - r.top - sizeRef.current.h / 2;
      setView((v) => {
        const k = clampK(v.k * Math.exp(-dy * 0.0012));
        return keepIn({ k, cx: v.cx + mx / v.k - mx / k, cy: v.cy + my / v.k - my / k });
      });
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, []);

  // Перетаскивание фона и узлов; клик после перетаскивания не считается кликом по узлу
  const onMouseDown = (e: RMouseEvent) => {
    if (e.button !== 0) return;
    drag.current = { active: true, moved: false, x: e.clientX, y: e.clientY };
  };
  useEffect(() => {
    const move = (e: MouseEvent) => {
      const d = drag.current;
      if (!d.active) return;
      const dx = e.clientX - d.x;
      const dy = e.clientY - d.y;
      if (!d.moved && Math.hypot(dx, dy) < DRAG_PX) return;
      d.moved = true;
      d.x = e.clientX;
      d.y = e.clientY;
      setView((v) => keepIn({ ...v, cx: v.cx - dx / v.k, cy: v.cy - dy / v.k }));
    };
    const up = () => { drag.current.active = false; };
    window.addEventListener('mousemove', move);
    window.addEventListener('mouseup', up);
    return () => { window.removeEventListener('mousemove', move); window.removeEventListener('mouseup', up); };
  }, []);

  const buy = useCallback((id: number) => { if (!drag.current.moved) dispatch({ type: 'skill+', nodeId: id }); }, [dispatch]);
  const sell = useCallback((e: { preventDefault(): void }, id: number) => { e.preventDefault(); dispatch({ type: 'skill-', nodeId: id }); }, [dispatch]);

  const sz = size ?? sizeRef.current;
  const tx = sz.w / 2 - view.cx * view.k + glide.dx;
  const ty = sz.h / 2 - view.cy * view.k + glide.dy;
  const nodeText = (id: number) => {
    const n = cat.skillNodes.get(id)!;
    const rank = bonusLabel(rankLabelOf(n, ranks.get(id) ?? 0), bonuses.get(id) ?? 0);
    const head = `${cat.text(n.nameKey, lang) ?? ''}${rank ? ` (${rank})` : ''}`;
    const have = ranks.get(id) ?? 0;
    return `${head}\n${nodeDescription(n, have > 0 ? have + (bonuses.get(id) ?? 0) : 0, cat, lang, t('tree.key', lang))}`.trim();
  };

  // Подсказка: отказ важнее наведения
  const tip = shownRefusal
    ? { id: shownRefusal.nodeId, text: t(`tree.refuse.${shownRefusal.reason}` as MessageKey, lang) }
    : hover !== null ? { id: hover, text: nodeText(hover) } : null;
  const tipNode = tip ? cat.skillNodes.get(tip.id) : undefined;
  const ringTex = ui(treeUi.ring.texture);

  return (
    <div
      className="tree"
      style={{ background: cssColor(treeUi.backgroundColor, false) }}
      ref={box}
      onMouseDown={onMouseDown}
      onContextMenu={(e) => e.preventDefault()}
    >
      {size && (
        <svg className="tree__svg" width={size.w} height={size.h}>
          <TintDefs />
          <g transform={`translate(${tx} ${ty}) scale(${view.k})`}>
            {treeUi.bgLayers.map((l, i) => {
              const tex = ui(l.texture);
              if (!tex) return null;
              // параллакс: слой смещается медленнее содержимого
              const ox = CENTER + (view.cx - CENTER) * (1 - l.parallax);
              const oy = CENTER + (view.cy - CENTER) * (1 - l.parallax);
              return (
                <image key={i} href={tex} x={ox - l.size / 2} y={oy - l.size / 2} width={l.size} height={l.size}
                  preserveAspectRatio="none" filter={`url(#${colorKey(l.tint)})`} />
              );
            })}
            {ringTex && (
              <image href={ringTex} x={CENTER - treeUi.ring.radius} y={CENTER - treeUi.ring.radius}
                width={treeUi.ring.radius * 2} height={treeUi.ring.radius * 2} className="tree__ring" />
            )}
            <ClassSectors hot={hotClass} classes={ring.classes} />
            <ClassRing lang={lang} cat={cat} k={view.k} classes={ring.classes} groups={ring.groups} hot={hotClass} onHot={setHotClass} />
            <Links links={links} visuals={visuals} cat={cat} />
            {nodes.map((n) => (
              <NodeView
                key={n.id}
                n={n}
                visual={visuals.get(n.id)!}
                label={bonusLabel(rankLabelOf(n, ranks.get(n.id) ?? 0), bonuses.get(n.id) ?? 0)}
                bonus={bonuses.get(n.id) ?? 0}
                name={cat.text(n.nameKey, lang) ?? ''}
                onBuy={buy}
                onSell={sell}
                onHover={setHover}
              />
            ))}
          </g>
        </svg>
      )}
      {tip && tipNode && (
        <div className="tree__tip" style={{ left: tx + tipNode.x * view.k, top: ty + (tipNode.y - treeUi.nodes[nodeKind(tipNode.type)].width / 2) * view.k }}>
          <Tooltip open text={<GameText text={tip.text} />}><span /></Tooltip>
        </div>
      )}
    </div>
  );
}

/** Фильтры окраски (умножение на цвет конфига): по одному на уникальный цвет. */
const TintDefs = memo(function TintDefs() {
  const colors = new Map<string, UiColor>();
  const add = (c: UiColor) => colors.set(colorKey(c), c);
  treeUi.bgLayers.forEach((l) => add(l.tint));
  Object.values(treeUi.glowColors).forEach((g) => { add(g.idle); add(g.activated); });
  Object.values(treeUi.links).forEach((l) => { add(l.core.tint); add(l.glow.tint); });
  return (
    <defs>
      {[...colors].map(([id, c]) => {
        const m = (v: number) => ((v / 255) * Math.max(1, c.intensity)).toFixed(3);
        return (
          <filter key={id} id={id} colorInterpolationFilters="sRGB">
            <feColorMatrix type="matrix" values={`${m(c.r)} 0 0 0 0  0 ${m(c.g)} 0 0 0  0 0 ${m(c.b)} 0 0  0 0 0 ${(c.a / 255).toFixed(3)} 0`} />
          </filter>
        );
      })}
    </defs>
  );
});

/**
 * Кольцо классов по краю дерева: три цветные дуги по главным атрибутам (Сила — красная, Интеллект — синяя,
 * Ловкость — зелёная; цвета — glowColors игры), названия 12 классов идут по дуге над своим сектором.
 * Кольцо живёт в координатах дерева (двигается и масштабируется с ним), а шрифт и толщина дуг
 * держатся в читаемых пределах на экране: 13–20 px текста, дуга не тоньше 5 px.
 */
const RING_R = 2720;
const FONT_MIN_PX = 13;
const FONT_MAX_PX = 20;
const FONT_GAME = 64; // размер шрифта в координатах дерева, пока он укладывается в пределы
export const ringFontPx = (k: number) => Math.min(FONT_MAX_PX, Math.max(FONT_MIN_PX, FONT_GAME * k));

const pt = (r: number, deg: number) => {
  const a = (deg * Math.PI) / 180;
  return `${(CENTER + Math.cos(a) * r).toFixed(1)} ${(CENTER + Math.sin(a) * r).toFixed(1)}`;
};
/** Дуга по часовой от a0 до a1; reverse — та же дуга в обратную сторону (подпись внизу кольца не вверх ногами). */
const arc = (r: number, a0: number, a1: number, reverse = false) => {
  const large = (a1 - a0 + 360) % 360 > 180 ? 1 : 0;
  return reverse ? `M ${pt(r, a1)} A ${r} ${r} 0 ${large} 0 ${pt(r, a0)}` : `M ${pt(r, a0)} A ${r} ${r} 0 ${large} 1 ${pt(r, a1)}`;
};
const wedge = (r0: number, r1: number, a0: number, a1: number) => {
  const large = (a1 - a0 + 360) % 360 > 180 ? 1 : 0;
  return `M ${pt(r0, a0)} L ${pt(r1, a0)} A ${r1} ${r1} 0 ${large} 1 ${pt(r1, a1)} L ${pt(r0, a1)} A ${r0} ${r0} 0 ${large} 0 ${pt(r0, a0)} Z`;
};
const groupRgb = (g: ClassGroup) => { const c = treeUi.glowColors[g].activated; return [c.r, c.g, c.b] as const; };
const lift = (rgb: readonly number[], t: number) => `rgb(${rgb.map((c) => Math.round(c + (255 - c) * t)).join(', ')})`;
/** Нижняя половина кольца: подпись идёт по дуге в обратную сторону, чтобы читалась. */
const isBottom = (deg: number) => { const d = ((deg % 360) + 360) % 360; return d > 0 && d < 180; };

/** Подсветка сектора класса при наведении на его подпись — под узлами и связями. */
const ClassSectors = memo(function ClassSectors({ hot, classes }: { hot: number | null; classes: ClassSector[] }) {
  return (
    <g className="tree__sectors" aria-hidden="true">
      {classes.map((c) => (
        <path key={c.labelKey} d={wedge(260, RING_R - 40, c.from, c.to)} fill={lift(groupRgb(c.group), 0.1)}
          className={`tree__sector${hot === c.labelKey ? ' tree__sector--hot' : ''}`} />
      ))}
    </g>
  );
});

const ClassRing = memo(function ClassRing({ lang, cat, k, classes, groups, hot, onHot }: {
  lang: Lang; cat: Catalog; k: number; classes: ClassSector[]; groups: GroupArc[];
  hot: number | null; onHot: (labelKey: number | null) => void;
}) {
  const id = useId().replace(/:/g, '');
  const fpx = ringFontPx(k);
  const fs = fpx / k;
  const w = Math.max(26, 5 / k); // толщина цветной дуги
  const hair = 1.2 / k; // тонкие золотые линии кольца
  const rl = RING_R + w / 2 + fs * 0.95; // радиус подписей классов
  const ra = rl + fs * 2.1; // радиус названий сегментов (атрибутов) — внешняя кромка, отдельно от классов
  const attrName = (g: ClassGroup) => {
    const a = treeUi.attributes.find((x) => x.guid === GROUP_ATTRIBUTE[g]);
    return a ? cat.text(a.nameKey, lang) ?? '' : '';
  };
  return (
    <g className="tree__classring">
      {/* золотые линии по краям ленты */}
      <circle cx={CENTER} cy={CENTER} r={RING_R - w / 2 - hair * 3} className="tree__ring-hair" strokeWidth={hair} />
      <circle cx={CENTER} cy={CENTER} r={RING_R + w / 2 + hair * 3} className="tree__ring-hair" strokeWidth={hair} />
      {groups.map((g) => {
        const rgb = groupRgb(g.group);
        const gap = 1.2;
        return (
          <g key={g.group} data-group={g.group}>
            <path d={arc(RING_R, g.from + gap, g.to - gap)} stroke={`rgb(${rgb.join(', ')})`} strokeWidth={w * 2.4}
              className="tree__ring-glow" fill="none" />
            <path d={arc(RING_R, g.from + gap, g.to - gap)} stroke={lift(rgb, 0.15)} strokeWidth={w}
              className="tree__ring-arc" fill="none" />
            <path id={`${id}a${g.group}`} d={arc(ra, g.mid - 40, g.mid + 40, isBottom(g.mid))} fill="none" />
            <text className="tree__ring-attr" fontSize={fs * 1.3} fill={lift(rgb, 0.3)} dominantBaseline="central">
              <textPath href={`#${id}a${g.group}`} startOffset="50%" textAnchor="middle">{attrName(g.group)}</textPath>
            </text>
          </g>
        );
      })}
      {/* ромбы-разделители на стыках дуг */}
      {groups.map((g) => (
        <rect key={g.group} x={-w * 0.75} y={-w * 0.75} width={w * 1.5} height={w * 1.5} className="tree__ring-gem"
          transform={`translate(${pt(RING_R, g.from)}) rotate(${g.from + 45})`} strokeWidth={hair} />
      ))}
      {classes.map((c) => {
        const rgb = groupRgb(c.group);
        const isHot = hot === c.labelKey;
        const bottom = isBottom(c.degrees);
        return (
          <g key={c.labelKey} className={`tree__ring-class${isHot ? ' tree__ring-class--hot' : ''}`} data-class={c.labelKey}
            onMouseEnter={() => onHot(c.labelKey)} onMouseLeave={() => onHot(null)}>
            <path id={`${id}c${c.labelKey}`} d={arc(rl, c.from + 0.5, c.to - 0.5, bottom)} fill="none" />
            {/* невидимая полоса под подписью — область наведения */}
            <path d={arc(rl, c.from + 0.5, c.to - 0.5)} fill="none" stroke="transparent" strokeWidth={fs * 2.2} className="tree__ring-hit" />
            <text className="tree__ring-label" fontSize={fs} data-px={fpx.toFixed(1)} dominantBaseline="central"
              fill={lift(rgb, isHot ? 0.75 : 0.5)} style={{ filter: isHot ? `drop-shadow(0 0 ${(6 / k).toFixed(1)}px rgb(${rgb.join(', ')}))` : undefined }}>
              <textPath href={`#${id}c${c.labelKey}`} startOffset="50%" textAnchor="middle">{cat.text(c.labelKey, lang) ?? ''}</textPath>
            </text>
          </g>
        );
      })}
    </g>
  );
});

/** Связи: зависят только от видов узлов, панорама и масштаб их не перерисовывают. */
const Links = memo(function Links({ links, visuals, cat }: {
  links: (readonly [number, number])[]; visuals: Map<number, NodeVisual>; cat: Catalog;
}) {
  return (
    <>
      {links.map(([a, b]) => {
        const na = cat.skillNodes.get(a)!;
        const nb = cat.skillNodes.get(b)!;
        const cfg = treeUi.links[linkKind(visuals.get(a)!, visuals.get(b)!)];
        const len = Math.hypot(nb.x - na.x, nb.y - na.y);
        const ang = (Math.atan2(nb.y - na.y, nb.x - na.x) * 180) / Math.PI;
        const part = (p: typeof cfg.core) => {
          const tex = ui(p.texture);
          const th = (p.thickness[0] + p.thickness[1]) / 2;
          return tex
            ? <image href={tex} x={0} y={-th / 2} width={len} height={th} preserveAspectRatio="none" filter={`url(#${colorKey(p.tint)})`} />
            : null;
        };
        return (
          <g key={`${a}-${b}`} transform={`translate(${na.x} ${na.y}) rotate(${ang})`} className="tree__link">
            {part(cfg.glow)}
            {part(cfg.core)}
          </g>
        );
      })}
    </>
  );
});

const NodeView = memo(function NodeView({ n, visual, label, bonus, name, onBuy, onSell, onHover }: {
  n: SkillNodeDef; visual: NodeVisual; label: string; bonus: number; name: string;
  onBuy: (id: number) => void; onSell: (e: { preventDefault(): void }, id: number) => void; onHover: (id: number | null) => void;
}) {
  renderStats.node += 1;
  const cfg = treeUi.nodes[nodeKind(n.type)];
  const size = cfg.width;
  const half = size / 2;
  const isRoot = visual === 'root';
  const frame = ui((isRoot ? cfg.textures.activated : cfg.textures[visual]) ?? null);
  // свечение цвета класса: купленный — activated, в досягаемости — idle
  const glowTex = !isRoot && visual !== 'outofreach' ? ui(cfg.textures.glow) : undefined;
  const gc = treeUi.glowColors[alignmentOf(n)];
  const glowColor = visual === 'activated' ? gc.activated : gc.idle;
  const glowSize = size * cfg.glowScale;
  const icon = n.icon ? skillIcon(n.id, visual === 'activated') : undefined;
  const iconSize = size * treeUi.iconScale;
  return (
    <g
      className={`tree__node tree__node--${visual}`}
      data-node-id={n.id}
      transform={`translate(${n.x} ${n.y})`}
      role="button"
      tabIndex={0}
      onKeyDown={(e: RKeyboardEvent) => {
        if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); onBuy(n.id); }
        else if ((e.key === 'Enter' && e.shiftKey) || e.key === 'Delete') { onSell(e, n.id); }
      }}
      aria-label={label ? `${name} ${label}` : name}
      onClick={() => onBuy(n.id)}
      onContextMenu={(e) => onSell(e, n.id)}
      onMouseEnter={() => onHover(n.id)}
      onMouseLeave={() => onHover(null)}
    >
      <circle r={half} className="tree__hit" />
      {glowTex && (
        <image href={glowTex} x={-glowSize / 2} y={-glowSize / 2} width={glowSize} height={glowSize}
          filter={`url(#${colorKey(glowColor)})`} className="tree__glow" />
      )}
      <image href={frame} x={-half} y={-half} width={size} height={size} className="tree__frame" />
      {icon && <image href={icon} x={-iconSize / 2} y={-iconSize / 2} width={iconSize} height={iconSize} />}
      {bonus > 0 && (
        // зелёный значок брони: бонус от надетого снаряжения
        <g className="tree__bonus" transform={`translate(${-half * 0.8} ${-half * 0.7})`}>
          <circle r={Math.max(14, size * 0.17)} />
          <path d="M0 -9 L8 -5 V2 C8 7 4 10 0 12 C-4 10 -8 7 -8 2 V-5 Z" transform={`scale(${Math.max(14, size * 0.17) / 14})`} />
        </g>
      )}
      {label && <text className="tree__rank" y={half * 0.92} textAnchor="middle" fontSize={Math.max(24, size * 0.26)}>{label}</text>}
    </g>
  );
});
