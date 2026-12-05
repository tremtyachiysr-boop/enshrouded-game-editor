// @vitest-environment jsdom
import { act, cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { GameGate } from '../../src/ui/shell/GameGate';
import type { Platform } from '../../src/platform/types';
import { initialState, reducer, canSave } from '../../src/ui/state/document-store';

beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { cleanup(); vi.useRealTimers(); });

function fakePlatform(state: { running: boolean }): Platform {
  return { gameRunning: async () => state.running } as unknown as Platform;
}

const tick = async (ms: number) => { await act(async () => { await vi.advanceTimersByTimeAsync(ms); }); };

describe('GameGate', () => {
  it('пока игра запущена — экран «Закройте Enshrouded», после закрытия сейв открывается сам', async () => {
    const st = { running: true };
    render(<GameGate platform={fakePlatform(st)} lang="ru" docOpen={false}><div>сейв открыт</div></GameGate>);
    await tick(0);
    expect(screen.getByText(/Закройте Enshrouded/)).toBeTruthy();
    expect(screen.queryByText('сейв открыт')).toBeNull();
    st.running = false;
    await tick(2000);
    expect(screen.getByText('сейв открыт')).toBeTruthy();
    expect(screen.queryByText(/Закройте Enshrouded/)).toBeNull();
  });

  it('игру запустили на списке слотов (сейв не открыт) — экран «Закройте Enshrouded» снова', async () => {
    const st = { running: false };
    render(<GameGate platform={fakePlatform(st)} lang="ru" docOpen={false}><div>список слотов</div></GameGate>);
    await tick(0);
    expect(screen.getByText('список слотов')).toBeTruthy();
    st.running = true;
    await tick(2000);
    expect(screen.getByText(/Закройте Enshrouded/)).toBeTruthy();
    expect(screen.queryByText('список слотов')).toBeNull();
  });

  it('игру запустили при открытом сейве — сейв остаётся, onRunning(true) один раз, «Сохранить» заблокировано', async () => {
    const st = { running: false };
    const seen: boolean[] = [];
    render(<GameGate platform={fakePlatform(st)} lang="ru" docOpen onRunning={(v) => seen.push(v)}><div>сейв открыт</div></GameGate>);
    await tick(0);
    expect(screen.getByText('сейв открыт')).toBeTruthy();
    st.running = true;
    await tick(2000);
    await tick(2000);
    await tick(2000);
    expect(seen).toEqual([false, true]);
    expect(screen.getByText('сейв открыт')).toBeTruthy();
    expect(screen.queryByText(/Закройте Enshrouded/)).toBeNull();
    // то, что вешает на это приложение: действие в хранилище блокирует сохранение
    const s = reducer({ ...initialState, dirty: true, doc: { readOnly: null } as never }, { type: 'gameRunning', value: true }, {} as never);
    expect(s.gameRunning).toBe(true);
    expect(canSave(s, {} as never)).toEqual({ ok: false, reason: 'save.reason.gameRunning' });
  });

  it('опрашивает раз в 2 секунды', async () => {
    const fn = vi.fn(async () => false);
    render(<GameGate platform={{ gameRunning: fn } as unknown as Platform} lang="ru"><div /></GameGate>);
    await tick(0);
    const n = fn.mock.calls.length;
    await tick(2000);
    expect(fn.mock.calls.length).toBe(n + 1);
    await tick(1999);
    expect(fn.mock.calls.length).toBe(n + 1);
  });
});
