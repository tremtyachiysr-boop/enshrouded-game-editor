// Короткий статус «Онлайн» простыми словами.
import { t, type Lang } from '../../i18n';
import type { LiveStatus } from '../../platform/types';

export function liveStatusText(s: LiveStatus, lang: Lang): string {
  if (s.game === 'error') return t(`map.live.problem.${s.problem ?? 'internal'}`, lang);
  if (s.game === 'off') return '';
  return t(`map.live.${s.game}`, lang);
}
