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

describe('TrainerPage: чужие изменения игры — включение на свой риск', () => {
  const off: TrainerState = { armed: false, writing: false, backup: null, holds: [], reasons: [], unverified: [], notice: null };
  function setup(risk: boolean, foreign = true) {
    const { live, send } = fakeLive();
    const calls: [boolean, boolean | undefined][] = [];
    live.trainer = { ...live.trainer!, arm: async (on: boolean, r?: boolean) => { calls.push([on, r]); return { backup: 'b' }; } };
    render(<TrainerPage platform={{ live } as unknown as Platform} cat={loadCatalog()} lang="ru" />);
    const sw = () => within(screen.getByTestId('trainer-row-write')).getByRole('switch') as HTMLButtonElement;
    const ready = async () => {
      await waitFor(() => expect(screen.getByTestId('trainer-page')).toBeTruthy());
      await act(async () => {}); // подписка на события — асинхронная
      send((h) => { h.status({ game: 'ready', build: 1, foreignPatches: foreign, problem: null }); h.attributes?.(previewAttributes(2)); h.trainer?.({ ...off, risk }); });
      await waitFor(() => expect(sw().disabled).toBe(false));
    };
    return { calls, sw, ready };
  }

  it('без согласия: окно с двумя кнопками, «Отмена» ничего не включает, «Включить» — с согласием', async () => {
    const { calls, sw, ready } = setup(false);
    await ready();
    expect(screen.queryByRole('dialog')).toBeNull(); // само появление чужих изменений окна не вызывает
    act(() => { sw().click(); });
    const dlg = await screen.findByRole('dialog');
    expect(dlg.textContent).toContain('мод или другая программа');
    expect(dlg.textContent).toContain('«Бэкапы»');
    expect(dlg.textContent).not.toMatch(/Kiln|байт|памят|код/i);
    const buttons = within(dlg).getAllByRole('button').filter((b) => b.closest('.kit-confirm__actions'));
    expect(buttons.map((b) => b.textContent)).toEqual(['Отмена', 'Включить']);
    expect(buttons[0].closest('.kit-button-group--row')).toBeTruthy(); // кнопки одной ширины
    expect(buttons[0].className).toContain('kit-button--danger'); // «Отмена» — красная
    expect(buttons[1].className).toContain('kit-button--success'); // «Включить» — зелёная
    act(() => { buttons[0].click(); });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(calls).toEqual([]);
    act(() => { sw().click(); });
    const again = await screen.findByRole('dialog');
    act(() => { within(again).getByRole('button', { name: 'Включить' }).click(); });
    await waitFor(() => expect(calls).toEqual([[true, true]]));
  });

  it('согласие уже дано в этом запуске игры или чужих изменений нет — включается сразу', async () => {
    for (const [risk, foreign] of [[true, true], [false, false]] as const) {
      const { calls, sw, ready } = setup(risk, foreign);
      await ready();
      act(() => { sw().click(); });
      await waitFor(() => expect(calls).toEqual([[true, undefined]]));
      expect(screen.queryByRole('dialog')).toBeNull();
      cleanup();
    }
  });

  it('трейнер выключен из-за чужих изменений — понятный текст RU и EN', async () => {
    const { noticeText } = await import('./TrainerPage');
    const cat = loadCatalog();
    for (const n of ['в коде игры чужие изменения — запись выключена', 'игра не открылась на запись: в коде игры чужие изменения (свежая сверка)']) {
      expect(noticeText(n, cat, 'ru')).toContain('на свой риск');
      expect(noticeText(n, cat, 'en')).toContain('own risk');
    }
  });
});
