// @vitest-environment jsdom
// «О программе»: поддержка версии игры (файлы поддержки) — строка состояния, сообщение, кнопка «Добавить».
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Platform, SupportStatus } from '../../src/platform/types';
import { AboutDialog } from '../../src/ui/shell/AboutDialog';

afterEach(cleanup);

const status = (over: Partial<SupportStatus> = {}): SupportStatus => ({
  level: 'full', serial: null, issued: null, saveVerified: false, off: [], messageRu: null, messageEn: null, rejected: [], ...over,
});

const platform = (support?: Platform['support']) => ({ openDonate: async () => {}, support }) as unknown as Platform;

describe('«О программе»: файл поддержки', () => {
  it('без поддержки в платформе (предпросмотр) — блока и кнопки нет', () => {
    render(<AboutDialog open onClose={() => {}} platform={platform()} lang="ru" />);
    expect(screen.queryByTestId('about-support')).toBeNull();
    expect(screen.queryByText('Добавить файл поддержки')).toBeNull();
  });

  it('файл поддержки: дата, сообщение, выключенные функции', async () => {
    const s = status({ level: 'file', serial: 3, issued: '2026-12-05', off: ['teleport'], messageRu: 'Телепорт временно выключен' });
    render(<AboutDialog open onClose={() => {}} platform={platform({ status: async () => s, add: async () => null })} lang="ru" />);
    const el = await screen.findByTestId('about-support');
    expect(el.textContent).toContain('полная (файл поддержки от 05.12.2026)');
    expect(el.textContent).toContain('Телепорт временно выключен');
    expect(el.textContent).toContain('функций трейнера: 1');
  });

  it('частичная поддержка и отказы — простыми словами', async () => {
    const s = status({ level: 'partial', rejected: [['a.ens-support', 'подпись не наша']] });
    render(<AboutDialog open onClose={() => {}} platform={platform({ status: async () => s, add: async () => null })} lang="en" />);
    const el = await screen.findByTestId('about-support');
    expect(el.textContent).toContain('partial');
    expect(el.textContent).toContain('not accepted: 1');
    expect(el.textContent).not.toContain('подпись');
  });

  it('кнопка «Добавить»: принят — новое состояние; не подошёл — понятное сообщение', async () => {
    const add = vi.fn(async () => status({ level: 'file', issued: '2026-12-06' }));
    render(<AboutDialog open onClose={() => {}} platform={platform({ status: async () => status({ level: 'partial' }), add })} lang="ru" />);
    await screen.findByTestId('about-support');
    fireEvent.click(screen.getByText('Добавить файл поддержки'));
    await waitFor(() => expect(screen.getByTestId('about-support').textContent).toContain('06.12.2026'));
    expect(screen.getByTestId('about-support').textContent).toContain('Файл поддержки добавлен');
    add.mockRejectedValueOnce(new Error('подпись не наша'));
    fireEvent.click(screen.getByText('Добавить файл поддержки'));
    await waitFor(() => expect(screen.getByTestId('about-support').textContent).toContain('Этот файл не подходит'));
  });
});
