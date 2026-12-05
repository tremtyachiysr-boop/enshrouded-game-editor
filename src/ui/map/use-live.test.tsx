// @vitest-environment jsdom
// Служба связи одна; статус она шлёт только при смене. Кто подписался позже (карта после трейнера),
// берёт текущий статус сам, иначе «Онлайн» остаётся пустым, а позиция отбрасывается.
import { act, cleanup, renderHook, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import type { LiveHandlers, LivePlatform, LiveStatus } from '../../platform/types';
import { useLive } from './use-live';

afterEach(cleanup);

const READY: LiveStatus = { game: 'ready', build: 1, foreignPatches: false, problem: null };

function fakeLive(current: LiveStatus) {
  const subs = new Set<LiveHandlers>();
  const live: LivePlatform = {
    status: async () => current,
    start: async () => {},
    stop: async () => {},
    subscribe: async (h) => { subs.add(h); return () => { subs.delete(h); }; },
    trainer: { arm: async () => ({ backup: null }), hold: async () => {}, once: async () => {} },
  };
  const send = (f: (h: LiveHandlers) => void) => act(() => { subs.forEach(f); });
  return { live, send };
}

describe('useLive: поздний подписчик', () => {
  it('получает текущий статус без нового события и принимает позицию', async () => {
    const { live, send } = fakeLive(READY);
    const { result } = renderHook(() => useLive(live, true));
    await waitFor(() => expect(result.current.status?.game).toBe('ready'));
    send((h) => h.player({ x: 1, z: 2, y: 3, heading: 0 } as never));
    await waitFor(() => expect(result.current.player).not.toBeNull());
  });

  it('событие, пришедшее раньше ответа, не перетирается старым статусом', async () => {
    let release: (s: LiveStatus) => void = () => {};
    const { live, send } = fakeLive(READY);
    live.status = () => new Promise<LiveStatus>((r) => { release = r; });
    const { result } = renderHook(() => useLive(live, true));
    await waitFor(() => expect(result.current.status).toBeNull());
    send((h) => h.status({ ...READY, game: 'in-menu' }));
    await act(async () => { release({ ...READY, game: 'searching' }); });
    expect(result.current.status?.game).toBe('in-menu');
  });
});
