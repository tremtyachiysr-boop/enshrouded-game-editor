// @vitest-environment jsdom
// Диалог бэкапов: персонаж и мир, подписи «игры»/«программы», откат нужного файла.
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { BackupInfo, Platform, SaveSlot } from '../../platform/types';
import { BackupsDialog } from './BackupsDialog';

afterEach(cleanup);

const slot: SaveSlot = { path: 'D:/s/character1.ksd', source: 'steam', slot: 1, name: 'Hero', level: 5, modified: 0 };
const data: Record<string, BackupInfo[]> = {
  'D:/s/character1.ksd': [
    { path: 'D:/s/backup/character1.ksd.backup-0', created: 2000, size: 4096, source: 'game', slot: 0 },
    { path: 'C:/bk/2026.ksd', created: 1000, size: 4096, source: 'editor' },
  ],
  'D:/s/world1.ksd': [{ path: 'D:/s/backup/world1.ksd.backup-2', created: 3000, size: 8192, source: 'game', slot: 2 }],
};

function setup(gameRunning = false) {
  const restoreBackup = vi.fn(async () => {});
  const platform = { listBackups: async (p: string) => data[p] ?? [], restoreBackup, openFolder: async () => {} } as unknown as Platform;
  render(<BackupsDialog open platform={platform} slot={slot} lang="ru" gameRunning={gameRunning} dirty={false} onClose={() => {}} onRestored={() => {}} />);
  return restoreBackup;
}

describe('BackupsDialog', () => {
  it('показывает бэкапы игры и программы, потом бэкапы мира', async () => {
    setup();
    await waitFor(() => expect(screen.getByText(/Бэкап игры №0/)).toBeTruthy());
    expect(screen.getByText(/Бэкап программы/)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Мир' }));
    await waitFor(() => expect(screen.getByText(/Бэкап игры №2/)).toBeTruthy());
  });
  it('откат мира идёт в файл мира; при запущенной игре кнопки выключены', async () => {
    const restore = setup();
    fireEvent.click(await screen.findByRole('button', { name: 'Мир' }));
    await screen.findByText(/Бэкап игры №2/);
    fireEvent.click(screen.getAllByRole('button', { name: 'Восстановить' })[0]!);
    fireEvent.click(screen.getAllByRole('button', { name: 'Восстановить' }).at(-1)!);
    await waitFor(() => expect(restore).toHaveBeenCalledWith('D:/s/backup/world1.ksd.backup-2', 'D:/s/world1.ksd'));
  });
  it('игра запущена — «Восстановить» недоступна', async () => {
    setup(true);
    await screen.findByText(/Бэкап игры №0/);
    expect((screen.getAllByRole('button', { name: 'Восстановить' })[0] as HTMLButtonElement).disabled).toBe(true);
  });
});
