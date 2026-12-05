// Версия игры: под какую сборку собраны данные, на какой проверено, какая установлена.
// Показывается в окне «О программе» (в строке состояния её нет — решение пользователя 02.12).
import gameVersion from '../../data/game-version.json';
import { t, type Lang } from '../../i18n';

/** Совпадает ли установленная игра с данными редактора: null — установленная сборка неизвестна. */
export const buildMatches = (installed: number | null): boolean | null =>
  installed === null ? null : installed === gameVersion.build && (!__GAME_DATA__ || gameVersion.build === gameVersion.verifiedBuild);

export function GameBuildInfo({ lang, installedBuild }: { lang: Lang; installedBuild: number | null }) {
  const match = buildMatches(installedBuild);
  return (
    <ul className={`about__game${match === false ? ' about__game--mismatch' : ''}`} data-testid="game-version">
      <li>{t('status.game.data', lang, { build: gameVersion.build, steam: gameVersion.steamBuild })}</li>
      <li>{t('status.game.verified', lang, { verified: gameVersion.verifiedBuild })}</li>
      <li>{installedBuild === null ? t('status.game.installedUnknown', lang) : t('status.game.installed', lang, { build: installedBuild })}</li>
      {match === false && <li role="alert">{t(__GAME_DATA__ ? 'status.game.unverified' : 'status.game.mismatch', lang)}</li>}
    </ul>
  );
}
