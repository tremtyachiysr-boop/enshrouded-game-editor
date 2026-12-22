import { ru } from './ru';
import { en } from './en';
import { recipesEn, recipesRu } from './recipes';
import { mapEn, mapRu } from './map';
import { aboutEn, aboutRu } from './about';
import { homeEn, homeRu } from './home';
import { trainerEn, trainerRu } from './trainer';
import { bootEn, bootRu } from './boot';

import { isLang, type Lang } from './langs';
import { extraText } from './locales';

export type { Lang } from './langs';
export { LANGS, langInfo, localNum, decimalComma, pairLang, cyr } from './langs';
export type MessageKey = keyof typeof ru | keyof typeof recipesRu | keyof typeof mapRu | keyof typeof aboutRu | keyof typeof homeRu | keyof typeof trainerRu | keyof typeof bootRu;

const dicts: Record<'ru' | 'en', Record<MessageKey, string>> = { ru: { ...ru, ...recipesRu, ...mapRu, ...aboutRu, ...homeRu, ...trainerRu, ...bootRu }, en: { ...en, ...recipesEn, ...mapEn, ...aboutEn, ...homeEn, ...trainerEn, ...bootEn } };

/** Строка интерфейса с подстановкой {имя} из vars. */
export function t(key: MessageKey, lang: Lang, vars?: Record<string, string | number>): string {
  const s = lang === 'ru' ? dicts.ru[key] : extraText(lang, `m:${key}`) ?? dicts.en[key];
  if (!vars) return s;
  return s.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m));
}

const LANG_KEY = 'lang';

export function loadLang(): Lang {
  try {
    const v = localStorage.getItem(LANG_KEY);
    if (isLang(v)) return v;
  } catch { /* localStorage может быть недоступен */ }
  return 'en'; // по умолчанию английский (решение пользователя 01.12); выбор запоминается
}

export function saveLang(lang: Lang): void {
  try { localStorage.setItem(LANG_KEY, lang); } catch { /* не страшно */ }
}

/** Все строки программы на русском и английском — для проверок и выгрузки на перевод. */
export const baseMessages = dicts;
