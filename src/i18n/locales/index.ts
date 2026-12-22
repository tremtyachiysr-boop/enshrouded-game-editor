// Переводы текстов программы на языки игры, кроме русского и английского (те — в модулях рядом с кодом).
// Один плоский файл на язык: `m:<ключ>` — строки i18n, `e:`/`ec:`/`ef:` — ошибки, `lo:` — наборы навыков,
// `w:` — «Сундуки» (вложенные ключи через точку). Нет строки — показывается английская.
import type { Lang } from '../langs';
import de from './de.json';
import es from './es.json';
import fr from './fr.json';
import it from './it.json';
import ja from './ja.json';
import ko from './ko.json';
import pl from './pl.json';
import pt from './pt.json';
import th from './th.json';
import tr from './tr.json';
import uk from './uk.json';
import zhCn from './zh-cn.json';
import zhTw from './zh-tw.json';

export const EXTRA: Partial<Record<Lang, Record<string, string>>> = {
  de, es, fr, it, ja, ko, pl, pt, th, tr, uk, 'zh-cn': zhCn, 'zh-tw': zhTw,
};

export const extraText = (lang: Lang, key: string): string | undefined => EXTRA[lang]?.[key] || undefined;

/** Развернуть словарь (возможно, вложенный) в плоские пары `<приставка>:<путь>` → строка. */
export function flatten(obj: object, prefix: string, out: Record<string, string> = {}, path = ''): Record<string, string> {
  for (const [k, v] of Object.entries(obj)) {
    const p = path ? `${path}.${k}` : k;
    if (typeof v === 'string') out[`${prefix}:${p}`] = v;
    else if (v && typeof v === 'object') flatten(v as object, prefix, out, p);
  }
  return out;
}

/** Копия английского словаря, где строки заменены переводом языка (если он есть). */
export function overlay<T extends object>(en: T, lang: Lang, prefix: string, path = ''): T {
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(en)) {
    const p = path ? `${path}.${k}` : k;
    out[k] = typeof v === 'string' ? extraText(lang, `${prefix}:${p}`) ?? v : v && typeof v === 'object' && !Array.isArray(v) ? overlay(v as object, lang, prefix, p) : v;
  }
  return out as T;
}
