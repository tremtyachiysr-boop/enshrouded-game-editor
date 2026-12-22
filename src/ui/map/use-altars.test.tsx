// @vitest-environment jsdom
// Алтари на карте читаются из мира, выбранного для сейва, а не из мира с тем же номером:
// номер мира не связан с номером персонажа (issue #3).
import { cleanup, renderHook, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Platform, SaveSlot } from '../../platform/types';
import { saveWorldChoice } from '../world-choice';
import { latestWorld, useAltars } from './use-altars';

afterEach(cleanup);
beforeEach(() => {
  const store = new Map<string, string>();
  vi.stubGlobal('localStorage', { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v); } });
});

const slot = (path: string, modified: number): SaveSlot => ({ path, source: 'steam', slot: 0, name: 'Hero', level: 5, modified });

function fake(worlds: string[], slots: SaveSlot[] = []) {
  const openSave = vi.fn(async (_path: string, _opts?: unknown) => ({ payloads: {}, problems: [], sha256: '', model: null }));
  const platform = { openSave, listSaves: async () => slots, listWorlds: async () => worlds } as unknown as Platform;
  return { platform, openSave };
}

describe('алтари: мир сейва', () => {
  it('персонаж 0 играет в мире 1 — читается мир 1, мир 0 не трогается', async () => {
    const { platform, openSave } = fake(['D:/s/world0.ksd', 'D:/s/world1.ksd']);
    renderHook(() => useAltars(platform, 'D:/s/character0.ksd', 'D:/s/world1.ksd', false));
    await waitFor(() => expect(openSave).toHaveBeenCalled());
    expect(openSave.mock.calls.map((c) => c[0])).toEqual(['D:/s/world1.ksd']);
  });

  it('мир для сейва не выбран — мир не читается вовсе (никакого мира «по номеру»)', async () => {
    const { platform, openSave } = fake(['D:/s/world0.ksd']);
    const { result } = renderHook(() => useAltars(platform, 'D:/s/character0.ksd', null, true));
    await new Promise((r) => setTimeout(r, 20));
    expect(openSave).not.toHaveBeenCalled();
    expect(result.current).toBeNull();
  });

  it('«Онлайн» без открытого сейва: мир последнего слота — выбранный для него игроком', async () => {
    const slots = [slot('D:/s/character0.ksd', 5), slot('D:/s/character3.ksd', 1)];
    saveWorldChoice('D:/s/character0.ksd', 'D:/s/world2.ksd');
    const { platform } = fake(['D:/s/world0.ksd', 'D:/s/world2.ksd'], slots);
    expect(await latestWorld(platform)).toBe('D:/s/world2.ksd');
  });

  it('«Онлайн» без открытого сейва: выбора нет и номер не совпал — единственный мир папки; несколько — ни одного', async () => {
    const slots = [slot('D:/s/character0.ksd', 5)];
    expect(await latestWorld(fake(['D:/s/world4.ksd'], slots).platform)).toBe('D:/s/world4.ksd');
    expect(await latestWorld(fake(['D:/s/world4.ksd', 'D:/s/world5.ksd'], slots).platform)).toBeNull();
  });
});
