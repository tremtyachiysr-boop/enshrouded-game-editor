// Строки игры на языке интерфейса (решение пользователя 21.12: все 15 языков игры).
// loca.<код>.json: строки по ключам локализации и пары «en:<английский текст>» для названий, которые данные
// хранят парой ru/en (scripts/lib/lang-data.ts). Нет строки на языке — английская.
import type { Lang } from '../../i18n/langs';
import locaRu from '../../data/loca.ru.json';
import locaEn from '../../data/loca.en.json';
import locaDe from '../../data/loca.de.json';
import locaEs from '../../data/loca.es.json';
import locaFr from '../../data/loca.fr.json';
import locaIt from '../../data/loca.it.json';
import locaPl from '../../data/loca.pl.json';
import locaPt from '../../data/loca.pt.json';
import locaTr from '../../data/loca.tr.json';
import locaUk from '../../data/loca.uk.json';
import locaTh from '../../data/loca.th.json';
import locaJa from '../../data/loca.ja.json';
import locaZhCn from '../../data/loca.zh-cn.json';
import locaZhTw from '../../data/loca.zh-tw.json';
import locaKo from '../../data/loca.ko.json';

type Dict = Record<string, string>;
const LOCA: Record<Lang, Dict> = {
  ru: locaRu as Dict, en: locaEn as Dict,
  'de': locaDe as Dict, 'es': locaEs as Dict, 'fr': locaFr as Dict, 'it': locaIt as Dict, 'pl': locaPl as Dict, 'pt': locaPt as Dict, 'tr': locaTr as Dict, 'uk': locaUk as Dict, 'th': locaTh as Dict, 'ja': locaJa as Dict, 'zh-cn': locaZhCn as Dict, 'zh-tw': locaZhTw as Dict, 'ko': locaKo as Dict,
};

/** Строка локализации игры по ключу на языке (русский — только русская строка, как раньше). */
export function locaText(key: number | string, lang: Lang): string | undefined {
  const k = String(key);
  if (lang === 'ru') return LOCA.ru[k];
  return LOCA[lang][k] ?? LOCA.en[k];
}

/** Название, которое данные хранят парой ru/en, на языке интерфейса. */
export function pairText(pair: { ru?: string | null; en?: string | null } | null | undefined, lang: Lang): string {
  if (!pair) return '';
  if (lang === 'ru') return pair.ru || pair.en || '';
  const en = pair.en || pair.ru || '';
  return lang === 'en' ? en : LOCA[lang][`en:${en}`] ?? en;
}
