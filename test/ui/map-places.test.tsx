// @vitest-environment jsdom
// Названия мест на карте: все рисуются (на общем виде прозрачные, видны при сильном приближении — так задумано),
// наведение на строку фильтра «Названия мест» выделяет их, выключенный фильтр убирает.
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { MapPage } from '../../src/ui/map/MapPage';
import { mapData } from '../../src/core/rules/map';
import { initialState } from '../../src/ui/state/document-store';
/** Игра запущена: «Онлайн» доступен только при ней (решение 31.12.2026). */
const running = { ...initialState, gameRunning: true };
import type { Platform } from '../../src/platform/types';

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

const settle = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });

describe('карта: названия мест', () => {
  it('все места рисуются, наведение на строку фильтра выделяет их', async () => {
    const live = {
      status: async () => ({ game: 'off', build: null, foreignPatches: null, problem: null }),
      start: async () => {}, stop: async () => {}, subscribe: async () => () => {},
      trainer: { arm: async () => ({ backup: 'b' }), hold: async () => {}, once: async () => {}, refresh: async () => {}, canTeleport: async () => false, teleport: async () => {} },
    };
    render(<MapPage platform={{ live, listSaves: async () => [] } as unknown as Platform} state={running} lang="ru" active top={null} />);
    await settle();
    const total = mapData.points.filter((p) => p.g === 'place').length;
    expect(total).toBeGreaterThan(0);
    const places = () => [...document.querySelectorAll('.map-place')];
    expect(places()).toHaveLength(total);
    expect(places().map((e) => e.textContent)).toContain('Гавань Пайк');

    const row = screen.getByText('Названия мест').closest('button')!;
    fireEvent.mouseEnter(row);
    expect(places().every((e) => e.classList.contains('is-focus'))).toBe(true);

    fireEvent.click(row); // фильтр выключен — названий нет
    expect(places()).toHaveLength(0);
  });
});
