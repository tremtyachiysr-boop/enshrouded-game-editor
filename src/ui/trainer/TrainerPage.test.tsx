// @vitest-environment jsdom
// Разовые действия («Добавить опыт», «Макс. стак») неактивны, пока игрок не в мире.
import { act, cleanup, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../core/data/catalog';
import { previewAttributes } from '../../platform/preview';
import type { LiveHandlers, LivePlatform, Platform, TrainerState } from '../../platform/types';
import { TrainerPage } from './TrainerPage';

afterEach(cleanup);

function fakeLive() {
  const subs = new Set<LiveHandlers>();
  const live: LivePlatform = {
    status: async () => ({ game: 'off', build: null, foreignPatches: false, problem: null }),
    start: async () => {},
    stop: async () => {},
    subscribe: async (h) => { subs.add(h); return () => { subs.delete(h); }; },
    trainer: { arm: async () => ({ backup: 'b' }), hold: async () => {}, once: async () => {} },
  };
  const send = (f: (h: LiveHandlers) => void) => act(() => { subs.forEach(f); });
  return { live, send };
}

const trainerState = (reasons: string[]): TrainerState => ({ armed: true, writing: reasons.length === 0, backup: 'b', holds: [], reasons, unverified: [], notice: null });

describe('TrainerPage: разовые действия', () => {
  it('неактивны, пока игрок не в мире, и активны в мире', async () => {
    const { live, send } = fakeLive();
    render(<TrainerPage platform={{ live } as unknown as Platform} cat={loadCatalog()} lang="ru" />);
    await waitFor(() => expect(screen.getByTestId('trainer-page')).toBeTruthy());
    const apply = () => within(screen.getByTestId('trainer-row-addXp')).getAllByRole('button').at(-1) as HTMLButtonElement;
    // Игра на связи, запись включена, но игрок в меню (запись приостановлена).
    send((h) => { h.status({ game: 'ready', build: 1, foreignPatches: false, problem: null }); h.attributes?.(previewAttributes(1)); h.trainer?.(trainerState(['игрок не в мире'])); });
    await waitFor(() => expect(apply().disabled).toBe(true));
    // Вошёл в мир — запись идёт.
    send((h) => { h.attributes?.(previewAttributes(2)); h.trainer?.(trainerState([])); });
    await waitFor(() => expect(apply().disabled).toBe(false));
  });

  it('время суток: кнопки выбора отправляют час разово, внизу страницы', async () => {
    const { live, send } = fakeLive();
    const sent: [string, number][] = [];
    live.trainer = { ...live.trainer!, once: async (id: string, v: number) => { sent.push([id, v]); } };
    render(<TrainerPage platform={{ live } as unknown as Platform} cat={loadCatalog()} lang="ru" />);
    await waitFor(() => expect(screen.getByTestId('trainer-page')).toBeTruthy());
    const sections = screen.getByTestId('trainer-page').querySelectorAll('[data-testid^="trainer-sec-"]');
    expect(sections[sections.length - 1].getAttribute('data-testid')).toBe('trainer-sec-world');
    const noon = () => within(screen.getByTestId('trainer-row-timeOfDay')).getByRole('button', { name: 'Полдень' }) as HTMLButtonElement;
    send((h) => { h.status({ game: 'ready', build: 1, foreignPatches: false, problem: null }); h.attributes?.(previewAttributes(1)); h.trainer?.(trainerState(['игрок не в мире'])); });
    await waitFor(() => expect(noon().disabled).toBe(true));
    send((h) => { h.attributes?.(previewAttributes(2)); h.trainer?.(trainerState([])); });
    await waitFor(() => expect(noon().disabled).toBe(false));
    act(() => { noon().click(); });
    await waitFor(() => expect(sent).toEqual([['timeOfDay', 12]]));
    expect(within(screen.getByTestId('trainer-row-timeOfDay')).getAllByRole('button').map((b) => b.textContent)).toEqual(['Рассвет', 'Утро', 'Полдень', 'Вечер', 'Ночь']);
  });
});
