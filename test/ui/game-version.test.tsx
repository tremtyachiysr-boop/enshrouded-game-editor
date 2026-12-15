// @vitest-environment jsdom
import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import gameVersion from '../../src/data/game-version.json';
import { GameBuildInfo } from '../../src/ui/shell/game-build';
import { StatusBar } from '../../src/ui/shell/StatusBar';
import { VERIFIED_BUILD, VERIFIED_STEAM_BUILD } from '../../scripts/lib/verified-build';

afterEach(cleanup);

const bar = () => render(<GameBuildInfo lang="ru" />);

describe('«О программе»: версия игры', () => {
  it('одна строка: для какой сборки Steam и версии игры сделана программа', () => {
    expect(VERIFIED_BUILD).toBe(gameVersion.verifiedBuild);
    bar();
    const el = screen.getByTestId('game-version');
    expect(el.textContent).toBe(`Сделано для Enshrouded: сборка Steam ${VERIFIED_STEAM_BUILD}, версия игры ${VERIFIED_BUILD}`);
    expect(el.className).not.toContain('mismatch');
  });

  it('в строке состояния версии игры нет', () => {
    render(<StatusBar lang="ru" onLang={() => {}} message={null} />);
    expect(screen.queryByTestId('game-version')).toBeNull();
  });
});
