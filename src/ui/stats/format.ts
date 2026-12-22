import { localNum } from '../../i18n/langs';
// Форматирование чисел экрана «Характеристики». null = «не посчитано» -> «—».
import type { Lang } from '../../i18n';

export const DASH = '—';

const trim = (n: number, lang: Lang): string => {
  const s = String(Math.round(n * 100) / 100);
  return localNum(s, lang);
};

export const fmtNum = (n: number | null, lang: Lang): string => (n === null ? DASH : trim(n, lang));
/** Процент: у ненулевых знак «+» (отрицательные со своим минусом), как в игре. */
export const fmtPct = (n: number | null, lang: Lang): string => (n === null ? DASH : `${n > 0 ? '+' : ''}${trim(n, lang)}%`);
/** Секунды -> м:сс. */
export function fmtClock(sec: number | null): string {
  if (sec === null) return DASH;
  const total = Math.max(0, Math.round(sec));
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')}`;
}
