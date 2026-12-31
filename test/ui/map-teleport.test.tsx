// @vitest-environment jsdom
// Телепорт по карте: ПКМ по карте → «Телепортироваться сюда», только при «Онлайн» на связи и включённой записи трейнера.
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { MapPage } from '../../src/ui/map/MapPage';
import { initialState } from '../../src/ui/state/document-store';
/** Игра запущена: «Онлайн» доступен только при ней (решение 31.12.2026). */
const running = { ...initialState, gameRunning: true };
import type { LiveHandlers, LivePlatform, LiveStatus, Platform, TrainerState } from '../../src/platform/types';

beforeEach(() => {
  vi.stubGlobal('localStorage', { getItem: () => null, setItem: () => {} });
  vi.stubGlobal('ResizeObserver', class {
    constructor(private cb: () => void) {}
    observe() { this.cb(); }
    disconnect() {}
  });
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({ width: 800, height: 800, left: 0, top: 0 } as DOMRect);
  (HTMLImageElement.prototype as unknown as { decode: () => Promise<void> }).decode = async () => {};
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.unstubAllGlobals(); });

const status = (game: LiveStatus['game']): LiveStatus => ({ game, build: null, foreignPatches: null, problem: null });
const trainerState = (extra: Partial<TrainerState> = {}): TrainerState =>
  ({ armed: true, writing: true, backup: 'b', holds: [], reasons: [], unverified: [], notice: null, ...extra });

function fake(opts: { land?: boolean; fail?: string } = {}) {
  const subs = new Set<LiveHandlers>();
  const starts: unknown[] = [];
  const tp: [number, number][] = [];
  const tpY: (number | undefined)[] = [];
  const risks: (boolean | undefined)[] = [];
  const checks: [number, number][] = [];
  const refreshes: number[] = [];
  const live: LivePlatform = {
    status: async () => status('off'),
    start: async (o) => { starts.push(o); },
    stop: async () => {},
    subscribe: async (h) => { subs.add(h); return () => { subs.delete(h); }; },
    trainer: {
      arm: async () => ({ backup: 'b' }),
      hold: async () => {},
      once: async () => {},
      refresh: async () => { refreshes.push(1); },
      canTeleport: async (x, z) => { checks.push([x, z]); return opts.land ?? true; },
      teleport: async (x, z, y, risk) => { tp.push([x, z]); tpY.push(y); risks.push(risk); if (opts.fail) throw new Error(opts.fail); },
    },
  };
  return {
    live, starts, tp, tpY, risks, checks, refreshes,
    status: (s: LiveStatus) => act(() => { subs.forEach((h) => h.status(s)); }),
    player: () => act(() => { subs.forEach((h) => h.player({ x: 3737, y: 843, z: 1428, yaw: 0, t: 0 })); }),
    trainer: (s: TrainerState) => act(() => { subs.forEach((h) => h.trainer?.(s)); }),
  };
}

const settle = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });
const page = (live: LivePlatform) => <MapPage platform={{ live, listSaves: async () => [] } as unknown as Platform} state={running} lang="ru" active top={null} />;
const mapView = () => document.querySelector('.map-view')!;
const hint = () => screen.queryByTestId('map-teleport-hint');
const item = () => screen.queryByRole('menuitem', { name: 'Телепортироваться сюда' }) as HTMLButtonElement | null;

/** Включить «Онлайн», игра на связи, игрок виден, трейнер в состоянии `tr`. */
async function online(f: ReturnType<typeof fake>, tr: TrainerState | null = trainerState()) {
  render(page(f.live));
  fireEvent.click(screen.getByRole('switch', { name: 'Онлайн' }));
  await settle();
  await f.status(status('ready'));
  await f.player();
  if (tr) await f.trainer(tr);
}
// Вся карта в окне 800×800: масштаб 800/2560, 1 экранный пиксель = 12.8 м; (400, 400) — центр мира.
const rightClick = async (x = 400, y = 400) => { fireEvent.contextMenu(mapView(), { clientX: x, clientY: y }); await settle(); };

describe('телепорт по карте', () => {
  it('ПКМ → «Телепортироваться сюда» → персонаж переносится в точку под курсором', async () => {
    const f = fake();
    await online(f);
    expect(f.starts).toEqual([{ attributes: true }]); // трейнер работает, только когда игра читается с показателями
    expect(f.refreshes.length).toBe(1); // трейнер включили раньше карты — его состояние запрошено заново
    expect(hint()?.textContent).toBe('Правый щелчок по карте — телепорт персонажа в это место.');
    await rightClick(400, 300);
    expect(f.checks).toEqual([[5120, 6400]]); // x = 400·12.8; z = 10240 − 300·12.8 (+z — север, вверх)
    expect(item()!.disabled).toBe(false);
    fireEvent.click(item()!);
    await settle();
    expect(f.tp).toEqual([[5120, 6400]]);
    expect(item()).toBeNull(); // меню закрылось
  });

  it('за краем суши пункт неактивен и ничего не делает', async () => {
    const f = fake({ land: false });
    await online(f);
    await rightClick(5, 5);
    expect(item()!.disabled).toBe(true);
    fireEvent.click(item()!);
    await settle();
    expect(f.tp).toEqual([]);
  });

  it('трейнер не нужен (31.12): меню есть и при выключенном трейнере; нет — без связи или на версии игры без телепорта', async () => {
    for (const tr of [null, trainerState({ armed: false, writing: false })]) {
      const f = fake();
      await online(f, tr);
      expect(hint()).toBeTruthy();
      await rightClick();
      expect(item()).toBeTruthy();
      fireEvent.click(item()!);
      await settle();
      expect(f.tp.length).toBe(1);
      expect(f.risks).toEqual([false]);
      cleanup();
    }
    {
      const f = fake();
      await online(f, trainerState({ unavailable: ['teleport'] }));
      expect(hint()).toBeNull();
      await rightClick();
      expect(item()).toBeNull();
      expect(f.checks).toEqual([]);
      cleanup();
    }
    // Связь пропала (меню игры) — пункт пропадает.
    const f = fake();
    await online(f);
    await f.status(status('in-menu'));
    await rightClick();
    expect(item()).toBeNull();
    expect(hint()).toBeNull();
  });

  it('неудача показывается простыми словами: отказ команды и итог из трейнера', async () => {
    const f = fake({ fail: 'tp-backup' });
    await online(f);
    await rightClick();
    fireEvent.click(item()!);
    await settle();
    expect(screen.getByTestId('map-teleport-error').textContent).toBe('Телепорт не выполнен: не удалось сделать копию сейвов.');
  });

  it('итог из трейнера: отказ показан, повторный отказ тоже, удачный перенос сообщение убирает', async () => {
    const f = fake();
    await online(f, trainerState({ tpSeq: 5, tpError: 'tp-off-map' }));
    const err = () => screen.queryByTestId('map-teleport-error')?.textContent ?? null;
    expect(err()).toBeNull(); // старый итог — не наш
    await f.trainer(trainerState({ tpSeq: 6, tpError: 'tp-off-map' }));
    expect(err()).toBe('Телепорт не выполнен: сюда нельзя.');
    await f.trainer(trainerState({ tpSeq: 7, tpError: null }));
    expect(err()).toBeNull();
    await f.trainer(trainerState({ tpSeq: 8, tpError: 'tp-off-map' }));
    expect(err()).toBe('Телепорт не выполнен: сюда нельзя.');
    // Уведомления других функций трейнера на карте не показываются.
    await f.trainer(trainerState({ tpSeq: 8, tpError: 'tp-off-map', notice: 'stamina: выключено' }));
    expect(screen.queryByText('stamina: выключено')).toBeNull();
  });
});

describe('телепорт как в игре', () => {
  it('щелчок рядом со шпилем — точка приземления площадки на верхушке (с высотой)', async () => {
    const f = fake();
    await online(f);
    // шпиль «Разгульный лес»: метка (3806.5, 3644.5) → экран (297.4, 515.3); щёлкаем в 1 px рядом
    await rightClick(298, 516);
    expect(f.checks).toEqual([[3806.25, 3644.5]]);
    fireEvent.click(item()!);
    await settle();
    expect(f.tp).toEqual([[3806.25, 3644.5]]);
    expect(f.tpY).toEqual([975.15]);
  });
  it('обычное место — высота по земле (без y)', async () => {
    const f = fake();
    await online(f);
    await rightClick(400, 300);
    fireEvent.click(item()!);
    await settle();
    expect(f.tpY).toEqual([undefined]);
  });
});

describe('телепорт при изменённой игре', () => {
  it('надпись, как у «Трейнера»; телепорт — на свой риск (согласие уходит в Rust, пока его нет)', async () => {
    const f = fake();
    await online(f, trainerState({ armed: false, writing: false }));
    await f.status({ ...status('ready'), foreignPatches: true });
    expect(screen.getByTestId('map-modified').textContent).toBe('Внимание. Игра модифицирована.');
    await rightClick();
    fireEvent.click(item()!);
    await settle();
    expect(f.risks).toEqual([true]);
    await f.trainer(trainerState({ armed: false, writing: false, risk: true }));
    await rightClick();
    fireEvent.click(item()!);
    await settle();
    expect(f.risks).toEqual([true, false]);
  });
});

describe('«Онлайн» без игры', () => {
  it('игра не запущена при включении — переключатель сразу гаснет, подсказка', async () => {
    const f = fake();
    render(<MapPage platform={{ live: f.live, listSaves: async () => [], gameRunning: async () => false } as unknown as Platform} state={initialState} lang="ru" active top={null} />);
    // как «Трейнер»: без игры переключатель недоступен и подсказка видна сразу
    expect((screen.getByRole('switch', { name: 'Онлайн' }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByTestId('map-no-game')).toBeTruthy();
    fireEvent.click(screen.getByRole('switch', { name: 'Онлайн' }));
    await settle();
    await settle();
    expect(screen.getByRole('switch', { name: 'Онлайн' }).getAttribute('aria-checked')).toBe('false');
    expect(screen.getByText('Игра не запущена. Запустите её и включите снова.')).toBeTruthy();
  });
  it('игру закрыли — по событию службы «Онлайн» выключается сам', async () => {
    const subs = new Set<LiveHandlers>();
    const f = fake();
    const live = { ...f.live, subscribe: async (h: LiveHandlers) => { subs.add(h); return () => { subs.delete(h); }; } };
    render(page(live));
    fireEvent.click(screen.getByRole('switch', { name: 'Онлайн' }));
    await settle();
    expect(screen.getByRole('switch', { name: 'Онлайн' }).getAttribute('aria-checked')).toBe('true');
    await act(() => { subs.forEach((h) => h.exit?.({ trainer: false, online: true })); });
    expect(screen.getByRole('switch', { name: 'Онлайн' }).getAttribute('aria-checked')).toBe('false');
  });
});
