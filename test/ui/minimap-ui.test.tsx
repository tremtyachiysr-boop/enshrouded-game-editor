// @vitest-environment jsdom
// Миникарта: шестерёнка и настройки на «Карте», связь окна программы с Rust и окном миникарты, само окно миникарты.
import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

// События Tauri для окна миникарты: подписки копим, отправки записываем.
const tauriEvents = vi.hoisted(() => ({
  handlers: new Map<string, (e: { payload: unknown }) => void>(),
  sent: [] as [string, string, unknown][],
}));
vi.mock('@tauri-apps/api/event', () => ({
  listen: async (name: string, cb: (e: { payload: unknown }) => void) => {
    tauriEvents.handlers.set(name, cb);
    return () => tauriEvents.handlers.delete(name);
  },
  emitTo: async (target: string, name: string, payload?: unknown) => { tauriEvents.sent.push([target, name, payload]); },
}));

import { MapPage } from '../../src/ui/map/MapPage';
import { MinimapWindow } from '../../src/ui/minimap/MinimapWindow';
import { mapData } from '../../src/core/rules/map';
import { initialState } from '../../src/ui/state/document-store';
/** Игра запущена: «Онлайн» доступен только при ней (решение 31.12.2026). */
const running = { ...initialState, gameRunning: true };
import type { LiveHandlers, LivePlatform, MinimapApi, MinimapFeed, MinimapKeysCheck, MinimapWindowState, Platform } from '../../src/platform/types';

const store = new Map<string, string>();
beforeEach(() => {
  store.clear();
  tauriEvents.handlers.clear();
  tauriEvents.sent.length = 0;
  vi.stubGlobal('localStorage', { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v); } });
  vi.stubGlobal('ResizeObserver', class {
    constructor(private cb: () => void) {}
    observe() { this.cb(); }
    disconnect() {}
  });
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({ width: 800, height: 800, left: 0, top: 0 } as DOMRect);
  (HTMLImageElement.prototype as unknown as { decode: () => Promise<void> }).decode = async () => {};
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.unstubAllGlobals(); });

const settle = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });
const OK: MinimapKeysCheck = { toggle: null };

function fakeMinimap() {
  const calls = { config: [] as Parameters<MinimapApi['config']>[0][], online: [] as boolean[], feeds: [] as MinimapFeed[] };
  let h: Parameters<MinimapApi['subscribe']>[0] | null = null;
  let answer: MinimapKeysCheck = OK;
  const api: MinimapApi = {
    config: async (cfg) => { calls.config.push(cfg); return answer; },
    online: async (on) => { calls.online.push(on); return answer; },
    send: async (feed) => { calls.feeds.push(feed); },
    subscribe: async (handlers) => { h = handlers; return () => { h = null; }; },
  };
  return {
    api, calls,
    answer: (a: MinimapKeysCheck) => { answer = a; },
    ready: () => act(() => { h?.ready(); }),
    state: (s: MinimapWindowState) => act(() => { h?.state(s); }),
  };
}

function live(): LivePlatform {
  const subs = new Set<LiveHandlers>();
  return {
    status: async () => ({ game: 'off', build: null, foreignPatches: null, problem: null }),
    start: async () => {}, stop: async () => {},
    subscribe: async (hs) => { subs.add(hs); return () => { subs.delete(hs); }; },
  };
}

function page(minimap?: MinimapApi) {
  const platform = { live: live(), listSaves: async () => [], gameRunning: async () => true, ...(minimap ? { minimap } : {}) } as unknown as Platform;
  return <MapPage platform={platform} state={running} lang="ru" active top={null} />;
}

describe('шестерёнка миникарты на «Карте»', () => {
  it('нет миникарты в сборке — нет и шестерёнки', async () => {
    render(page());
    await settle();
    expect(screen.queryByTestId('minimap-gear')).toBeNull();
  });

  it('настройки уходят в Rust, «Онлайн» включает сочетания', async () => {
    const mm = fakeMinimap();
    render(page(mm.api));
    await settle();
    expect(mm.calls.config.at(-1)).toEqual({ toggle: 'Ctrl+Shift+KeyM', size: 260, corner: 'top-right', dx: 40, dy: 40 });
    expect(mm.calls.online).toEqual([false]);
    fireEvent.click(screen.getByRole('switch', { name: 'Онлайн' }));
    await settle();
    expect(mm.calls.online).toEqual([false, true]);
    // окну миникарты — вид и только видимые метки со значком
    const feed = mm.calls.feeds.at(-1)!;
    expect(feed.view).toMatchObject({ scale: 0.5, size: 260, transparency: 10, borders: true });
    expect(feed.points.length).toBeGreaterThan(50);
    expect(feed.states).toHaveLength(feed.points.length);
    const groups = new Map(mapData.groups.map((g) => [g.id, g]));
    expect(feed.points.every((i) => !!groups.get(mapData.points[i]!.g)?.icon)).toBe(true);
    const off = new Set(mapData.groups.filter((g) => !g.on).map((g) => g.id));
    expect(feed.points.some((i) => off.has(mapData.points[i]!.g))).toBe(false); // выключенные в фильтре группы не идут
    // окно миникарты загрузилось — получает вид и метки сразу
    const before = mm.calls.feeds.length;
    mm.ready();
    expect(mm.calls.feeds.length).toBe(before + 1);
  });

  it('панель: одно сочетание, масштаб в метрах тем же полем, что размер, угол; поворота и блокировки нет', async () => {
    const mm = fakeMinimap();
    render(page(mm.api));
    await settle();
    fireEvent.click(screen.getByTestId('minimap-gear'));
    expect(screen.getByTestId('minimap-panel')).toBeTruthy();
    expect(screen.getByTestId('minimap-offline')).toBeTruthy(); // «Онлайн» выключен — подсказка
    // колесо над панелью прокручивает её, а не масштаб карты (карта колесо над собой забирает)
    expect(fireEvent.wheel(screen.getByTestId('minimap-offline'), { deltaY: 100 })).toBe(true);
    expect(fireEvent.wheel(document.querySelector('.map-view')!, { deltaY: 100 })).toBe(false);
    expect(screen.getByTestId('minimap-key-toggle').textContent).toBe('Ctrl + Shift + M');

    // новое сочетание: щелчок и нажатие; без Ctrl/Alt — нельзя
    fireEvent.click(screen.getByTestId('minimap-key-toggle'));
    expect(screen.getByTestId('minimap-key-toggle').textContent).toBe('Нажмите сочетание…');
    fireEvent.keyDown(window, { code: 'KeyK', key: 'k' });
    expect(screen.getByText('Такое сочетание задать нельзя.')).toBeTruthy();
    fireEvent.keyDown(window, { code: 'KeyK', key: 'K', ctrlKey: true, altKey: true });
    await settle();
    expect(mm.calls.config.at(-1)?.toggle).toBe('Ctrl+Alt+KeyK');
    expect(screen.getByTestId('minimap-key-toggle').textContent).toBe('Ctrl + Alt + K');
    expect(JSON.parse(store.get('map.minimap')!).toggle).toBe('Ctrl+Alt+KeyK'); // запомнено

    // занято другой программой — так и пишем
    mm.answer({ toggle: 'busy' });
    fireEvent.click(screen.getByTestId('minimap-corner-bottom-left'));
    await settle();
    expect(mm.calls.config.at(-1)?.corner).toBe('bottom-left');
    expect(screen.getByText('Это сочетание занято другой программой.')).toBeTruthy();

    const panel = within(screen.getByTestId('minimap-panel'));
    expect(screen.queryByTestId('minimap-key-lock')).toBeNull();
    expect(panel.queryByRole('group')).toBeNull(); // переключателя «Север сверху / За игроком» нет
    expect(screen.getByTestId('minimap-panel').textContent).not.toMatch(/пиксел/i);
    const scale = panel.getByLabelText('Масштаб, м') as HTMLInputElement;
    expect(scale.value).toBe('520');
    expect(scale.closest('.kit-number')).toBeTruthy(); // то же поле, что «Размер» и «Прозрачность»
    fireEvent.click(within(scale.closest('.kit-number') as HTMLElement).getByTitle('Увеличить'));
    expect(scale.value).toBe('570');
    fireEvent.change(scale, { target: { value: '1040' } });
    fireEvent.blur(scale);
    expect(scale.value).toBe('1040');
    expect(JSON.parse(store.get('map.minimap')!)).toMatchObject({ scale: 0.25, corner: 'bottom-left' });
  });
});

describe('окно миникарты', () => {
  const feed = (over: Partial<MinimapFeed['view']> = {}): MinimapFeed => {
    const i = mapData.points.findIndex((p) => mapData.groups.find((g) => g.id === p.g)?.icon);
    return { view: { transparency: 20, scale: 1, size: 260, borders: true, ...over }, points: [i], states: 'd', altars: [{ x: mapData.points[i]!.x - 10, z: mapData.points[i]!.z }] };
  };
  const send = (name: string, payload: unknown) => act(() => { tauriEvents.handlers.get(name)?.({ payload }); });

  it('просит вид и метки; игрок в центре; север всегда сверху, стрелка по курсу', async () => {
    Object.defineProperty(window, 'innerWidth', { value: 260, configurable: true });
    Object.defineProperty(window, 'innerHeight', { value: 260, configurable: true });
    render(<MinimapWindow />);
    await settle();
    expect(tauriEvents.sent).toContainEqual(['main', 'minimap://ready', undefined]);
    const p0 = mapData.points[feed().points[0]!]!;
    send('minimap://feed', feed());
    send('live://player', { x: p0.x + 5, y: 0, z: p0.z, yaw: Math.PI / 2, t: 0 });
    const world = screen.getByTestId('minimap-world');
    expect(world.style.transform).toMatch(/^translate\(130px, 130px\) rotate\(0deg\)/);
    expect(screen.getByTestId('minimap-player').style.transform).toBe('rotate(90deg)');
    expect(screen.getByTestId('minimap').style.opacity).toBe('0.8');
    expect(document.querySelectorAll('.mm-pin').length).toBe(2); // метка рядом и свой алтарь
  });

  it('колесо мыши масштаб не меняет и окну программы ничего не шлёт; масштаб — из настроек', async () => {
    render(<MinimapWindow />);
    await settle();
    send('minimap://feed', feed());
    send('live://player', { x: 100, y: 0, z: 100, yaw: 0, t: 0 });
    const before = tauriEvents.sent.length;
    const tr = screen.getByTestId('minimap-world').style.transform;
    fireEvent.wheel(screen.getByTestId('minimap'), { deltaY: -100 });
    expect(tauriEvents.sent.length).toBe(before);
    expect(screen.getByTestId('minimap-world').style.transform).toBe(tr);
    send('minimap://feed', feed({ scale: 0.5 }));
    expect(screen.getByTestId('minimap-world').style.transform).not.toBe(tr);
  });
});
