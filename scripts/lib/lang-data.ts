// Названия из игры на языках, кроме русского и английского (решение пользователя 21.12: все 15 языков игры).
// Файл `loca.<код>.json` на язык: строки по ключам, что есть в `loca.en.json` (предметы, навыки, характеристики),
// и пары «`en:<английский текст>` → текст языка» для названий, которые данные хранят парой ru/en
// (карта, рецепты, семейства предметов, регионы). Пару находим по ключу английской строки в локализации игры.
import { LANGS } from '../../src/i18n/langs';

/** Пары полей ru/en в данных, чьи английские значения нужно перевести. */
const PAIRS: [string, string][] = [['ru', 'en'], ['nameRu', 'nameEn'], ['parentRu', 'parentEn']];

/** Все английские строки пар ru/en в данных (обход любых вложенных объектов и массивов). */
export function pairTexts(data: unknown, out = new Set<string>()): Set<string> {
  if (Array.isArray(data)) for (const v of data) pairTexts(v, out);
  else if (data && typeof data === 'object') {
    const o = data as Record<string, unknown>;
    for (const [r, e] of PAIRS) if (typeof o[r] === 'string' && typeof o[e] === 'string' && o[e]) out.add(o[e] as string);
    for (const v of Object.values(o)) if (v && typeof v === 'object') pairTexts(v, out);
  }
  return out;
}

/** Коды игры дополнительных языков (без En_Us и Ru_Ru) и имя файла данных. */
export const EXTRA_LANGS = LANGS.filter((l) => l.code !== 'en' && l.code !== 'ru').map((l) => ({ game: l.game, file: `loca.${l.code}.json` }));

/**
 * Файл одного языка. `en` — полная локализация En_Us, `lang` — полная локализация языка, `keys` — ключи `loca.en.json`,
 * `texts` — английские строки пар (pairTexts). Строка без перевода в языке не попадает — программа покажет английскую.
 */
export function buildLangFile(en: Record<string, string>, lang: Record<string, string>, keys: Iterable<string>, texts: Iterable<string>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const k of keys) if (lang[k]?.trim()) out[k] = lang[k]!;
  const want = new Set(texts);
  const clean = (s: string) => s.replace(/<[^>]*>/g, '').trim();
  for (const [k, v] of Object.entries(en)) {
    const c = clean(v);
    if (!want.has(c) || out[`en:${c}`] !== undefined) continue;
    const t = lang[k] && clean(lang[k]!);
    if (t) out[`en:${c}`] = t;
  }
  return out;
}
