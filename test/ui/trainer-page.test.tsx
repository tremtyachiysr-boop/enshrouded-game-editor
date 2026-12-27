// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, renderHook, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { loadCatalog } from '../../src/core/data/catalog';
import { previewAttributes, previewLive } from '../../src/platform/preview';
import { useLive } from '../../src/ui/map/use-live';
import { TrainerPage } from '../../src/ui/trainer/TrainerPage';
import type { LiveAttributes, LiveHandlers, LivePlatform, LiveStatus, Platform, TrainerState } from '../../src/platform/types';

afterEach(cleanup);

const status = (game: LiveStatus['game']): LiveStatus => ({ game, build: null, foreignPatches: null, problem: null });
const settle = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });

function fake() {
  const subs = new Set<LiveHandlers>();
  const starts: unknown[] = [];
  const live: LivePlatform = {
    status: async () => status('off'),
    start: async (o) => { starts.push(o); },
    stop: async () => {},
    subscribe: async (h) => { subs.add(h); return () => { subs.delete(h); }; },
  };
  return {
    live, starts,
    status: (s: LiveStatus) => act(() => { subs.forEach((h) => h.status(s)); }),
    attrs: (a: LiveAttributes) => act(() => { subs.forEach((h) => h.attributes?.(a)); }),
  };
}
const cat = loadCatalog();
const platformOf = (live: LivePlatform) => ({ live } as unknown as Platform);

describe('useLive с показателями', () => {
  it('просит показатели у платформы и сбрасывает их, когда связь пропала', async () => {
    const f = fake();
    const { result } = renderHook(() => useLive(f.live, true, { attributes: true }));
    await settle();
    expect(f.starts).toEqual([{ attributes: true }]);
    await f.status(status('ready'));
    await f.attrs(previewAttributes(10));
    expect(result.current.attributes?.state).toBe('ok');
    await f.status(status('in-menu'));
    expect(result.current.attributes).toBeNull();
  });
  it('без параметра — старый запуск без аргументов', async () => {
    const f = fake();
    renderHook(() => useLive(f.live, true));
    await settle();
    expect(f.starts).toEqual([undefined]);
  });
});

describe('TrainerPage', () => {
  it('разделы-блоки по схеме, живые значения, управление неактивно «в разработке»', async () => {
    render(<TrainerPage platform={platformOf(previewLive())} cat={cat} lang="ru" />);
    await settle();
    await act(async () => { await new Promise((r) => setTimeout(r, 600)); });
    for (const s of ['player', 'combat', 'inventory', 'progress', 'movement']) {
      expect(screen.getByTestId(`trainer-sec-${s}`)).toBeTruthy();
    }
    // Переключатели «бесконечно» — без чисел (только название и переключатель).
    for (const id of ['health', 'mana', 'stamina', 'oxygen', 'fogResistance', 'bodyHeat']) {
      expect(screen.getByTestId(`trainer-row-${id}`).textContent).not.toMatch(/\d+ \/ \d+/);
    }
    // Только показ — готово; функции с управлением — «в разработке», кнопки выключены.
    expect(screen.getByTestId('trainer-row-level').textContent).toContain('12');
    expect(screen.getByTestId('trainer-row-level').textContent).not.toContain('в разработке');
    expect(screen.getByTestId('trainer-row-experience').textContent).toContain('6112 / 7325');
    expect(screen.queryByTestId('trainer-row-noCraftCost')).toBeNull(); // убрано пользователем 29.11
    expect(screen.getByTestId('trainer-row-comfort').textContent).not.toContain('в разработке');
    // Значения боя со звёздочкой убраны (пользователь 29.11).
    expect(screen.getByTestId('trainer-row-damageMelee').textContent).not.toMatch(/\d/);
    expect(screen.getByTestId('trainer-page').textContent).not.toContain(' *');
    // Ближний бой убран (пользователь 29.11); натяжение лука — множитель.
    expect(screen.queryByTestId('trainer-row-attackTime')).toBeNull();
    const field = (id: string) => (screen.getByTestId(`trainer-row-${id}`).querySelector('input') as HTMLInputElement).value;
    expect(field('bowDraw')).toBe('×0,5');
    expect(field('critChance')).toBe('50 %');
    expect(field('addXp')).toBe('1000');
    expect(screen.getByTestId('trainer-row-stamina').querySelector('[role="switch"]')).toBeTruthy();
    // До «Активировать» всё управление боя неактивно.
    const buttons = screen.getByTestId('trainer-sec-combat').querySelectorAll('.trainer-row [role="switch"]');
    expect(buttons.length).toBeGreaterThan(0);
    buttons.forEach((b) => expect((b as HTMLButtonElement).disabled).toBe(true));
    for (const s of ['teleport', 'enemies']) expect(screen.queryByTestId(`trainer-sec-${s}`)).toBeNull();
    expect(screen.getByTestId('trainer-sec-world')).toBeTruthy(); // «Мир»: выбор времени суток (05.12)
    // В блоке «Связь и защита» — только статус и «Активировать», без пометок.
    expect(screen.getByTestId('trainer-page').textContent).not.toMatch(/Только показ|Не сверено|Имитация/);
    // Блока «Сверка с игрой» нет (убран по просьбе пользователя).
    expect(screen.queryByTestId('trainer-more')).toBeNull();
    expect(screen.getByTestId('trainer-page').textContent).not.toContain('Сверка с игрой');
  });
  it('no-server: без пометок, значения — прочерк, «Активировать» неактивно', async () => {
    const f = fake();
    render(<TrainerPage platform={platformOf(f.live)} cat={cat} lang="ru" />);
    await settle();
    await f.status(status('ready'));
    await f.attrs({ state: 'no-server', verified: true, attrs: [], networkServer: null, networkClient: null, t: 0 });
    expect(screen.getByTestId('trainer-live-status').textContent).toBe('Игра запущена');
    expect(screen.queryByTestId('trainer-more')).toBeNull();
  });
  it('absent/bad: прочерк; проверенные значения без пометки', async () => {
    const f = fake();
    render(<TrainerPage platform={platformOf(f.live)} cat={cat} lang="en" />);
    await settle();
    await f.status(status('ready'));
    const a = previewAttributes(1);
    a.attrs[0].server = { state: 'absent' };
    a.attrs[1].server = { state: 'bad' };
    await f.attrs({ ...a, verified: true });
    expect(screen.queryByTestId('trainer-row-noCraftCost')).toBeNull();
  });
  it('запись: включается, только когда игрок читается; выносливость держится, выключение снимает всё', async () => {
    const live = previewLive();
    render(<TrainerPage platform={platformOf(live)} cat={cat} lang="ru" />);
    await settle();
    const sw = (id: string) => screen.getByTestId(`trainer-row-${id}`).querySelector('[role="switch"]') as HTMLButtonElement;
    // Ещё не на связи — включить нельзя, выносливость неактивна.
    expect(sw('write').disabled).toBe(true);
    await act(async () => { await new Promise((r) => setTimeout(r, 600)); });
    expect(sw('write').disabled).toBe(false);
    expect(sw('stamina').disabled).toBe(true);
    expect(screen.getByTestId('trainer-row-stamina').textContent).not.toContain('в разработке');
    expect(screen.getByTestId('trainer-page').textContent).not.toContain('в разработке');
    // «Без урона от падения» — готовая функция (FallDamage), включается после «Активировать».
    expect(screen.getByTestId('trainer-row-noFallDamage').textContent).not.toContain('в разработке');
    expect(sw('noFallDamage').disabled).toBe(true);
    await act(async () => { fireEvent.click(sw('write')); await new Promise((r) => setTimeout(r, 50)); });
    expect(sw('write').getAttribute('aria-checked')).toBe('true');
    expect(screen.getByTestId('trainer-page').textContent).not.toMatch(/Бэкап|имитация/);
    await act(async () => { fireEvent.click(sw('stamina')); await new Promise((r) => setTimeout(r, 600)); });
    expect(sw('stamina').getAttribute('aria-checked')).toBe('true');
    await act(async () => { fireEvent.click(sw('noFallDamage')); await new Promise((r) => setTimeout(r, 50)); });
    expect(sw('noFallDamage').getAttribute('aria-checked')).toBe('true');
    expect(screen.getByTestId('trainer-row-stamina').textContent).not.toContain('150 / 150');
    expect(screen.getByTestId('trainer-page').textContent).not.toContain('Режим разработчика');
    await act(async () => { fireEvent.click(sw('write')); await new Promise((r) => setTimeout(r, 50)); });
    expect(sw('write').getAttribute('aria-checked')).toBe('false');
    expect(sw('stamina').getAttribute('aria-checked')).toBe('false');
  });
  it('нет команд записи (сборка без trainer-write) — переключатель неактивен', async () => {
    const f = fake();
    render(<TrainerPage platform={platformOf(f.live)} cat={cat} lang="ru" />);
    await settle();
    await f.status(status('ready'));
    await f.attrs({ ...previewAttributes(1), verified: true });
    const sw = screen.getByTestId('trainer-row-write').querySelector('[role="switch"]') as HTMLButtonElement;
    expect(sw.disabled).toBe(true);
    expect(screen.getByTestId('trainer-page').textContent).not.toContain('не встроена');
  });
  it('ошибки — окном с «ОК»: ошибка включения, автоотключение (и из-за чужих изменений); повтор не всплывает', async () => {
    const f = fake();
    const trainerSubs = new Set<(s: TrainerState) => void>();
    const live: LivePlatform = {
      ...f.live,
      subscribe: async (h) => {
        const off = await f.live.subscribe(h);
        if (h.trainer) trainerSubs.add(h.trainer);
        return () => { off(); if (h.trainer) trainerSubs.delete(h.trainer); };
      },
      trainer: { arm: async () => { throw new Error('бэкап не удался'); }, hold: async () => {}, once: async () => {} },
    };
    const push = (s: TrainerState) => act(() => { trainerSubs.forEach((h) => h(s)); });
    const ok = () => fireEvent.click(screen.getByRole('button', { name: 'ОК' }));
    render(<TrainerPage platform={platformOf(live)} cat={cat} lang="ru" />);
    await settle();
    await f.status(status('ready'));
    await f.attrs({ ...previewAttributes(1), verified: true });
    expect(screen.queryByTestId('trainer-alert')).toBeNull();
    const sw = screen.getByTestId('trainer-row-write').querySelector('[role="switch"]') as HTMLButtonElement;
    await act(async () => { fireEvent.click(sw); await new Promise((r) => setTimeout(r, 0)); });
    expect(screen.getByTestId('trainer-alert').textContent).toContain('Не получилось включить трейнер');
    expect(screen.getByTestId('trainer-alert').textContent).toContain('бэкап не удался');
    ok();
    expect(screen.queryByTestId('trainer-alert')).toBeNull();
    const st: TrainerState = { armed: false, writing: false, backup: null, holds: [], reasons: ['пауза'], unverified: [], notice: 'stamina: выключено — RootChanged' };
    await push(st);
    expect(screen.getByTestId('trainer-alert').textContent).toBe('«Выносливость» выключено: игра на время потеряла персонажа — загрузка, смерть или выход в меню. Если нужно, включите снова.');
    expect(screen.getByTestId('trainer-page').textContent).not.toContain('пауза');
    ok();
    await push({ ...st, holds: [] });
    expect(screen.queryByTestId('trainer-alert')).toBeNull();
    // Чужие изменения игры и выключение из-за них — красная надпись у «Активировать», без окна (решение 27.12).
    expect(screen.queryByTestId('trainer-modified')).toBeNull();
    await f.status({ ...status('ready'), foreignPatches: true });
    expect(screen.queryByTestId('trainer-alert')).toBeNull();
    expect(screen.getByTestId('trainer-modified').textContent).toBe('Внимание. Игра модифицирована.');
    await f.status({ ...status('ready'), foreignPatches: false });
    expect(screen.queryByTestId('trainer-modified')).toBeNull();
    await push({ ...st, notice: 'в коде игры чужие изменения — запись выключена' });
    expect(screen.queryByTestId('trainer-alert')).toBeNull();
    expect(screen.getByTestId('trainer-modified')).toBeTruthy();
  });
  it('новая версия игры: предупреждение; функции без самопроверки неактивны с пометкой', async () => {
    const f = fake();
    const trainerSubs = new Set<(s: TrainerState) => void>();
    const live: LivePlatform = {
      ...f.live,
      subscribe: async (h) => {
        const off = await f.live.subscribe(h);
        if (h.trainer) trainerSubs.add(h.trainer);
        return () => { off(); if (h.trainer) trainerSubs.delete(h.trainer); };
      },
      trainer: { arm: async () => ({ backup: 'b' }), hold: async () => {}, once: async () => {} },
    };
    render(<TrainerPage platform={platformOf(live)} cat={cat} lang="ru" />);
    await settle();
    await f.status(status('ready'));
    expect(screen.queryByTestId('trainer-adapted')).toBeNull();
    await f.status({ ...status('ready'), adapted: true });
    await f.attrs({ ...previewAttributes(1), verified: true });
    expect(screen.queryByTestId('trainer-adapted'), 'на новой версии игры предупреждения нет').toBeNull();
    const st: TrainerState = { armed: true, writing: false, backup: 'b', holds: [], reasons: [], unverified: [], notice: null, unavailable: ['oxygen', 'fall'] };
    await act(() => { trainerSubs.forEach((h) => h(st)); });
    const sw = (id: string) => screen.getByTestId(`trainer-row-${id}`).querySelector('[role="switch"]') as HTMLButtonElement;
    expect(sw('oxygen').disabled).toBe(true);
    expect(sw('noFallDamage').disabled).toBe(true);
    expect(sw('stamina').disabled).toBe(false);
    expect(screen.getByTestId('trainer-off-oxygen').textContent).toBe('Функция недоступна');
    expect(screen.queryByTestId('trainer-off-stamina')).toBeNull();
  });
  it('числа: ввод в пределах, значение уходит в единицах игры; «Добавить опыт» — разово', async () => {
    const f = fake();
    const calls: unknown[][] = [];
    const trainerSubs = new Set<(s: TrainerState) => void>();
    const live: LivePlatform = {
      ...f.live,
      subscribe: async (h) => {
        const off = await f.live.subscribe(h);
        if (h.trainer) trainerSubs.add(h.trainer);
        return () => { off(); if (h.trainer) trainerSubs.delete(h.trainer); };
      },
      trainer: {
        arm: async () => ({ backup: 'b' }),
        hold: async (...a) => { calls.push(['hold', ...a]); },
        once: async (...a) => { calls.push(['once', ...a]); },
      },
    };
    render(<TrainerPage platform={platformOf(live)} cat={cat} lang="ru" />);
    await settle();
    await f.status(status('ready'));
    await f.attrs({ ...previewAttributes(1), verified: true });
    const st: TrainerState = { armed: true, writing: true, backup: 'b', holds: [], reasons: [], unverified: [], notice: null };
    await act(() => { trainerSubs.forEach((h) => h(st)); });
    const row = (id: string) => screen.getByTestId(`trainer-row-${id}`);
    const input = (id: string) => row(id).querySelector('input') as HTMLInputElement;
    // Крит: 90 % → не выше 75 %; в игру — доля 0.75.
    fireEvent.change(input('critChance'), { target: { value: '90' } });
    fireEvent.blur(input('critChance'));
    expect(input('critChance').value).toBe('75 %');
    await act(async () => { fireEvent.click(row('critChance').querySelector('[role="switch"]') as HTMLElement); await new Promise((r) => setTimeout(r, 0)); });
    expect(calls.at(-1)).toEqual(['hold', 'critChance', true, 0.75]);
    // Включено — изменение числа сразу уходит в игру.
    await act(async () => { await new Promise((r) => setTimeout(r, 0)); });
    await act(() => { trainerSubs.forEach((h) => h({ ...st, holds: ['critChance'] })); });
    await act(async () => { fireEvent.click(row('critChance').querySelector('.kit-number__step') as HTMLElement); await new Promise((r) => setTimeout(r, 0)); });
    expect(calls.at(-1)).toEqual(['hold', 'critChance', true, 0.74]);
    // Бег: «×2,5» → 2.5; мусор — прежнее.
    fireEvent.change(input('runSpeed'), { target: { value: '×2,5' } });
    fireEvent.keyDown(input('runSpeed'), { key: 'Enter' });
    expect(input('runSpeed').value).toBe('×2,5');
    fireEvent.change(input('runSpeed'), { target: { value: 'abc' } });
    fireEvent.blur(input('runSpeed'));
    expect(input('runSpeed').value).toBe('×2,5');
    // Опыт — кнопка «Применить».
    await act(async () => { fireEvent.click([...row('addXp').querySelectorAll('button')].find((b) => b.textContent === 'Применить') as HTMLElement); await new Promise((r) => setTimeout(r, 0)); });
    expect(calls.at(-1)).toEqual(['once', 'addXp', 1000]);
    // «Максимальный стак» — кнопка, разово.
    await act(async () => { fireEvent.click(row('maxStack').querySelector('button') as HTMLElement); await new Promise((r) => setTimeout(r, 0)); });
    expect(calls.at(-1)).toEqual(['once', 'stacks', 0]);
    expect(row('durability').textContent).not.toContain('в разработке');
  });
});
