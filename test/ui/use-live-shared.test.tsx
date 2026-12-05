// @vitest-environment jsdom
// Служба чтения игры одна на программу: карта («Онлайн») и трейнер держат её вместе,
// остановка — только когда ушёл последний (иначе выключение «Онлайн» снимало бы трейнер).
import { act, cleanup, renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { useLive } from '../../src/ui/map/use-live';
import type { LivePlatform } from '../../src/platform/types';

function fakeLive() {
  const calls: string[] = [];
  const live: LivePlatform = {
    status: async () => ({ game: 'off' }) as never,
    start: async (o) => { calls.push(o?.attributes ? 'start+attrs' : 'start'); },
    stop: async () => { calls.push('stop'); },
    subscribe: async () => () => {},
  };
  return { live, calls };
}
const settle = () => act(async () => { for (let i = 0; i < 10; i++) await Promise.resolve(); });

afterEach(cleanup);

describe('useLive: общая служба', () => {
  it('трейнер держит связь, пока карта включает и выключает «Онлайн»', async () => {
    const { live, calls } = fakeLive();
    const trainer = renderHook(() => useLive(live, true, { attributes: true }));
    await settle();
    const map = renderHook(({ on }) => useLive(live, on), { initialProps: { on: true } });
    await settle();
    map.rerender({ on: false });
    await settle();
    map.unmount();
    await settle();
    expect(calls).toEqual(['start+attrs']);
    trainer.unmount();
    await settle();
    expect(calls).toEqual(['start+attrs', 'stop']);
  });

  it('карта была раньше трейнера — служба перезапускается с показателями, остановка одна', async () => {
    const { live, calls } = fakeLive();
    const map = renderHook(() => useLive(live, true));
    await settle();
    const trainer = renderHook(() => useLive(live, true, { attributes: true }));
    await settle();
    expect(calls).toEqual(['start', 'stop', 'start+attrs']);
    map.unmount();
    await settle();
    expect(calls).toHaveLength(3);
    trainer.unmount();
    await settle();
    expect(calls.at(-1)).toBe('stop');
  });
});
