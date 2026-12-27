// @vitest-environment jsdom
// Окно «Бэкапы»: видно, чей персонаж и какой мир показаны; их можно выбрать в окне, и этот выбор
// не меняет выбранное в программе (решение пользователя 23.12.2026).
import { afterEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { BackupsDialog } from '../../src/ui/shell/BackupsDialog';
import type { BackupInfo, Platform, SaveSlot } from '../../src/platform/types';

afterEach(cleanup);

const A: SaveSlot = { path: 'S/character0.ksd', source: 'steam', slot: 0, name: 'Анна', level: 12, modified: 0 };
const B: SaveSlot = { path: 'S/character1.ksd', source: 'steam', slot: 1, name: 'Борис', level: 30, modified: 0 };
const bk = (path: string, created: number): BackupInfo => ({ path, created, size: 2048, source: 'editor' });

function makePlatform() {
  const backups: Record<string, BackupInfo[]> = {
    'S/character0.ksd': [bk('A.bak', 1)],
    'S/character1.ksd': [bk('B1.bak', 2), bk('B2.bak', 3)],
    'S/world0.ksd': [bk('W0.bak', 4)],
    'S/world2.ksd': [bk('W2a.bak', 5), bk('W2b.bak', 6), bk('W2c.bak', 7)],
  };
  const names: Record<string, string> = { 'S/world0.ksd': 'Долина', 'S/world2.ksd': 'Пустошь' };
  const restoreBackup = vi.fn(async () => {});
  const platform = {
    listSaves: async () => [A, B],
    listWorlds: async () => ['S/world0.ksd', 'S/world2.ksd'],
    listBackups: async (p: string) => backups[p] ?? [],
    restoreBackup,
    openFolder: async () => {},
    world: { chests: async (p: string) => ({ name: names[p] ?? null }) },
  } as unknown as Platform;
  return { platform, restoreBackup };
}

describe('окно «Бэкапы»: чей персонаж и какой мир', () => {
  it('показывает имя персонажа и название мира; выбор в окне меняет список, но не программу', async () => {
    const { platform, restoreBackup } = makePlatform();
    const onRestored = vi.fn();
    render(<BackupsDialog open platform={platform} slot={A} lang="ru" gameRunning={false} dirty
      worldPath="S/world0.ksd" worlds={['S/world0.ksd', 'S/world2.ksd']} onClose={() => {}} onRestored={onRestored} />);
    expect(screen.getByTestId('backups-who-character').textContent).toContain('Анна');
    // выбор — только того файла, что выбран переключателем
    expect(screen.queryByTestId('backups-who-world')).toBeNull();
    await waitFor(() => expect(screen.getAllByRole('button', { name: 'Восстановить' })).toHaveLength(1));
    fireEvent.click(within(screen.getByRole('group')).getByRole('button', { name: 'Мир' }));
    await waitFor(() => expect(screen.getByTestId('backups-who-world').textContent).toContain('Долина'));
    expect(screen.queryByTestId('backups-who-character')).toBeNull();
    fireEvent.click(within(screen.getByRole('group')).getByRole('button', { name: 'Персонаж' }));

    // другой персонаж: его бэкапы; мир по номеру не берётся — у Бориса мир не выбран
    await act(async () => { fireEvent.click(screen.getByTestId('backups-who-character')); });
    const list = await screen.findByTestId('backups-pick-character');
    await act(async () => { fireEvent.click(await within(list).findByText('Борис')); });
    expect(screen.getByTestId('backups-who-character').textContent).toContain('Борис');
    await waitFor(() => expect(screen.getAllByRole('button', { name: 'Восстановить' })).toHaveLength(2));

    // мир — выбором в окне
    fireEvent.click(within(screen.getByRole('group')).getByRole('button', { name: 'Мир' }));
    await act(async () => { fireEvent.click(screen.getByTestId('backups-who-world')); });
    const worlds = await screen.findByTestId('backups-pick-world');
    await act(async () => { fireEvent.click(await within(worlds).findByText('Пустошь')); });
    expect(screen.getByTestId('backups-who-world').textContent).toContain('Пустошь');
    await waitFor(() => expect(screen.getAllByRole('button', { name: 'Восстановить' })).toHaveLength(3));

    // восстановление чужого (не открытого) мира: правки редактора не теряются — пункта о них нет
    fireEvent.click(screen.getAllByRole('button', { name: 'Восстановить' })[0]!);
    const dlg = await screen.findByRole('dialog');
    expect(dlg.textContent).not.toContain('Несохранённые правки');
    fireEvent.click(within(dlg).getByRole('button', { name: 'Восстановить' }));
    await waitFor(() => expect(restoreBackup).toHaveBeenCalledWith('W2c.bak', 'S/world2.ksd'));
    fireEvent.click(await screen.findByRole('button', { name: 'ОК' }));
    expect(onRestored).toHaveBeenCalledWith('S/world2.ksd');
  });

  it('при новом открытии — снова выбранное в программе', async () => {
    const { platform } = makePlatform();
    const props = { platform, slot: A, lang: 'ru' as const, gameRunning: false, dirty: false, worldPath: 'S/world0.ksd', worlds: ['S/world0.ksd'], onClose: () => {}, onRestored: () => {} };
    const { rerender } = render(<BackupsDialog open {...props} />);
    await act(async () => {});
    fireEvent.click(screen.getByTestId('backups-who-character'));
    await act(async () => {});
    await act(async () => { fireEvent.click(await within(await screen.findByTestId('backups-pick-character')).findByText('Борис')); });
    expect(screen.getByTestId('backups-who-character').textContent).toContain('Борис');
    rerender(<BackupsDialog open={false} {...props} />);
    rerender(<BackupsDialog open {...props} />);
    expect(screen.getByTestId('backups-who-character').textContent).toContain('Анна');
  });
});
