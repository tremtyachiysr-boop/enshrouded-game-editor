// Версия игры в окне «О программе»: под какую сборку Steam и версию игры сделана программа:
// одна строка, без «данные собраны под…», «проверено на…», «установлена…». О другой
// версии игры программа не предупреждает.
import gameVersion from '../../data/game-version.json';
import { VERIFIED_BUILD, VERIFIED_STEAM_BUILD } from '../../../scripts/lib/verified-build';
import { t, type Lang } from '../../i18n';

export function GameBuildInfo({ lang }: { lang: Lang }) {
  // Файл поддержки мог отметить проверенной версию данных — тогда и сборка Steam из данных.
  const steam = gameVersion.verifiedBuild === VERIFIED_BUILD ? VERIFIED_STEAM_BUILD : gameVersion.steamBuild;
  return (
    <ul className="about__game" data-testid="game-version">
      <li>{t('status.game.madeFor', lang, { steam, build: gameVersion.verifiedBuild })}</li>
    </ul>
  );
}
