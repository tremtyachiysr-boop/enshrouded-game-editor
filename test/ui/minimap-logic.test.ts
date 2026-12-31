// Миникарта: расчёт центра (север всегда сверху), масштаб в метрах, настройки и сочетания клавиш.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Glide, METERS_STEP, arrowAngleDeg, inView, layerTransform, metersRange, scaleFromMeters, toScreen, viewMeters } from '../../src/ui/minimap/geometry';
import {
  DEFAULT_SETTINGS, SCALE_MAX, SCALE_MIN, loadSettings, sanitize, saveSettings, shortcutFromKey, shortcutLabel, type KeyPress,
} from '../../src/ui/minimap/settings';

const near = (a: { x: number; y: number }, b: { x: number; y: number }) => {
  expect(a.x).toBeCloseTo(b.x, 6);
  expect(a.y).toBeCloseTo(b.y, 6);
};

describe('миникарта: центр и поворот', () => {
  const me = { x: 1000, z: 2000 };

  it('север сверху: карта не крутится, стрелка — по курсу', () => {
    expect(arrowAngleDeg(Math.PI / 2)).toBeCloseTo(90);
    expect(arrowAngleDeg(0)).toBe(0);
    // точка в 10 м к северу — над игроком, к востоку — справа (2 пикс/м)
    near(toScreen(me, { x: 1000, z: 2010 }, 2, 0), { x: 0, y: -20 });
    near(toScreen(me, { x: 1010, z: 2000 }, 2, 0), { x: 20, y: 0 });
    near(toScreen(me, me, 2, 0), { x: 0, y: 0 }); // игрок всегда в центре
  });

  it('CSS-преобразование слоя ставит точку туда же, куда расчёт, и игрока — в центр круга', () => {
    const size = 10240, w2p = 2560 / size, r = 130;
    const apply = (tr: string, x: number, y: number) => {
      const m = /translate\((.+)px, (.+)px\) rotate\((.+)deg\) translate\((.+)px, (.+)px\)/.exec(tr)!.slice(1).map(Number);
      const [tx, ty, deg, ux, uy] = m as [number, number, number, number, number];
      const a = (deg * Math.PI) / 180, px = x + ux, py = y + uy;
      return { x: tx + px * Math.cos(a) - py * Math.sin(a), y: ty + px * Math.sin(a) + py * Math.cos(a) };
    };
    const scale = 0.8, k = scale / w2p;
    for (const angle of [0, -37, 123]) {
      const tr = layerTransform(me, size, w2p, scale, angle, r);
      // метка на слое стоит в пикселях фона × k
      const p = { x: 1100, z: 1950 };
      const want = toScreen(me, p, scale, angle);
      near(apply(tr, p.x * w2p * k, (size - p.z) * w2p * k), { x: r + want.x, y: r + want.y });
      near(apply(tr, me.x * w2p * k, (size - me.z) * w2p * k), { x: r, y: r });
    }
  });

  it('метки только в круге обзора (с запасом)', () => {
    // радиус 100 пикс при 1 пикс/м — 100 м, с запасом 1,25 — 125 м
    expect(inView(me, { x: me.x + 120, z: me.z }, 1, 100)).toBe(true);
    expect(inView(me, { x: me.x + 100, z: me.z + 100 }, 1, 100)).toBe(false);
    expect(inView(me, { x: me.x + 100, z: me.z + 100 }, 0.5, 100)).toBe(true); // мельче масштаб — видно дальше
  });

  it('масштаб — метры поперёк круга: туда и обратно, в пределах', () => {
    expect(viewMeters(260, 0.5)).toBe(520);
    expect(viewMeters(260, 0.1)).toBe(2600);
    expect(scaleFromMeters(260, 520)).toBeCloseTo(0.5);
    expect(viewMeters(260, scaleFromMeters(260, 520 + METERS_STEP))).toBe(570);
    expect(metersRange(260)).toEqual({ min: 90, max: 2600 });
    expect(scaleFromMeters(260, 1)).toBe(SCALE_MAX);
    expect(scaleFromMeters(260, 99999)).toBe(SCALE_MIN);
  });
});

describe('миникарта: настройки', () => {
  const store = new Map<string, string>();
  beforeEach(() => {
    store.clear();
    vi.stubGlobal('localStorage', { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v); } });
  });
  afterEach(() => vi.unstubAllGlobals());

  it('по умолчанию и после сохранения', () => {
    expect(loadSettings()).toEqual(DEFAULT_SETTINGS);
    saveSettings({ ...DEFAULT_SETTINGS, scale: 1.5, corner: 'bottom-left' });
    expect(loadSettings()).toMatchObject({ scale: 1.5, corner: 'bottom-left' });
  });

  it('сломанное и чужое приводится к допустимому', () => {
    store.set('map.minimap', '{oops');
    expect(loadSettings()).toEqual(DEFAULT_SETTINGS);
    // старые поля (поворот, сочетание блокировки) — отбрасываются
    const s = sanitize({ size: 9999, dx: -5, dy: 12.6, transparency: 100, scale: 50, corner: 'middle', rotate: true, toggle: '', lock: 'F8' });
    expect(s).toEqual({ ...DEFAULT_SETTINGS, size: 600, dx: 0, dy: 13, transparency: 80, scale: SCALE_MAX });
    expect(sanitize(null)).toEqual(DEFAULT_SETTINGS);
  });

  const key = (code: string, mods: Partial<KeyPress> = {}): KeyPress => ({ code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods });

  it('сочетание из нажатия', () => {
    expect(shortcutFromKey(key('KeyM', { ctrlKey: true, shiftKey: true }))).toBe('Ctrl+Shift+KeyM');
    expect(shortcutFromKey(key('Digit5', { altKey: true }))).toBe('Alt+Digit5');
    expect(shortcutFromKey(key('F8'))).toBe('F8'); // F-клавиши можно без Ctrl/Alt
    expect(shortcutFromKey(key('ControlLeft', { ctrlKey: true }))).toBeNull(); // ждём основную клавишу
    expect(shortcutFromKey(key('KeyM'))).toBe('bad'); // заняла бы обычную букву везде
    expect(shortcutFromKey(key('KeyM', { shiftKey: true }))).toBe('bad');
    expect(shortcutFromKey(key('KeyM', { metaKey: true, ctrlKey: true }))).toBe('bad'); // Win — у системы
    expect(shortcutFromKey(key('IntlBackslash', { ctrlKey: true }))).toBe('bad'); // системная регистрация её не знает
  });

  it('сочетание простыми словами', () => {
    expect(shortcutLabel('Ctrl+Shift+KeyM')).toBe('Ctrl + Shift + M');
    expect(shortcutLabel('Alt+Digit5')).toBe('Alt + 5');
    expect(shortcutLabel('Ctrl+Numpad7')).toBe('Ctrl + Num 7');
    expect(shortcutLabel('F8')).toBe('F8');
  });
});

describe('плавное движение (Glide)', () => {
  it('первая точка — сразу; дальше едет к новой с постоянной скоростью, без остановок', () => {
    const g = new Glide();
    g.push({ x: 0, z: 0, yaw: 0 }, 0);
    expect(g.at(0)).toEqual({ x: 0, z: 0, yaw: 0 });
    expect(g.moving(0)).toBe(false);
    g.push({ x: 10, z: 0, yaw: 0 }, 250);
    const mid = g.at(250 + g.avg * 0.55)!;
    expect(mid.x).toBeCloseTo(5, 5);
    expect(g.moving(300)).toBe(true);
    // новая точка до конца пути — едет от того места, где сейчас, а не прыгает
    const now = 250 + 200;
    const before = g.at(now)!;
    g.push({ x: 20, z: 0, yaw: 0 }, now);
    expect(g.at(now)!.x).toBeCloseTo(before.x, 9);
    expect(g.at(now + 10_000)!.x).toBe(20);
  });
  it('курс — коротким путём через север; переезд дальше 80 м — сразу', () => {
    const g = new Glide();
    g.push({ x: 0, z: 0, yaw: 6.2 }, 0);
    g.push({ x: 1, z: 0, yaw: 0.1 }, 250);
    expect(g.at(10_000)!.yaw).toBeCloseTo(6.2 + (0.1 + 2 * Math.PI - 6.2), 9); // +0.18 рад, а не −6.1
    g.push({ x: 500, z: 0, yaw: 0.1 }, 10_000);
    expect(g.at(10_000)!.x).toBe(500);
    expect(g.moving(10_000)).toBe(false);
  });
  it('время в пути подстраивается под то, как часто приходят точки', () => {
    const g = new Glide();
    for (let i = 0; i < 20; i++) { g.push({ x: i, z: 0, yaw: 0 }, i * 100); g.push({ x: i, z: 0, yaw: 0 }, i * 100 + 1); } // повтор не в счёт
    expect(g.avg).toBeGreaterThan(95);
    expect(g.avg).toBeLessThan(110);
  });
});
