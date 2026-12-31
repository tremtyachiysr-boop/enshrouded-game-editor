// @vitest-environment jsdom
import { readFileSync } from 'node:fs';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { MapPage, loadPrefs } from '../../src/ui/map/MapPage';
import { unwrapDegrees } from '../../src/ui/map/heading';
import { previewLive } from '../../src/platform/preview';
import { initialState, type EditorState } from '../../src/ui/state/document-store';
/** Игра запущена: «Онлайн» доступен только при ней (решение 31.12.2026). */
const running = { ...initialState, gameRunning: true };
import { openBytes } from '../../src/core/save/core';
import type { LiveHandlers, LivePlatform, LiveStatus, Platform } from '../../src/platform/types';

const store = new Map<string, string>();
beforeEach(() => {
  store.clear();
  vi.stubGlobal('localStorage', {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => { store.set(k, v); },
  });
  // холсту нужен размер, иначе метки не рисуются
  vi.stubGlobal('ResizeObserver', class {
    constructor(private cb: () => void) {}
    observe() { this.cb(); }
    disconnect() {}
  });
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({ width: 800, height: 800, left: 0, top: 0 } as DOMRect);
  (HTMLImageElement.prototype as unknown as { decode: () => Promise<void> }).decode = async () => {};
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.unstubAllGlobals(); });

const status = (game: LiveStatus['game'], extra: Partial<LiveStatus> = {}): LiveStatus =>
  ({ game, build: null, foreignPatches: null, problem: null, ...extra });

function fakeLive() {
  const calls: string[] = [];
  const subs = new Set<LiveHandlers>();
  let startError: string | null = null;
  const live: LivePlatform = {
    status: async () => status('off'),
    start: async () => { calls.push('start'); if (startError) throw new Error(startError); },
    stop: async () => { calls.push('stop'); },
    subscribe: async (h) => { subs.add(h); return () => { subs.delete(h); }; },
  };
  return {
    live, calls, subs,
    failStart: (m: string) => { startError = m; },
    status: (s: LiveStatus) => act(() => { subs.forEach((h) => h.status(s)); }),
    player: (x: number, z: number, yaw = 0) => act(() => { subs.forEach((h) => h.player({ x, y: 100, z, yaw, t: 0 })); }),
  };
}

const settle = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });

function page(live: LivePlatform, active = true) {
  const platform = { live, listSaves: async () => [] } as unknown as Platform;
  return <MapPage platform={platform} state={running} lang="ru" active={active} top={null} />;
}

const toggle = () => screen.getByRole('switch', { name: 'Онлайн' });
const marker = () => screen.queryByTestId('map-player');
const statusText = () => screen.queryByTestId('map-live-status')?.textContent ?? null;
const click = async () => { fireEvent.click(toggle()); await settle(); };

describe('«Онлайн» на карте', () => {
  it('карта на всё окно: кнопка разворачивает, фильтр выезжает по кнопке, Esc сворачивает; «Вся карта» — отдельная кнопка', async () => {
    const f = fakeLive();
    render(page(f.live));
    const pg = screen.getByTestId('map-page');
    expect(screen.getByTestId('map-fit')).toBeTruthy();
    expect(pg.className).not.toContain('map-page--full');
    expect(screen.queryByTestId('map-side-tab')).toBeNull();
    fireEvent.click(screen.getByTestId('map-full'));
    expect(pg.className).toContain('map-page--full');
    expect(pg.className).not.toContain('map-page--side');
    fireEvent.click(screen.getByTestId('map-side-tab'));
    expect(pg.className).toContain('map-page--side');
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(pg.className).not.toContain('map-page--full');
  });

  it('сначала выключено и игру не читает — даже если в прошлый раз было включено', async () => {
    store.set('map.view', JSON.stringify({ off: [], online: true }));
    const f = fakeLive();
    render(page(f.live));
    await settle();
    expect(toggle().getAttribute('aria-checked')).toBe('false');
    expect(f.calls).toEqual([]);
    expect(statusText()).toBeNull();
    expect(marker()).toBeNull();
  });

  it('включение: подписка, запуск и статус простыми словами', async () => {
    const f = fakeLive();
    render(page(f.live));
    await click();
    expect(screen.queryByText(/Имитация/)).toBeNull();
    expect(f.calls).toEqual(['start']);
    expect(f.subs.size).toBe(1);
    const cases: [LiveStatus, string][] = [
      [status('connecting'), 'Подключаюсь к игре…'],
      [status('absent'), 'Игра не запущена'],
      [status('unknown-build'), 'Другая версия игры — позиция выключена'],
      [status('no-access'), 'Windows не даёт прочитать игру'],
      [status('searching'), 'Ищу игрока…'],
      [status('in-menu'), 'В меню или загрузка'],
      [status('ready'), 'На связи'],
      [status('no-position'), 'Позиция не читается'],
      [status('error', { problem: 'several-processes' }), 'Запущено несколько копий игры'],
      [status('error', { problem: 'check-failed' }), 'Не получилось проверить игру'],
      [status('error', { problem: 'not-verified' }), 'Позиция для этой версии игры недоступна'],
      [status('error', { problem: 'scan-too-large' }), 'Игра заняла слишком много памяти — поиск не выполнен'],
      [status('error', { problem: 'scan-failed' }), 'Поиск игрока не удался'],
      [status('error', { problem: 'several-worlds' }), 'Найдено несколько миров — позиция не показана'],
      [status('error', { problem: 'internal' }), 'Сбой чтения — выключите и включите «Онлайн». Если трейнер что-то держал, перезайдите в мир.'],
    ];
    for (const [s, text] of cases) {
      await f.status(s);
      expect(statusText()).toBe(text);
    }
  });

  it('метка и стрелка — в тех же координатах, что точки карты', async () => {
    const f = fakeLive();
    render(page(f.live));
    await click();
    await f.status(status('ready'));
    expect(marker()).toBeNull(); // позиции ещё не было
    await f.player(4000, 8000, Math.PI / 2);
    const m = marker()!;
    expect(m.style.getPropertyValue('--px')).toBe('1000'); // x × 2560 / 10240
    expect(m.style.getPropertyValue('--py')).toBe('560'); // (10240 − z) × 2560 / 10240: +z — на север, вверх
    const arrow = screen.getByTestId('map-player-arrow');
    expect(arrow.style.transform).toBe('rotate(90deg)'); // восток — вправо
    await f.player(4004, 8000, -Math.PI / 2);
    expect(marker()!.style.getPropertyValue('--px')).toBe('1001');
  });

  it('вышли из «на связи» — метка убрана; старая позиция сама не возвращается', async () => {
    const f = fakeLive();
    render(page(f.live));
    await click();
    await f.status(status('ready'));
    await f.player(4000, 8000);
    expect(marker()).toBeTruthy();
    await f.status(status('in-menu'));
    expect(marker()).toBeNull();
    await f.status(status('ready'));
    expect(marker()).toBeNull();
    await f.player(4100, 8000);
    expect(marker()).toBeTruthy();
  });

  it('позиция без статуса «на связи» не показывается', async () => {
    const f = fakeLive();
    render(page(f.live));
    await click();
    await f.status(status('in-menu'));
    await f.player(4000, 8000);
    expect(marker()).toBeNull();
  });

  it('позиция перестала приходить — метка не остаётся на старом месте', async () => {
    const f = fakeLive();
    render(page(f.live));
    await click();
    vi.useFakeTimers();
    try {
      await f.status(status('ready'));
      await f.player(4000, 8000);
      await act(async () => { await vi.advanceTimersByTimeAsync(2500); });
      expect(marker()).toBeTruthy();
      await f.player(4000, 8000);
      await act(async () => { await vi.advanceTimersByTimeAsync(2500); });
      expect(marker()).toBeTruthy();
      await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
      expect(marker()).toBeNull();
      await f.player(4001, 8000);
      expect(marker()).toBeTruthy();
    } finally { vi.useRealTimers(); }
  });

  it('имитация в браузере подписана — выдуманную точку не принять за настоящую', async () => {
    const f = fakeLive();
    render(page({ ...f.live, simulated: true }));
    expect(screen.queryByText(/Имитация/)).toBeNull();
    await click();
    expect(screen.getByText(/Имитация: в браузере игры нет/)).toBeTruthy();
    expect(previewLive().simulated).toBe(true);
  });

  it('игра изменена модом — та же надпись, что у «Трейнера»', async () => {
    const f = fakeLive();
    render(page(f.live));
    await click();
    await f.status(status('ready', { foreignPatches: true }));
    expect(screen.getByText('Внимание. Игра модифицирована.')).toBeTruthy();
    await f.status(status('ready', { foreignPatches: false }));
    expect(screen.queryByText('Внимание. Игра модифицирована.')).toBeNull();
  });

  it('выключение: остановка, отписка, метка и статус убраны', async () => {
    const f = fakeLive();
    render(page(f.live));
    await click();
    await f.status(status('ready'));
    await f.player(4000, 8000);
    await click();
    expect(f.calls).toEqual(['start', 'stop']);
    expect(f.subs.size).toBe(0);
    expect(marker()).toBeNull();
    expect(statusText()).toBeNull();
  });

  it('быстрые щелчки: команды уходят строго по очереди', async () => {
    const f = fakeLive();
    render(page(f.live));
    fireEvent.click(toggle());
    fireEvent.click(toggle());
    fireEvent.click(toggle());
    await settle();
    expect(f.calls[f.calls.length - 1]).toBe('start');
    for (let i = 1; i < f.calls.length; i++) expect(f.calls[i]).not.toBe(f.calls[i - 1]);
    expect(f.subs.size).toBe(1);
  });

  it('другой режим программы чтение не прерывает, а уход с карты насовсем — выключает', async () => {
    const f = fakeLive();
    const view = render(page(f.live));
    await click();
    view.rerender(page(f.live, false));
    await settle();
    expect(f.calls).toEqual(['start']);
    view.unmount();
    await settle();
    expect(f.calls).toEqual(['start', 'stop']);
  });

  it('не запустилось — простыми словами, без сырого текста', async () => {
    const f = fakeLive();
    f.failStart('нет доступа');
    render(page(f.live));
    await click();
    expect(statusText()).toContain('Не получилось включить');
    expect(statusText()).not.toContain('нет доступа');
  });
});

describe('свои алтари Пламени в «Онлайн»', () => {
  const world = new Uint8Array(readFileSync('test/fixtures/preview-world.ksd'));
  const altars = () => screen.queryAllByTestId('map-altar');
  function worldPage(live: LivePlatform, files: Record<string, Uint8Array>, read: string[] = [], worldPath: string | null = 'dir/world0.ksd') {
    const platform = {
      live, listSaves: async () => [], 
      openSave: async (path: string, opts?: { payloads?: string[]; model?: boolean }) => {
        read.push(path);
        const b = files[path];
        if (!b) throw new Error(`Нет файла ${path}`);
        return openBytes(b, opts);
      },
    } as unknown as Platform;
    return <MapPage platform={platform} state={stateWith(worldPath)} lang="ru" active={false} top={null} />;
  }
  // Открытый сейв: мир — тот, что выбран для него (как на «Сундуках»), не мир с тем же номером (issue #3)
  function stateWith(worldPath: string | null) {
    const knowledge = { version: 100, entries: [] };
    const doc = { knowledge, fog: null, world: worldPath ? { path: worldPath, knowledge } : null } as unknown as EditorState['doc'];
    return { ...initialState, gameRunning: true, doc, slot: { path: 'dir/character0.ksd', source: 'local' as const, slot: 0, name: 'Тест', level: 9, modified: 1 } };
  }
  const appear = () => waitFor(() => expect(altars().length).toBeGreaterThan(0));

  it('показаны всегда: без «Онлайна» — мир слота читается один раз; с «Онлайн» и после выключения — тоже на местах', async () => {
    const f = fakeLive();
    const read: string[] = [];
    render(worldPage(f.live, { 'dir/world0.ksd': world }, read));
    await appear();
    expect(read).toEqual(['dir/world0.ksd']);
    expect(altars()).toHaveLength(1);
    const a = altars()[0]!;
    expect(a.style.getPropertyValue('--px')).toBe('933.375'); // x 3733.5
    expect(a.style.getPropertyValue('--py')).toBe('2194.5'); // z 1462
    expect(a.textContent).toContain('Ваш алтарь Пламени');
    expect(screen.getByText('Ваших алтарей на карте: 1')).toBeTruthy();
    await click();
    await appear();
    expect(altars()).toHaveLength(1);
    await click();
    await appear();
    expect(altars()).toHaveLength(1);
  });

  it('группа «Ваши алтари Пламени» в фильтре: счётчик, галочка скрывает и показывает алтари', async () => {
    render(worldPage(fakeLive().live, { 'dir/world0.ksd': world }));
    await appear();
    const g = screen.getByTestId('map-group-altars');
    expect(g.textContent).toContain('Ваши алтари Пламени');
    expect(g.textContent).toContain('1');
    expect(g.getAttribute('aria-checked')).toBe('true');
    fireEvent.click(g);
    expect(g.getAttribute('aria-checked')).toBe('false');
    expect(altars()).toHaveLength(0);
    fireEvent.click(g);
    expect(altars()).toHaveLength(1);
  });

  it('«Онлайн» без открытого сейва — мир последнего сохранённого слота', async () => {
    const f = fakeLive();
    const read: string[] = [];
    const platform = {
      live: f.live,
      listSaves: async () => [
        { path: 'dir/character0.ksd', source: 'local', slot: 0, name: 'A', level: 1, modified: 5 },
        { path: 'dir/character1.ksd', source: 'local', slot: 1, name: 'B', level: 1, modified: 9 },
      ],
      openSave: async (path: string, opts?: { payloads?: string[]; model?: boolean }) => {
        read.push(path);
        if (path !== 'dir/world1.ksd') throw new Error(`Нет файла ${path}`);
        return openBytes(world, opts);
      },
    } as unknown as Platform;
    render(<MapPage platform={platform} state={running} lang="ru" active={false} top={null} />);
    await settle();
    expect(read).toEqual([]);
    expect(screen.queryByText('Откройте сейв, чтобы видеть свои алтари')).toBeNull();
    await click();
    await appear();
    expect(read).toEqual(['dir/world1.ksd']);
  });

  it('алтари из сейва не зависят от связи с игрой', async () => {
    const f = fakeLive();
    render(worldPage(f.live, { 'dir/world0.ksd': world }));
    await click();
    await f.status(status('absent'));
    await appear();
  });

  it('мир не прочитался — ни меток, ни выдуманного счётчика; прочитался позже — появились', async () => {
    const f = fakeLive();
    const files: Record<string, Uint8Array> = {};
    render(worldPage(f.live, files));
    vi.useFakeTimers();
    try {
      fireEvent.click(toggle());
      await act(async () => { await vi.advanceTimersByTimeAsync(50); });
      expect(altars()).toHaveLength(0);
      expect(screen.queryByText(/Ваших алтарей|алтарей не найдено/i)).toBeNull();
      expect(screen.getByTestId('map-group-altars').textContent).toContain('—'); // в фильтре — без выдуманного числа
      files['dir/world0.ksd'] = world;
      await act(async () => { await vi.advanceTimersByTimeAsync(10_100); });
    } finally { vi.useRealTimers(); }
    await appear();
  });
});

describe('карта: мир сейва (issue #3)', () => {
  const world = new Uint8Array(readFileSync('test/fixtures/preview-world.ksd'));
  const knowledge = { version: 100, entries: [] };
  const page = (worldPath: string | null, worlds: string[], read: string[]) => {
    const platform = {
      live: fakeLive().live, listSaves: async () => [],
      openSave: async (path: string, opts?: { payloads?: string[]; model?: boolean }) => { read.push(path); return openBytes(world, opts); },
    } as unknown as Platform;
    const doc = { knowledge, fog: null, world: worldPath ? { path: worldPath, knowledge } : null } as unknown as EditorState['doc'];
    const state = { ...initialState, gameRunning: true, doc, slot: { path: 'dir/character0.ksd', source: 'local' as const, slot: 0, name: 'Тест', level: 9, modified: 1 } };
    return <MapPage platform={platform} state={state} lang="ru" active={false} top={null} worlds={worlds} />;
  };

  it('персонаж 0 играет в мире 1 — алтари из мира 1, мир 0 не читается', async () => {
    const read: string[] = [];
    render(page('dir/world1.ksd', ['dir/world0.ksd', 'dir/world1.ksd'], read));
    await waitFor(() => expect(screen.queryAllByTestId('map-altar').length).toBeGreaterThan(0));
    expect(read).toEqual(['dir/world1.ksd']);
    expect(screen.queryByTestId('map-no-world')).toBeNull();
  });

  it('мир не выбран — ничего не читается, сказано выбрать мир на «Сундуках»; нет миров — так и сказано', async () => {
    const read: string[] = [];
    render(page(null, ['dir/world3.ksd', 'dir/world4.ksd'], read));
    await settle();
    expect(read).toEqual([]);
    expect(screen.getByTestId('map-no-world').textContent).toContain('Мир не выбран: выберите его на вкладке «Сундуки».');
    cleanup();
    render(page(null, [], read));
    await settle();
    expect(read).toEqual([]);
    expect(screen.getByTestId('map-no-world').textContent).toContain('В папке сейва нет миров');
  });
});

describe('поворот стрелки', () => {
  it('идёт коротким путём через север', () => {
    expect(unwrapDegrees(null, 350)).toBe(350);
    expect(unwrapDegrees(350, 10)).toBe(370);
    expect(unwrapDegrees(370, 350)).toBe(350);
    expect(unwrapDegrees(10, 350)).toBe(-10);
    expect(unwrapDegrees(725, 5)).toBe(725);
    expect(unwrapDegrees(0, -90)).toBe(-90);
  });
});

describe('имитация «Онлайн» в предпросмотре', () => {
  it('точка ходит по кругу, курс — по движению; после остановки молчит', async () => {
    vi.useFakeTimers();
    try {
      const live = previewLive();
      const games: string[] = [];
      const path: { x: number; z: number; yaw: number }[] = [];
      const off = await live.subscribe({ status: (s) => games.push(s.game), player: (p) => path.push(p) });
      expect((await live.status()).game).toBe('off');
      await live.start();
      await vi.advanceTimersByTimeAsync(5000);
      expect(games).toEqual(['connecting', 'ready']);
      expect(path.length).toBeGreaterThan(10);
      expect((await live.status()).game).toBe('ready');
      for (let i = 1; i < path.length; i++) {
        const a = path[i - 1]!, b = path[i]!;
        const step = Math.hypot(b.x - a.x, b.z - a.z);
        expect(step).toBeGreaterThan(0);
        expect(step).toBeLessThan(10);
        // 0 — север (+z), по часовой, +x — восток: как в игре
        const heading = Math.atan2(b.x - a.x, b.z - a.z);
        expect(Math.cos(heading - (a.yaw + b.yaw) / 2)).toBeCloseTo(Math.cos(0), 1);
      }
      await live.start(); // повторный запуск вторую имитацию не создаёт
      const n = path.length;
      await vi.advanceTimersByTimeAsync(1000);
      expect(path.length - n).toBe(4);
      await live.stop();
      expect(games[games.length - 1]).toBe('off');
      const m = path.length;
      await vi.advanceTimersByTimeAsync(3000);
      expect(path.length).toBe(m);
      off();
    } finally { vi.useRealTimers(); }
  });
});

describe('приложение (Tauri)', () => {
  it('команды и события называются как в Rust', async () => {
    const invoked: string[] = [];
    const listeners = new Map<string, (e: { payload: unknown }) => void>();
    const removed: string[] = [];
    vi.resetModules();
    vi.doMock('@tauri-apps/api/core', () => ({ invoke: async (cmd: string) => { invoked.push(cmd); } }));
    vi.doMock('@tauri-apps/api/event', () => ({
      listen: async (name: string, cb: (e: { payload: unknown }) => void) => { listeners.set(name, cb); return () => removed.push(name); },
    }));
    try {
      const { tauriPlatform } = await import('../../src/platform/tauri');
      const live = tauriPlatform().live;
      const got: unknown[] = [];
      const off = await live.subscribe({ status: (s) => got.push(s), player: (p) => got.push(p) });
      expect([...listeners.keys()].sort()).toEqual(['live://player', 'live://status']);
      listeners.get('live://status')!({ payload: { game: 'ready' } });
      listeners.get('live://player')!({ payload: { x: 1 } });
      expect(got).toEqual([{ game: 'ready' }, { x: 1 }]);
      await live.start(); await live.status(); await live.stop();
      expect(invoked).toEqual(['live_start', 'live_status', 'live_stop']);
      off();
      expect(removed.sort()).toEqual(['live://player', 'live://status']);
    } finally { vi.doUnmock('@tauri-apps/api/core'); vi.doUnmock('@tauri-apps/api/event'); vi.resetModules(); }
  });
});

describe('туман войны', () => {
  it('по умолчанию включён, выбор запоминается между запусками', () => {
    const store = new Map<string, string>();
    vi.stubGlobal('localStorage', { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v); } });
    try {
      expect(loadPrefs().fog).toBe(true);
      // старые настройки без поля fog — тоже включён
      store.set('map.view', JSON.stringify({ off: [] }));
      expect(loadPrefs().fog).toBe(true);
      store.set('map.view', JSON.stringify({ off: [], fog: false }));
      expect(loadPrefs().fog).toBe(false);
    } finally { vi.unstubAllGlobals(); }
  });
});

describe('подсказка о тумане и прогрессе (решение 31.12)', () => {
  it('игра запущена, сейв не открыт — подсказка «откройте программу до игры»', async () => {
    render(page(fakeLive().live));
    await settle();
    expect(screen.getByTestId('map-nosave-hint').textContent).toBe(
      'Туман и прогресс берутся из сейва. Откройте программу до игры: тогда сейв откроется, и карта будет следить за ним, пока идёт игра.');
  });
  it('игра не запущена — подсказки нет (сейв можно открыть)', async () => {
    const platform = { live: fakeLive().live, listSaves: async () => [], gameRunning: async () => false } as unknown as Platform;
    render(<MapPage platform={platform} state={initialState} lang="en" active top={null} />);
    await settle();
    expect(screen.queryByTestId('map-nosave-hint')).toBeNull();
  });
});
