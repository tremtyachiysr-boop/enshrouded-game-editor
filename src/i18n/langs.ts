// Языки программы — все 15 языков игры (решение пользователя 21.12). Порядок списка: английский первый,
// дальше названия латиницей по алфавиту, затем остальные письменности.
export const LANGS = [
  { code: 'en', game: 'En_Us', name: 'English', short: 'EN', locale: 'en-GB', comma: false },
  { code: 'de', game: 'De_De', name: 'Deutsch', short: 'DE', locale: 'de-DE', comma: true },
  { code: 'es', game: 'Es_Es', name: 'Español', short: 'ES', locale: 'es-ES', comma: true },
  { code: 'fr', game: 'Fr_Fr', name: 'Français', short: 'FR', locale: 'fr-FR', comma: true },
  { code: 'it', game: 'It_It', name: 'Italiano', short: 'IT', locale: 'it-IT', comma: true },
  { code: 'pl', game: 'Pl_Pl', name: 'Polski', short: 'PL', locale: 'pl-PL', comma: true },
  { code: 'pt', game: 'Pt_Br', name: 'Português (Brasil)', short: 'PT', locale: 'pt-BR', comma: true },
  { code: 'tr', game: 'Tr_Tr', name: 'Türkçe', short: 'TR', locale: 'tr-TR', comma: true },
  { code: 'ru', game: 'Ru_Ru', name: 'Русский', short: 'RU', locale: 'ru-RU', comma: true },
  { code: 'uk', game: 'Uk_Ua', name: 'Українська', short: 'UK', locale: 'uk-UA', comma: true },
  { code: 'th', game: 'Th_Th', name: 'ไทย', short: 'TH', locale: 'th-TH', comma: false },
  { code: 'ja', game: 'Ja_Jp', name: '日本語', short: 'JA', locale: 'ja-JP', comma: false },
  { code: 'zh-cn', game: 'Zh_Cn', name: '简体中文', short: 'CN', locale: 'zh-CN', comma: false },
  { code: 'zh-tw', game: 'Zh_Tw', name: '繁體中文', short: 'TW', locale: 'zh-TW', comma: false },
  { code: 'ko', game: 'Ko_Kr', name: '한국어', short: 'KO', locale: 'ko-KR', comma: false },
] as const;

export type Lang = (typeof LANGS)[number]['code'];
export type LangInfo = (typeof LANGS)[number];

const BY_CODE = new Map<string, LangInfo>(LANGS.map((l) => [l.code, l]));
export const isLang = (v: unknown): v is Lang => typeof v === 'string' && BY_CODE.has(v);
export const langInfo = (lang: Lang): LangInfo => BY_CODE.get(lang)!;
/** Десятичная запятая в числах этого языка. */
export const decimalComma = (lang: Lang): boolean => langInfo(lang).comma;
/** Число с десятичным знаком языка. */
export const localNum = (s: string, lang: Lang): string => (decimalComma(lang) ? s.replace('.', ',') : s);
/** Язык запасных строк, зашитых в данные парой ru/en: русский — себе, остальным — английский. */
export const pairLang = (lang: Lang): 'ru' | 'en' => (lang === 'ru' ? 'ru' : 'en');
/** Короткие единицы времени: кириллицей для русского и украинского, иначе латиницей. */
export const cyr = (lang: Lang): boolean => lang === 'ru' || lang === 'uk';
