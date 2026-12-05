// @vitest-environment jsdom
// Пока игра запущена, сейвы не открываются: окно выбора пишет «Игра запущена…», а не «Сейвы не найдены».
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import type { Platform, SaveSlot } from '../../platform/types';
import { SlotPicker } from './SlotPicker';

afterEach(cleanup);

const blocked: SaveSlot = { path: 'p', source: 'steam', slot: 0, name: 'character0.ksd', level: 0, modified: 0, problem: 'Игра запущена: закройте Enshrouded / The game is running: close Enshrouded' };

function open(running: boolean, saves: SaveSlot[]) {
  const platform = { listSaves: async () => saves, gameRunning: async () => running } as unknown as Platform;
  render(<SlotPicker platform={platform} lang="ru" current={null} label="x" onPick={() => {}} />);
  fireEvent.click(screen.getByRole('button', { name: /Сменить сейв/ }));
}

describe('SlotPicker: игра запущена', () => {
  it('сейвы не открылись, игра запущена — текст про игру', async () => {
    open(true, [blocked]);
    await waitFor(() => expect(screen.getByText(/закройте Enshrouded, чтобы открыть сейв/)).toBeTruthy());
  });
  it('игра не запущена и сейвов нет — «Сейвы не найдены»', async () => {
    open(false, []);
    await waitFor(() => expect(screen.getByText('Сейвы не найдены')).toBeTruthy());
  });
});
