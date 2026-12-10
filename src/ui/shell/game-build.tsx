// Версия игры в окне «О программе»: под какую сборку Steam и версию игры сделана программа:
// одна строка, без «данные собраны под…», «проверено на…», «установлена…».
import gameVersion from '../../data/game-version.json';
import { VERIFIED_BUILD, VERIFIED_STEAM_BUILD } from '../../../scripts/lib/verified-build';
import { t, type Lang } from '../../i18n';

/** Совпадает ли установленная игра с той, под которую сделана программа: null — установленная сборка неизвестна. */
export const buildMatches = (installed: number | null): boolean | null => (installed === null ? null : installed === gameVersion.verifiedBuild);

export function GameBuildInfo({ lang, installedBuild }: { lang: Lang; installedBuild: number | null }) {
  const match = buildMatches(installedBuild);
  // Файл поддержки мог отметить проверенной версию данных — тогда и сборка Steam из данных.
  const steam = gameVersion.verifiedBuild === VERIFIED_BUILD ? VERIFIED_STEAM_BUILD : gameVersion.steamBuild;
  return (
    <ul className={`about__game${match === false ? ' about__game--mismatch' : ''}`} data-testid="game-version">
      <li>{t('status.game.madeFor', lang, { steam, build: gameVersion.verifiedBuild })}</li>
      {match === false && <li role="alert">{t('status.game.newer', lang)}</li>}
    </ul>
  );
}
