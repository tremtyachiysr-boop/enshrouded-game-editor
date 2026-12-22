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
  'D:/s/world3.ksd': [{ path: 'D:/s/backup/world3.ksd.backup-1', created: 3000, size: 8192, source: 'game', slot: 1 }],
};

function setup(gameRunning = false, onRestored: () => void = () => {}, world: string | null = 'D:/s/world1.ksd', worlds = ['D:/s/world1.ksd']) {
  const restoreBackup = vi.fn(async () => {});
  const listBackups = vi.fn(async (p: string) => data[p] ?? []);
  const platform = { listBackups, restoreBackup, openFolder: async () => {} } as unknown as Platform;
  render(<BackupsDialog open platform={platform} slot={slot} lang="ru" gameRunning={gameRunning} dirty={false} onClose={() => {}} onRestored={onRestored}
    worldPath={world} worlds={worlds} />);
  return Object.assign(restoreBackup, { listBackups });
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
  it('после восстановления — сообщение, что восстановлено; сейв открывается заново после «ОК»', async () => {
    const onRestored = vi.fn();
    setup(false, onRestored);
    fireEvent.click(await screen.findByRole('button', { name: 'Мир' }));
    await screen.findByText(/Бэкап игры №2/);
    fireEvent.click(screen.getAllByRole('button', { name: 'Восстановить' })[0]!);
    fireEvent.click(screen.getAllByRole('button', { name: 'Восстановить' }).at(-1)!);
    expect(await screen.findByText(/Файл мира восстановлен из бэкапа от /)).toBeTruthy();
    expect(screen.getByText(/Бэкап игры №2/)).toBeTruthy();
    expect(onRestored).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'ОК' }));
    expect(onRestored).toHaveBeenCalledTimes(1);
  });
  it('игра запущена — «Восстановить» недоступна', async () => {
    setup(true);
    await screen.findByText(/Бэкап игры №0/);
    expect((screen.getAllByRole('button', { name: 'Восстановить' })[0] as HTMLButtonElement).disabled).toBe(true);
  });

  // issue #3: номер мира не связан с номером персонажа — бэкапы мира берутся у мира, выбранного для сейва
  it('персонаж 1 играет в мире 3 — бэкапы и откат мира идут к миру 3, мир 1 не трогается', async () => {
    const restore = setup(false, () => {}, 'D:/s/world3.ksd', ['D:/s/world1.ksd', 'D:/s/world3.ksd']);
    fireEvent.click(await screen.findByRole('button', { name: 'Мир' }));
    await screen.findByText(/Бэкап игры №1/);
    fireEvent.click(screen.getAllByRole('button', { name: 'Восстановить' })[0]!);
    fireEvent.click(screen.getAllByRole('button', { name: 'Восстановить' }).at(-1)!);
    await waitFor(() => expect(restore).toHaveBeenCalledWith('D:/s/backup/world3.ksd.backup-1', 'D:/s/world3.ksd'));
    expect(restore.listBackups.mock.calls.map((c) => c[0])).not.toContain('D:/s/world1.ksd');
  });
  it('мир не выбран: несколько миров — просьба выбрать мир на «Сундуках»; бэкапы мира не читаются', async () => {
    const r = setup(false, () => {}, null, ['D:/s/world0.ksd', 'D:/s/world2.ksd']);
    fireEvent.click(await screen.findByRole('button', { name: 'Мир' }));
    expect((await screen.findByTestId('backups-no-world')).textContent).toBe('Мир не выбран: выберите его на вкладке «Сундуки».');
    expect(r.listBackups.mock.calls.map((c) => c[0])).toEqual(['D:/s/character1.ksd']);
    expect(screen.queryByText('Бэкапов пока нет')).toBeNull();
  });
  it('в папке нет миров — так и сказано', async () => {
    setup(false, () => {}, null, []);
    fireEvent.click(await screen.findByRole('button', { name: 'Мир' }));
    expect((await screen.findByTestId('backups-no-world')).textContent).toBe('В папке сейва нет миров.');
  });
});
