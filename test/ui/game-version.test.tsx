// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import gameVersion from '../../src/data/game-version.json';
import { GameBuildInfo, buildMatches } from '../../src/ui/shell/game-build';
import { StatusBar } from '../../src/ui/shell/StatusBar';
import { VersionWarning } from '../../src/ui/shell/VersionWarning';
import { useState } from 'react';
import { VERIFIED_BUILD, VERIFIED_STEAM_BUILD } from '../../scripts/lib/verified-build';

afterEach(cleanup);

const bar = (installedBuild: number | null) => render(<GameBuildInfo lang="ru" installedBuild={installedBuild} />);

describe('«О программе»: версия игры', () => {
  it('одна строка: для какой сборки Steam и версии игры сделана программа', () => {
    expect(gameVersion.build).toBe(1321983);
    expect(VERIFIED_BUILD).toBe(gameVersion.verifiedBuild);
    bar(null);
    const el = screen.getByTestId('game-version');
    expect(el.textContent).toBe(`Сделано для Enshrouded: сборка Steam ${VERIFIED_STEAM_BUILD}, версия игры ${VERIFIED_BUILD}`);
    expect(el.className).not.toContain('mismatch');
  });

  it('в строке состояния версии игры нет', () => {
    render(<StatusBar lang="ru" onLang={() => {}} message={null} />);
    expect(screen.queryByTestId('game-version')).toBeNull();
  });

  it('установлена та же сборка — без предупреждения', () => {
    expect(buildMatches(gameVersion.build)).toBe(true);
    bar(gameVersion.build);
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('установлена другая сборка — подсветка и предупреждение', () => {
    expect(buildMatches(1300000)).toBe(false);
    bar(27000000);
    expect(screen.getByTestId('game-version').className).toContain('mismatch');
    expect(screen.getByRole('alert').textContent).toBe('Игра обновилась после выхода программы. Нужна новая версия программы.');
  });
});

describe('окно «Другая версия игры»', () => {
  function Host({ installed }: { installed: number | null }) {
    const [seen, setSeen] = useState(false);
    return <VersionWarning open={!seen && buildMatches(installed) === false} onClose={() => setSeen(true)} lang="ru" />;
  }
  it('другая версия — окно с текстом, «Ок» закрывает', () => {
    render(<Host installed={27000000} />);
    const w = screen.getByTestId('version-warning');
    expect(w.textContent).toContain('Нужна новая версия программы');
    expect(w.textContent).toContain('«Максимальный стак»');
    expect(w.textContent).not.toMatch(/некорректно|неправильно|могут/);
    fireEvent.click(screen.getByText('Ок'));
    expect(screen.queryByTestId('version-warning')).toBeNull();
  });
  it('та же или неизвестная версия — окна нет', () => {
    render(<Host installed={gameVersion.build} />);
    expect(screen.queryByTestId('version-warning')).toBeNull();
    cleanup();
    render(<Host installed={null} />);
    expect(screen.queryByTestId('version-warning')).toBeNull();
  });
});
